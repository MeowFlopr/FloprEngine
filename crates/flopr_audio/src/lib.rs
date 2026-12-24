//! Audio playback worker (`rodio`) supporting spatial panning, ambient channels, music crossfade, and procedural `.sfx.ron`/`.music.ron` assets.

#[cfg(all(not(target_arch = "wasm32"), any(target_os = "android", test)))]
mod output_gate;
mod spatial;
#[cfg(not(target_arch = "wasm32"))]
mod stereo;

use flopr_core::{AssetPack, AudioCommand};
#[cfg(not(target_arch = "wasm32"))]
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source, source::ChannelVolume};
#[cfg(target_arch = "wasm32")]
use rodio::Decoder;
use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

enum AudioWorkerMsg {
    #[cfg(any(target_os = "android", test))]
    SuspendOutput(bool),
    Play3D {
        bytes: Arc<[u8]>,
        rel: String,
        speed: f32,
        looping: bool,
        control: Arc<spatial::Control>,
    },
    PlaySfx {
        bytes: Arc<[u8]>,
        rel: String,
        gain: f32,
        speed: f32,
        pan: f32,
    },
    PlayMusic {
        bytes: Arc<[u8]>,
        rel: String,
        gain: f32,
        looping: bool,
    },
    CrossfadeMusic {
        bytes: Arc<[u8]>,
        rel: String,
        gain: f32,
        looping: bool,
        duration: f32,
    },
    PlayAmbient {
        channel: String,
        bytes: Arc<[u8]>,
        rel: String,
        gain: f32,
        looping: bool,
    },
    StopAmbient(String),
    SetAmbientGain(String, f32),
    PauseMusic,
    ResumeMusic,
    StopMusic,
    StopAll,
    SetMusicGain(f32),
}

pub struct AudioEngine {
    worker_tx: Option<Sender<AudioWorkerMsg>>,
    error_rx: Option<Receiver<String>>,
    silent: bool,
    init_error: Option<String>,
    unavailable_warned: bool,
    sfx_cache: HashMap<PathBuf, Arc<[u8]>>,
    sfx_variants_cache: HashMap<PathBuf, Vec<Arc<[u8]>>>,
    sfx_rr_cursor: HashMap<PathBuf, usize>,
    master_volume: f32,
    sfx_volume: f32,
    music_volume: f32,
    music_track_volume: f32,
    ambient_track_volumes: HashMap<String, f32>,
    listener_pos: [f32; 2],
    stage: spatial::Stage,
    listener_pos_3d: [f32; 3],
    listener_forward_3d: [f32; 3],
    listener_up_3d: [f32; 3],
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngine {
    pub fn new() -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            return Self::new_silent();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (init_tx, init_rx) = mpsc::channel::<Result<(), String>>();
            let (msg_tx, msg_rx) = mpsc::channel::<AudioWorkerMsg>();
            let (error_tx, error_rx) = mpsc::channel::<String>();
            let spawned = std::thread::Builder::new()
                .name(String::from("flopr_audio"))
                .spawn(move || {
                    let sink = match open_audio_sink() {
                        Ok(s) => {
                            let _ = init_tx.send(Ok(()));
                            s
                        }
                        Err(err) => {
                            let _ = init_tx.send(Err(err));
                            return;
                        }
                    };
                    audio_worker_loop(sink, msg_rx, error_tx);
                });

            match spawned {
                Ok(_) => match init_rx.recv() {
                    Ok(Ok(())) => Self {
                        worker_tx: Some(msg_tx),
                        error_rx: Some(error_rx),
                        silent: false,
                        init_error: None,
                        unavailable_warned: false,
                        sfx_cache: HashMap::new(),
                        sfx_variants_cache: HashMap::new(),
                        sfx_rr_cursor: HashMap::new(),
                        master_volume: 1.0,
                        sfx_volume: 1.0,
                        music_volume: 1.0,
                        music_track_volume: 1.0,
                        ambient_track_volumes: HashMap::new(),
                        listener_pos: [0.0, 0.0],
                        stage: spatial::Stage::default(),
                        listener_pos_3d: [0.0; 3],
                        listener_forward_3d: [0.0, 0.0, -1.0],
                        listener_up_3d: [0.0, 1.0, 0.0],
                    },
                    Ok(Err(err)) => Self::unavailable(err),
                    Err(_) => Self::unavailable(String::from("Audio worker exited during init")),
                },
                Err(err) => Self::unavailable(format!("Failed to spawn audio thread: {err}")),
            }
        }
    }

    fn unavailable(err: String) -> Self {
        Self {
            worker_tx: None,
            error_rx: None,
            silent: false,
            init_error: Some(err),
            unavailable_warned: false,
            sfx_cache: HashMap::new(),
            sfx_variants_cache: HashMap::new(),
            sfx_rr_cursor: HashMap::new(),
            master_volume: 1.0,
            sfx_volume: 1.0,
            music_volume: 1.0,
            music_track_volume: 1.0,
            ambient_track_volumes: HashMap::new(),
            listener_pos: [0.0, 0.0],
            stage: spatial::Stage::default(),
            listener_pos_3d: [0.0; 3],
            listener_forward_3d: [0.0, 0.0, -1.0],
            listener_up_3d: [0.0, 1.0, 0.0],
        }
    }

    pub fn new_silent() -> Self {
        Self {
            worker_tx: None,
            error_rx: None,
            silent: true,
            init_error: None,
            unavailable_warned: false,
            sfx_cache: HashMap::new(),
            sfx_variants_cache: HashMap::new(),
            sfx_rr_cursor: HashMap::new(),
            master_volume: 1.0,
            sfx_volume: 1.0,
            music_volume: 1.0,
            music_track_volume: 1.0,
            ambient_track_volumes: HashMap::new(),
            listener_pos: [0.0, 0.0],
            stage: spatial::Stage::default(),
            listener_pos_3d: [0.0; 3],
            listener_forward_3d: [0.0, 0.0, -1.0],
            listener_up_3d: [0.0, 1.0, 0.0],
        }
    }

    pub fn drain_errors(&mut self) -> Vec<String> {
        let mut errors = Vec::new();
        if let Some(rx) = &self.error_rx {
            while let Ok(err) = rx.try_recv() {
                errors.push(err);
            }
        }
        errors
    }

    pub fn master_volume(&self) -> f32 {
        self.master_volume
    }

    pub fn sfx_volume(&self) -> f32 {
        self.sfx_volume
    }

    pub fn music_volume(&self) -> f32 {
        self.music_volume
    }

    pub fn init_error(&self) -> Option<&str> {
        self.init_error.as_deref()
    }

    pub fn is_available(&self) -> bool {
        self.worker_tx.is_some()
    }

    pub fn clear_cache(&mut self) {
        self.sfx_cache.clear();
        self.sfx_variants_cache.clear();
        self.sfx_rr_cursor.clear();
    }

    pub fn invalidate_audio(&mut self, project_root: Option<&Path>, rel: &str) {
        let full = resolve_audio_path(project_root, rel);
        let pack_key = PathBuf::from(format!("pack://{rel}"));
        self.sfx_cache.remove(&full);
        self.sfx_cache.remove(&pack_key);
        self.sfx_variants_cache.remove(&full);
        self.sfx_variants_cache.remove(&pack_key);
        self.sfx_rr_cursor.remove(&full);
        self.sfx_rr_cursor.remove(&pack_key);
    }

    pub fn stop_all(&mut self) {
        self.clear_spatial();
        self.ambient_track_volumes.clear();
        if let Some(tx) = &self.worker_tx {
            let _ = tx.send(AudioWorkerMsg::StopAll);
        }
    }

    #[cfg(any(target_os = "android", test))]
    pub fn set_output_suspended(&self, value: bool) {
        if let Some(tx) = &self.worker_tx {
            let _ = tx.send(AudioWorkerMsg::SuspendOutput(value));
        }
    }

    pub fn pause_music(&mut self) {
        if let Some(tx) = &self.worker_tx {
            let _ = tx.send(AudioWorkerMsg::PauseMusic);
        }
    }

    pub fn resume_music(&mut self) {
        if let Some(tx) = &self.worker_tx {
            let _ = tx.send(AudioWorkerMsg::ResumeMusic);
        }
    }

    pub fn process_commands(
        &mut self,
        project_root: Option<&Path>,
        commands: Vec<AudioCommand>,
    ) -> Vec<String> {
        self.process_commands_with_pack(project_root, None, commands)
    }

    pub fn process_commands_with_pack(
        &mut self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        commands: Vec<AudioCommand>,
    ) -> Vec<String> {
        let mut errors = self.drain_errors();
        for cmd in commands {
            match cmd {
                AudioCommand::PlaySfx {
                    path,
                    volume,
                    pitch,
                } => {
                    if let Err(err) = self.play_sfx(project_root, pack, &path, volume, pitch) {
                        errors.push(err);
                    }
                }
                AudioCommand::PlayMusic {
                    path,
                    volume,
                    looping,
                } => {
                    if let Err(err) = self.play_music(project_root, pack, &path, volume, looping) {
                        errors.push(err);
                    }
                }
                AudioCommand::PauseMusic => {
                    if let Some(tx) = &self.worker_tx {
                        let _ = tx.send(AudioWorkerMsg::PauseMusic);
                    }
                }
                AudioCommand::ResumeMusic => {
                    if let Some(tx) = &self.worker_tx {
                        let _ = tx.send(AudioWorkerMsg::ResumeMusic);
                    }
                }
                AudioCommand::StopMusic => {
                    if let Some(tx) = &self.worker_tx {
                        let _ = tx.send(AudioWorkerMsg::StopMusic);
                    }
                }
                AudioCommand::SetMasterVolume(v) => {
                    self.master_volume = v.clamp(0.0, 2.0);
                    self.sync_spatial();
                    self.sync_music_gain();
                    self.sync_ambient_gains();
                }
                AudioCommand::SetSfxVolume(v) => {
                    self.sfx_volume = v.clamp(0.0, 2.0);
                    self.sync_spatial();
                }
                AudioCommand::SetMusicVolume(v) => {
                    self.music_volume = v.clamp(0.0, 2.0);
                    self.sync_music_gain();
                    self.sync_ambient_gains();
                }
                AudioCommand::CrossfadeMusic {
                    path,
                    volume,
                    looping,
                    duration,
                } => {
                    if let Err(err) = self.crossfade_music(
                        project_root,
                        pack,
                        &path,
                        volume,
                        looping,
                        duration,
                    ) {
                        errors.push(err);
                    }
                }
                AudioCommand::PlayAmbient {
                    channel,
                    path,
                    volume,
                    looping,
                } => {
                    if let Err(err) =
                        self.play_ambient(project_root, pack, &channel, &path, volume, looping)
                    {
                        errors.push(err);
                    }
                }
                AudioCommand::StopAmbient { channel } => {
                    self.ambient_track_volumes.remove(&channel);
                    if let Some(tx) = &self.worker_tx {
                        let _ = tx.send(AudioWorkerMsg::StopAmbient(channel));
                    }
                }
                AudioCommand::PlaySfxSpatial {
                    path,
                    volume,
                    pitch,
                    pos,
                    max_distance,
                } => {
                    let dx = pos[0] - self.listener_pos[0];
                    let dy = pos[1] - self.listener_pos[1];
                    let dist = (dx * dx + dy * dy).sqrt();
                    let range = max_distance.max(1.0);
                    let norm = (1.0 - dist / range).clamp(0.0, 1.0);
                    let atten = norm * norm;
                    let pan = (dx / range).clamp(-1.0, 1.0);
                    if atten > 0.001
                        && let Err(err) = self.play_sfx_panned(
                            project_root,
                            pack,
                            &path,
                            volume * atten,
                            pitch,
                            pan,
                        )
                    {
                        errors.push(err);
                    }
                }
                AudioCommand::SetListenerPos(pos) => {
                    self.listener_pos = pos;
                }
                AudioCommand::PlaySfxSpatial3D { .. }
                | AudioCommand::SetListener3D { .. }
                | AudioCommand::PlayLoop3D { .. }
                | AudioCommand::SetLoop3D { .. }
                | AudioCommand::StopLoop3D(_)
                | AudioCommand::ResetSpatial3D => {
                    if let Err(err) = self.spatial_command(project_root, pack, cmd) {
                        errors.push(err);
                    }
                }
            }
        }
        errors
    }

    pub fn listener_pos(&self) -> [f32; 2] {
        self.listener_pos
    }

    pub fn listener_pos_3d(&self) -> [f32; 3] {
        self.listener_pos_3d
    }

    fn effective_music_gain(&self) -> f32 {
        (self.music_track_volume * self.music_volume * self.master_volume).clamp(0.0, 4.0)
    }

    fn sync_music_gain(&self) {
        if let Some(tx) = &self.worker_tx {
            let _ = tx.send(AudioWorkerMsg::SetMusicGain(self.effective_music_gain()));
        }
    }

    fn sync_ambient_gains(&self) {
        if let Some(tx) = &self.worker_tx {
            for (ch, &track_vol) in &self.ambient_track_volumes {
                let gain = (track_vol * self.music_volume * self.master_volume).clamp(0.0, 4.0);
                let _ = tx.send(AudioWorkerMsg::SetAmbientGain(ch.clone(), gain));
            }
        }
    }

    fn load_bytes(
        &mut self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel: &str,
    ) -> Result<Arc<[u8]>, String> {
        if is_music_ron(rel) {
            return self.load_music_ron_bytes(project_root, pack, rel);
        }
        if let Some(p) = pack
            && let Some(bytes) = p.read_bytes(rel)
        {
            let key = PathBuf::from(format!("pack://{rel}"));
            if let Some(cached) = self.sfx_cache.get(&key) {
                return Ok(Arc::clone(cached));
            }
            let arc: Arc<[u8]> = Arc::from(bytes);
            self.sfx_cache.insert(key, Arc::clone(&arc));
            return Ok(arc);
        }
        let full = resolve_audio_path(project_root, rel);
        if let Some(bytes) = self.sfx_cache.get(&full) {
            return Ok(Arc::clone(bytes));
        }
        let raw = fs::read(&full)
            .map_err(|e| format!("Failed to read audio {}: {e}", full.display()))?;
        let arc: Arc<[u8]> = Arc::from(raw);
        self.sfx_cache.insert(full, Arc::clone(&arc));
        Ok(arc)
    }

    fn load_music_ron_bytes(
        &mut self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel: &str,
    ) -> Result<Arc<[u8]>, String> {
        let pack_bytes = pack.and_then(|p| p.read_bytes(rel));
        let key = if pack_bytes.is_some() {
            PathBuf::from(format!("pack://{rel}"))
        } else {
            resolve_audio_path(project_root, rel)
        };
        if let Some(cached) = self.sfx_cache.get(&key) {
            return Ok(Arc::clone(cached));
        }
        let text = if let Some(bytes) = pack_bytes {
            String::from_utf8(bytes.to_vec())
                .map_err(|e| format!("Invalid UTF-8 in {rel}: {e}"))?
        } else {
            fs::read_to_string(&key)
                .map_err(|e| format!("Failed to read music spec {}: {e}", key.display()))?
        };
        let spec = flopr_music::MusicSpec::from_ron(&text)
            .map_err(|e| format!("Failed to parse music spec {rel}: {e}"))?;
        let rendered = flopr_music::render_spec(&spec)
            .map_err(|e| format!("Failed to synthesize music {rel}: {e}"))?;
        let arc: Arc<[u8]> = Arc::from(rendered.buffer.to_wav_bytes());
        self.sfx_cache.insert(key, Arc::clone(&arc));
        Ok(arc)
    }

    fn load_sfx_bytes(
        &mut self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel: &str,
    ) -> Result<Arc<[u8]>, String> {
        if !is_sfx_ron(rel) {
            return self.load_bytes(project_root, pack, rel);
        }

        let pack_bytes = pack.and_then(|p| p.read_bytes(rel));
        let key = if pack_bytes.is_some() {
            PathBuf::from(format!("pack://{rel}"))
        } else {
            resolve_audio_path(project_root, rel)
        };

        if let Some(variants) = self.sfx_variants_cache.get(&key)
            && !variants.is_empty()
        {
            let cursor = self.sfx_rr_cursor.entry(key).or_insert(0);
            let idx = *cursor % variants.len();
            *cursor = (idx + 1) % variants.len();
            return Ok(Arc::clone(&variants[idx]));
        }

        let text = if let Some(bytes) = pack_bytes {
            String::from_utf8(bytes.to_vec())
                .map_err(|e| format!("Invalid UTF-8 in {rel}: {e}"))?
        } else {
            fs::read_to_string(&key)
                .map_err(|e| format!("Failed to read sfx spec {}: {e}", key.display()))?
        };

        let spec = flopr_sfx::SfxSpec::from_ron(&text)
            .map_err(|e| format!("Failed to parse sfx spec {rel}: {e}"))?;

        let rendered_list = if spec.variation > 1e-5 {
            flopr_sfx::render_variations(&spec, 4)
        } else {
            flopr_sfx::render_spec(&spec).map(|r| vec![r])
        }
        .map_err(|e| format!("Failed to synthesize {rel}: {e}"))?;

        let variants: Vec<Arc<[u8]>> = rendered_list
            .into_iter()
            .map(|r| Arc::from(r.buffer.to_wav_bytes()))
            .collect();
        let first = Arc::clone(&variants[0]);
        let next_cursor = 1 % variants.len();
        self.sfx_variants_cache.insert(key.clone(), variants);
        self.sfx_rr_cursor.insert(key, next_cursor);
        Ok(first)
    }

    pub fn play_sfx_buffer(
        &mut self,
        buffer: &flopr_sfx::AudioBuffer,
        volume: f32,
    ) -> Result<(), String> {
        let bytes: Arc<[u8]> = Arc::from(buffer.to_wav_bytes());
        let gain = (volume.max(0.0) * self.sfx_volume * self.master_volume).clamp(0.0, 4.0);
        if let Some(tx) = &self.worker_tx {
            tx.send(AudioWorkerMsg::PlaySfx {
                bytes,
                rel: String::from("<memory>"),
                gain,
                speed: 1.0,
                pan: 0.0,
            })
            .map_err(|_| String::from("Audio worker disconnected"))?;
            Ok(())
        } else {
            let _ = Decoder::new(Cursor::new(bytes))
                .map_err(|e| format!("Audio decode error (<memory>): {e}"))?;
            self.report_unavailable_once()
        }
    }

    pub fn play_pcm(
        &mut self,
        samples: &[f32],
        sample_rate: u32,
        channels: u16,
        volume: f32,
    ) -> Result<(), String> {
        let buf = if channels <= 1 {
            flopr_sfx::AudioBuffer::from_mono(samples.to_vec(), sample_rate)
        } else {
            let ch = channels as usize;
            let frames = samples.len() / ch;
            let mut left = Vec::with_capacity(frames);
            let mut right = Vec::with_capacity(frames);
            for i in 0..frames {
                let base = i * ch;
                left.push(samples[base]);
                right.push(samples[base + 1]);
            }
            flopr_sfx::AudioBuffer {
                left,
                right,
                sample_rate,
            }
        };
        self.play_sfx_buffer(&buf, volume)
    }

    fn report_unavailable_once(&mut self) -> Result<(), String> {
        if !self.silent && !self.unavailable_warned {
            self.unavailable_warned = true;
            let detail = self.init_error.as_deref().unwrap_or("no audio device");
            return Err(format!("Audio playback skipped: {detail}"));
        }
        Ok(())
    }

    fn play_sfx(
        &mut self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel: &str,
        volume: f32,
        pitch: f32,
    ) -> Result<(), String> {
        self.play_sfx_panned(project_root, pack, rel, volume, pitch, 0.0)
    }

    fn play_sfx_panned(
        &mut self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel: &str,
        volume: f32,
        pitch: f32,
        pan: f32,
    ) -> Result<(), String> {
        let bytes = self.load_sfx_bytes(project_root, pack, rel)?;
        let gain = (volume.max(0.0) * self.sfx_volume * self.master_volume).clamp(0.0, 4.0);
        let speed = pitch.clamp(0.25, 4.0);
        let clamped_pan = pan.clamp(-1.0, 1.0);
        if let Some(tx) = &self.worker_tx {
            tx.send(AudioWorkerMsg::PlaySfx {
                bytes,
                rel: rel.to_string(),
                gain,
                speed,
                pan: clamped_pan,
            })
            .map_err(|_| String::from("Audio worker disconnected"))?;
            Ok(())
        } else {
            let _ = Decoder::new(Cursor::new(bytes))
                .map_err(|e| format!("Audio decode error ({rel}): {e}"))?;
            self.report_unavailable_once()
        }
    }

    fn play_music(
        &mut self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel: &str,
        volume: f32,
        looping: bool,
    ) -> Result<(), String> {
        let bytes = self.load_bytes(project_root, pack, rel)?;
        self.music_track_volume = volume.max(0.0);
        let gain = self.effective_music_gain();
        if let Some(tx) = &self.worker_tx {
            tx.send(AudioWorkerMsg::PlayMusic {
                bytes,
                rel: rel.to_string(),
                gain,
                looping,
            })
            .map_err(|_| String::from("Audio worker disconnected"))?;
            Ok(())
        } else {
            let _ = Decoder::new(Cursor::new(bytes))
                .map_err(|e| format!("Audio decode error ({rel}): {e}"))?;
            self.report_unavailable_once()
        }
    }

    fn crossfade_music(
        &mut self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        rel: &str,
        volume: f32,
        looping: bool,
        duration: f32,
    ) -> Result<(), String> {
        if duration <= 0.01 {
            return self.play_music(project_root, pack, rel, volume, looping);
        }
        let bytes = self.load_bytes(project_root, pack, rel)?;
        self.music_track_volume = volume.max(0.0);
        let gain = self.effective_music_gain();
        if let Some(tx) = &self.worker_tx {
            tx.send(AudioWorkerMsg::CrossfadeMusic {
                bytes,
                rel: rel.to_string(),
                gain,
                looping,
                duration,
            })
            .map_err(|_| String::from("Audio worker disconnected"))?;
            Ok(())
        } else {
            let _ = Decoder::new(Cursor::new(bytes))
                .map_err(|e| format!("Audio decode error ({rel}): {e}"))?;
            self.report_unavailable_once()
        }
    }

    fn play_ambient(
        &mut self,
        project_root: Option<&Path>,
        pack: Option<&AssetPack>,
        channel: &str,
        rel: &str,
        volume: f32,
        looping: bool,
    ) -> Result<(), String> {
        let bytes = self.load_bytes(project_root, pack, rel)?;
        let track_vol = volume.max(0.0);
        self.ambient_track_volumes
            .insert(channel.to_string(), track_vol);
        let gain = (track_vol * self.music_volume * self.master_volume).clamp(0.0, 4.0);
        if let Some(tx) = &self.worker_tx {
            tx.send(AudioWorkerMsg::PlayAmbient {
                channel: channel.to_string(),
                bytes,
                rel: rel.to_string(),
                gain,
                looping,
            })
            .map_err(|_| String::from("Audio worker disconnected"))?;
            Ok(())
        } else {
            let _ = Decoder::new(Cursor::new(bytes))
                .map_err(|e| format!("Audio decode error ({rel}): {e}"))?;
            self.report_unavailable_once()
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn open_audio_sink() -> Result<MixerDeviceSink, String> {
    let primary = DeviceSinkBuilder::from_default_device()
        .and_then(|builder| builder.open_sink_or_fallback());
    match primary {
        Ok(mut sink) => {
            sink.log_on_drop(false);
            Ok(sink)
        }
        Err(primary_err) => match DeviceSinkBuilder::open_default_sink() {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                Ok(sink)
            }
            Err(fallback_err) => Err(format!(
                "Audio output unavailable ({primary_err}; fallback: {fallback_err})"
            )),
        },
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_music_player(
    mixer: &rodio::mixer::Mixer,
    bytes: Arc<[u8]>,
    rel: &str,
    gain: f32,
    looping: bool,
) -> Result<Player, String> {
    if looping {
        Decoder::new_looped(Cursor::new(bytes))
            .map(|src| {
                let player = Player::connect_new(mixer);
                player.set_volume(gain);
                player.append(src);
                player
            })
            .map_err(|e| format!("Audio decode error ({rel}): {e}"))
    } else {
        Decoder::new(Cursor::new(bytes))
            .map(|src| {
                let player = Player::connect_new(mixer);
                player.set_volume(gain);
                player.append(src);
                player
            })
            .map_err(|e| format!("Audio decode error ({rel}): {e}"))
    }
}

const MAX_SFX_VOICES: usize = 32;

#[cfg(not(target_arch = "wasm32"))]
fn audio_worker_loop(
    sink: MixerDeviceSink,
    rx: mpsc::Receiver<AudioWorkerMsg>,
    error_tx: Sender<String>,
) {
    #[cfg(any(target_os = "android", test))]
    let suspension = output_gate::Suspension::default();
    #[cfg(any(target_os = "android", test))]
    let mixer = &suspension.attach(sink.mixer(), sink.config().channel_count(), sink.config().sample_rate());
    #[cfg(not(any(target_os = "android", test)))]
    let mixer = sink.mixer();
    let mut music_player: Option<Player> = None;
    let mut ambient_players: HashMap<String, Player> = HashMap::new();
    let mut sfx_players: Vec<Player> = Vec::new();
    let mut fading_out: Option<(Player, f32, Instant, f32)> = None;
    let mut fading_in: Option<(f32, Instant, f32)> = None;

    loop {
        let msg = if fading_out.is_some() || fading_in.is_some() {
            match rx.recv_timeout(Duration::from_millis(16)) {
                Ok(m) => Some(m),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => break,
            }
        };

        if let Some(m) = msg {
            match m {
                #[cfg(any(target_os = "android", test))]
                AudioWorkerMsg::SuspendOutput(value) => suspension.set(value),
                AudioWorkerMsg::Play3D { bytes, rel, speed, looping, control } => {
                    if control.stopped() {
                        continue;
                    }
                    if looping {
                        match Decoder::new_looped(Cursor::new(bytes)) {
                            Ok(source) => {
                                mixer.add(stereo::Stereo::new(source, control, true));
                            }
                            Err(e) => {
                                control.stop();
                                let _ = error_tx.send(format!("Audio decode error ({rel}): {e}"));
                            }
                        }
                    } else {
                        match Decoder::new(Cursor::new(bytes)) {
                            Ok(source) => {
                                sfx_players.retain(|p| !p.empty());
                                while sfx_players.len() >= MAX_SFX_VOICES {
                                    sfx_players.remove(0).stop();
                                }
                                let player = Player::connect_new(mixer);
                                player.append(stereo::Stereo::new(source.speed(speed), control, false));
                                sfx_players.push(player);
                            }
                            Err(e) => {
                                control.stop();
                                let _ = error_tx.send(format!("Audio decode error ({rel}): {e}"));
                            }
                        }
                    }
                }
                AudioWorkerMsg::PlaySfx {
                    bytes,
                    rel,
                    gain,
                    speed,
                    pan,
                } => {
                    sfx_players.retain(|p| !p.empty());
                    while sfx_players.len() >= MAX_SFX_VOICES {
                        let oldest = sfx_players.remove(0);
                        oldest.stop();
                    }
                    match Decoder::new(Cursor::new(bytes)) {
                        Ok(source) => {
                            let player = Player::connect_new(mixer);
                            if pan.abs() > 0.001 {
                                let left = ((1.0 - pan) * 0.5).max(0.0).sqrt();
                                let right = ((1.0 + pan) * 0.5).max(0.0).sqrt();
                                let panned = ChannelVolume::new(
                                    source.speed(speed),
                                    vec![gain * left, gain * right],
                                );
                                player.append(panned);
                            } else {
                                player.append(source.speed(speed).amplify(gain));
                            }
                            sfx_players.push(player);
                        }
                        Err(e) => {
                            let _ = error_tx.send(format!("Audio decode error ({rel}): {e}"));
                        }
                    }
                }
                AudioWorkerMsg::PlayMusic {
                    bytes,
                    rel,
                    gain,
                    looping,
                } => {
                    fading_out = None;
                    fading_in = None;
                    match spawn_music_player(mixer, bytes, &rel, gain, looping) {
                        Ok(player) => {
                            music_player = Some(player);
                        }
                        Err(err) => {
                            let _ = error_tx.send(err);
                        }
                    }
                }
                AudioWorkerMsg::CrossfadeMusic {
                    bytes,
                    rel,
                    gain,
                    looping,
                    duration,
                } => {
                    let dur = duration.max(0.05);
                    if let Some(old_player) = music_player.take() {
                        let start_vol = old_player.volume();
                        fading_out = Some((old_player, start_vol, Instant::now(), dur));
                    }
                    match spawn_music_player(mixer, bytes, &rel, 0.0, looping) {
                        Ok(player) => {
                            music_player = Some(player);
                            fading_in = Some((gain, Instant::now(), dur));
                        }
                        Err(err) => {
                            let _ = error_tx.send(err);
                        }
                    }
                }
                AudioWorkerMsg::PlayAmbient {
                    channel,
                    bytes,
                    rel,
                    gain,
                    looping,
                } => match spawn_music_player(mixer, bytes, &rel, gain, looping) {
                    Ok(player) => {
                        ambient_players.insert(channel, player);
                    }
                    Err(err) => {
                        let _ = error_tx.send(err);
                    }
                },
                AudioWorkerMsg::StopAmbient(channel) => {
                    ambient_players.remove(&channel);
                }
                AudioWorkerMsg::SetAmbientGain(channel, gain) => {
                    if let Some(player) = ambient_players.get(&channel) {
                        player.set_volume(gain);
                    }
                }
                AudioWorkerMsg::PauseMusic => {
                    if let Some(player) = &music_player {
                        player.pause();
                    }
                }
                AudioWorkerMsg::ResumeMusic => {
                    if let Some(player) = &music_player {
                        player.play();
                    }
                }
                AudioWorkerMsg::StopMusic => {
                    fading_out = None;
                    fading_in = None;
                    music_player = None;
                }
                AudioWorkerMsg::StopAll => {
                    fading_out = None;
                    fading_in = None;
                    music_player = None;
                    for (_, p) in ambient_players.drain() {
                        p.stop();
                    }
                    for p in sfx_players.drain(..) {
                        p.stop();
                    }
                }
                AudioWorkerMsg::SetMusicGain(gain) => {
                    if let Some((_, _, _)) = fading_in {
                        if let Some((target, _, _)) = fading_in.as_mut() {
                            *target = gain;
                        }
                    } else if let Some(player) = &music_player {
                        player.set_volume(gain);
                    }
                }
            }
        }

        if let Some((player, start_vol, started, dur)) = &fading_out {
            let t = (started.elapsed().as_secs_f32() / *dur).clamp(0.0, 1.0);
            player.set_volume(start_vol * (1.0 - t));
            if t >= 1.0 {
                fading_out = None;
            }
        }
        if let Some((target_gain, started, dur)) = fading_in {
            let t = (started.elapsed().as_secs_f32() / dur).clamp(0.0, 1.0);
            if let Some(player) = &music_player {
                player.set_volume(target_gain * t);
            }
            if t >= 1.0 {
                fading_in = None;
            }
        }
    }
}

fn is_sfx_ron(rel: &str) -> bool {
    rel.to_ascii_lowercase().ends_with(".sfx.ron")
}

fn is_music_ron(rel: &str) -> bool {
    rel.to_ascii_lowercase().ends_with(".music.ron")
}

fn resolve_audio_path(project_root: Option<&Path>, rel: &str) -> PathBuf {
    let p = PathBuf::from(rel);
    if p.is_absolute() {
        p
    } else if let Some(root) = project_root {
        root.join(p)
    } else {
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_wav_bytes() -> Vec<u8> {
        let sample_rate: u32 = 8000;
        let num_samples: u32 = 160;
        let data_size = num_samples * 2;
        let mut out = Vec::with_capacity(44 + data_size as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_size).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_size.to_le_bytes());
        for i in 0..num_samples {
            let sample = if (i / 10) % 2 == 0 { 4000i16 } else { -4000i16 };
            out.extend_from_slice(&sample.to_le_bytes());
        }
        out
    }

    #[test]
    fn silent_audio_engine_validates_wav_and_volume() {
        let dir = std::env::temp_dir().join("flopr_audio_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("beep.wav");
        fs::write(&wav_path, minimal_wav_bytes()).unwrap();

        let mut engine = AudioEngine::new_silent();
        assert!(!engine.is_available());
        assert!(engine.init_error().is_none());
        let errors = engine.process_commands(
            Some(&dir),
            vec![
                AudioCommand::SetMasterVolume(0.5),
                AudioCommand::SetSfxVolume(0.6),
                AudioCommand::SetMusicVolume(0.4),
                AudioCommand::PlaySfx {
                    path: String::from("beep.wav"),
                    volume: 0.8,
                    pitch: 1.25,
                },
                AudioCommand::PlayMusic {
                    path: String::from("beep.wav"),
                    volume: 0.9,
                    looping: true,
                },
                AudioCommand::PauseMusic,
                AudioCommand::ResumeMusic,
                AudioCommand::SetMasterVolume(0.75),
                AudioCommand::StopMusic,
            ],
        );
        assert!(errors.is_empty());
        assert!((engine.master_volume() - 0.75).abs() < 0.001);
        assert!((engine.sfx_volume() - 0.6).abs() < 0.001);
        assert!((engine.music_volume() - 0.4).abs() < 0.001);

        let missing = engine.process_commands(
            Some(&dir),
            vec![AudioCommand::PlaySfx {
                path: String::from("missing.wav"),
                volume: 1.0,
                pitch: 1.0,
            }],
        );
        assert_eq!(missing.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn spatial_3d_audio_commands_update_listener_and_atten() {
        let dir = std::env::temp_dir().join("flopr_audio_3d_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("beep.wav"), minimal_wav_bytes()).unwrap();

        let mut engine = AudioEngine::new_silent();
        let errors = engine.process_commands(
            Some(&dir),
            vec![
                AudioCommand::SetListener3D {
                    pos: [1.0, 2.0, 3.0],
                    forward: [0.0, 0.0, -1.0],
                    up: [0.0, 1.0, 0.0],
                },
                AudioCommand::PlaySfxSpatial3D {
                    path: String::from("beep.wav"),
                    volume: 0.9,
                    pitch: 1.0,
                    pos: [4.0, 2.0, 3.0],
                    max_distance: 20.0,
                },
                AudioCommand::PlaySfxSpatial3D {
                    path: String::from("missing_far.wav"),
                    volume: 0.9,
                    pitch: 1.0,
                    pos: [100.0, 0.0, 0.0],
                    max_distance: 10.0,
                },
            ],
        );
        assert!(errors.is_empty());
        assert_eq!(engine.listener_pos_3d(), [1.0, 2.0, 3.0]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unavailable_non_silent_engine_reports_error_once() {
        let dir = std::env::temp_dir().join("flopr_audio_unavail_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("beep.wav"), minimal_wav_bytes()).unwrap();

        let mut engine = AudioEngine::unavailable(String::from("No output device"));
        assert!(!engine.is_available());
        assert_eq!(engine.init_error(), Some("No output device"));

        let first = engine.process_commands(
            Some(&dir),
            vec![
                AudioCommand::PlaySfx {
                    path: String::from("beep.wav"),
                    volume: 1.0,
                    pitch: 1.0,
                },
                AudioCommand::PlaySfx {
                    path: String::from("beep.wav"),
                    volume: 1.0,
                    pitch: 1.0,
                },
                AudioCommand::PlayMusic {
                    path: String::from("beep.wav"),
                    volume: 1.0,
                    looping: true,
                },
            ],
        );
        assert_eq!(first.len(), 1);
        assert!(first[0].contains("No output device"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage5_crossfade_ambient_and_spatial_audio() {
        let dir = std::env::temp_dir().join("flopr_audio_stage5_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("tone.wav"), minimal_wav_bytes()).unwrap();

        let mut engine = AudioEngine::new_silent();
        let errs = engine.process_commands(
            Some(&dir),
            vec![
                AudioCommand::SetListenerPos([10.0, 0.0]),
                AudioCommand::PlaySfxSpatial {
                    path: String::from("tone.wav"),
                    volume: 1.0,
                    pitch: 1.0,
                    pos: [25.0, 0.0],
                    max_distance: 100.0,
                },
                AudioCommand::PlaySfxSpatial {
                    path: String::from("tone.wav"),
                    volume: 1.0,
                    pitch: 1.0,
                    pos: [500.0, 0.0],
                    max_distance: 100.0,
                },
                AudioCommand::CrossfadeMusic {
                    path: String::from("tone.wav"),
                    volume: 0.8,
                    looping: true,
                    duration: 0.5,
                },
                AudioCommand::PlayAmbient {
                    channel: String::from("wind"),
                    path: String::from("tone.wav"),
                    volume: 0.4,
                    looping: true,
                },
                AudioCommand::SetMasterVolume(0.5),
                AudioCommand::StopAmbient {
                    channel: String::from("wind"),
                },
            ],
        );
        assert!(errs.is_empty());
        assert_eq!(engine.listener_pos(), [10.0, 0.0]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn block3_spatial_panning_stop_all_and_clear_cache() {
        let dir = std::env::temp_dir().join("flopr_audio_block3_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("tone.wav"), minimal_wav_bytes()).unwrap();

        let mut engine = AudioEngine::new_silent();
        let errs = engine.process_commands(
            Some(&dir),
            vec![
                AudioCommand::SetListenerPos([0.0, 0.0]),
                AudioCommand::PlaySfxSpatial {
                    path: String::from("tone.wav"),
                    volume: 1.0,
                    pitch: 1.0,
                    pos: [60.0, 0.0],
                    max_distance: 120.0,
                },
                AudioCommand::PlayAmbient {
                    channel: String::from("rain"),
                    path: String::from("tone.wav"),
                    volume: 0.3,
                    looping: true,
                },
            ],
        );
        assert!(errs.is_empty());
        engine.stop_all();
        engine.clear_cache();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sfx_ron_playback_round_robin_and_invalidate() {
        let dir = std::env::temp_dir().join("flopr_audio_sfx_ron_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut spec = flopr_sfx::SfxSpec::from_preset(flopr_sfx::PresetKind::Hit);
        spec.variation = 0.25;
        let ron_text = spec.to_ron_pretty().unwrap();
        let rel = "hit.sfx.ron";
        let full = dir.join(rel);
        fs::write(&full, ron_text).unwrap();

        let mut engine = AudioEngine::new_silent();
        let errs1 = engine.process_commands(
            Some(&dir),
            vec![AudioCommand::PlaySfx {
                path: String::from(rel),
                volume: 0.8,
                pitch: 1.0,
            }],
        );
        assert!(errs1.is_empty(), "{errs1:?}");
        assert_eq!(engine.sfx_variants_cache.get(&full).map(|v| v.len()), Some(4));
        assert_eq!(engine.sfx_rr_cursor.get(&full).copied(), Some(1));

        let errs2 = engine.process_commands(
            Some(&dir),
            vec![AudioCommand::PlaySfx {
                path: String::from(rel),
                volume: 0.8,
                pitch: 1.0,
            }],
        );
        assert!(errs2.is_empty(), "{errs2:?}");
        assert_eq!(engine.sfx_rr_cursor.get(&full).copied(), Some(2));

        engine.invalidate_audio(Some(&dir), rel);
        assert!(!engine.sfx_variants_cache.contains_key(&full));
        assert!(!engine.sfx_rr_cursor.contains_key(&full));

        let rendered = flopr_sfx::render_spec(&spec).unwrap();
        assert!(engine.play_sfx_buffer(&rendered.buffer, 0.7).is_ok());
        let interleaved = rendered.buffer.to_interleaved_f32();
        assert!(
            engine
                .play_pcm(&interleaved, rendered.buffer.sample_rate, 2, 0.7)
                .is_ok()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn music_ron_loads_caches_and_invalidates() {
        let dir = std::env::temp_dir().join("flopr_audio_music_ron_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut spec =
            flopr_music::MusicSpec::from_preset(flopr_music::MusicPresetKind::LoFiMenu, 77);
        if let Some(p) = &mut spec.preset {
            p.bars = Some(1);
        }
        let rel = "theme.music.ron";
        let full = dir.join(rel);
        fs::write(&full, spec.to_ron_pretty().unwrap()).unwrap();

        let mut engine = AudioEngine::new_silent();
        let errs = engine.process_commands(
            Some(&dir),
            vec![AudioCommand::PlayMusic {
                path: String::from(rel),
                volume: 0.7,
                looping: true,
            }],
        );
        assert!(errs.is_empty(), "{errs:?}");
        assert!(engine.sfx_cache.contains_key(&full));

        engine.invalidate_audio(Some(&dir), rel);
        assert!(!engine.sfx_cache.contains_key(&full));

        let _ = fs::remove_dir_all(&dir);
    }
}
