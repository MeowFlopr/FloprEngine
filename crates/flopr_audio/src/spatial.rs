use super::{AssetPack, AudioCommand, AudioEngine, AudioWorkerMsg, Cursor, Decoder, Path};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

const MAX_LOOPS: usize = 32;

#[derive(Default)]
pub(super) struct Stage {
    loops: HashMap<String, Emitter>,
    shots: Vec<Emitter>,
}

struct Emitter {
    path: String,
    pos: [f32; 3],
    range: f32,
    volume: f32,
    occlusion: f32,
    control: Arc<Control>,
}

#[derive(Default)]
pub(super) struct Control {
    left: AtomicU32,
    right: AtomicU32,
    occlusion: AtomicU32,
    stopped: AtomicBool,
}

impl Control {
    fn publish(&self, gain: f32, pan: f32, occlusion: f32) {
        let scale = gain * (1.0 - 0.75 * occlusion);
        let left = scale * (0.5 * (1.0 - pan)).sqrt();
        let right = scale * (0.5 * (1.0 + pan)).sqrt();
        self.left.store(left.to_bits(), Relaxed);
        self.right.store(right.to_bits(), Relaxed);
        self.occlusion.store(occlusion.to_bits(), Relaxed);
    }

    pub(super) fn stopped(&self) -> bool {
        self.stopped.load(Relaxed)
    }

    pub(super) fn stop(&self) {
        self.stopped.store(true, Relaxed);
    }

    #[cfg(any(test, not(target_arch = "wasm32")))]
    pub(super) fn read(&self) -> [f32; 3] {
        [
            f32::from_bits(self.left.load(Relaxed)),
            f32::from_bits(self.right.load(Relaxed)),
            f32::from_bits(self.occlusion.load(Relaxed)),
        ]
    }
}

fn unit(v: [f32; 3]) -> Option<[f32; 3]> {
    let len = v[0].hypot(v[1]).hypot(v[2]);
    (len.is_finite() && len > 1e-5).then(|| v.map(|c| c / len))
}

fn cross([a, b, c]: [f32; 3], [d, e, f]: [f32; 3]) -> [f32; 3] {
    [b * f - c * e, c * d - a * f, a * e - b * d]
}

fn right(forward: [f32; 3], up: [f32; 3]) -> [f32; 3] {
    unit(cross(forward, up))
        .or_else(|| unit(cross(forward, [0.0, 1.0, 0.0])))
        .unwrap_or([1.0, 0.0, 0.0])
}

fn spatial_mix(listener: [f32; 3], axis: [f32; 3], pos: [f32; 3], range: f32) -> (f32, f32) {
    let [x, y, z] = [
        pos[0] - listener[0],
        pos[1] - listener[1],
        pos[2] - listener[2],
    ];
    let dist = x.hypot(y).hypot(z);
    if !dist.is_finite() || !range.is_finite() || dist >= range.max(0.5) {
        return (0.0, 0.0);
    }
    let factor = 1.0 - dist / range.max(0.5);
    let dot = x * axis[0] + y * axis[1] + z * axis[2];
    let pan = dot / dist.max(0.10);
    (factor * factor, pan.clamp(-1.0, 1.0))
}

impl Emitter {
    fn update(&self, listener: [f32; 3], axis: [f32; 3], bus: f32) -> f32 {
        let (atten, pan) = spatial_mix(listener, axis, self.pos, self.range);
        let value = self.volume * bus * atten;
        let gain = if value.is_finite() {
            value.clamp(0.0, 4.0)
        } else {
            0.0
        };
        self.control.publish(gain, pan, self.occlusion);
        atten
    }
}

impl Drop for Emitter {
    fn drop(&mut self) {
        self.control.stop();
    }
}

impl AudioEngine {
    pub(super) fn sync_spatial(&mut self) {
        let axis = right(self.listener_forward_3d, self.listener_up_3d);
        let bus = self.sfx_volume * self.master_volume;
        self.stage
            .shots
            .retain(|voice| Arc::strong_count(&voice.control) > 1 && !voice.control.stopped());
        self.stage.loops.retain(|_, voice| !voice.control.stopped());
        for voice in self.stage.loops.values().chain(self.stage.shots.iter()) {
            voice.update(self.listener_pos_3d, axis, bus);
        }
    }

    pub(super) fn clear_spatial(&mut self) {
        self.stage.loops.clear();
        self.stage.shots.clear();
        self.listener_pos_3d = [0.0; 3];
        self.listener_forward_3d = [0.0, 0.0, -1.0];
        self.listener_up_3d = [0.0, 1.0, 0.0];
    }

    pub(super) fn spatial_command(
        &mut self,
        root: Option<&Path>,
        pack: Option<&AssetPack>,
        cmd: AudioCommand,
    ) -> Result<(), String> {
        let (channel, path, pos, range, volume, pitch) = match cmd {
            AudioCommand::SetListener3D { pos, forward, up } => {
                if pos.iter().all(|v| v.is_finite()) {
                    self.listener_pos_3d = pos;
                }
                self.listener_forward_3d = unit(forward).unwrap_or([0.0, 0.0, -1.0]);
                self.listener_up_3d = unit(up).unwrap_or([0.0, 1.0, 0.0]);
                self.sync_spatial();
                return Ok(());
            }
            AudioCommand::SetLoop3D {
                channel,
                pos,
                volume,
                occlusion,
            } => {
                if let Some(voice) = self.stage.loops.get_mut(&channel) {
                    voice.pos = pos;
                    voice.volume = volume;
                    voice.occlusion = if occlusion.is_finite() {
                        occlusion.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    voice.update(
                        self.listener_pos_3d,
                        right(self.listener_forward_3d, self.listener_up_3d),
                        self.sfx_volume * self.master_volume,
                    );
                }
                return Ok(());
            }
            AudioCommand::StopLoop3D(channel) => {
                self.stage.loops.remove(&channel);
                return Ok(());
            }
            AudioCommand::ResetSpatial3D => {
                self.clear_spatial();
                return Ok(());
            }
            AudioCommand::PlaySfxSpatial3D {
                path,
                volume,
                pitch,
                pos,
                max_distance,
            } => (None, path, pos, max_distance, volume, pitch),
            AudioCommand::PlayLoop3D {
                channel,
                path,
                volume,
                pos,
                max_distance,
            } => (Some(channel), path, pos, max_distance, volume, 1.0),
            _ => unreachable!(),
        };
        let axis = right(self.listener_forward_3d, self.listener_up_3d);
        let bus = self.sfx_volume * self.master_volume;
        if let Some(key) = &channel {
            if key.trim().is_empty() {
                return Err("Spatial loop needs a non-empty channel".to_owned());
            }
            if let Some(voice) = self.stage.loops.get_mut(key)
                && voice.path == path
                && !voice.control.stopped()
            {
                voice.pos = pos;
                voice.volume = volume;
                voice.range = range;
                voice.update(self.listener_pos_3d, axis, bus);
                return Ok(());
            }
            self.stage.loops.retain(|_, voice| !voice.control.stopped());
            if !self.stage.loops.contains_key(key) && self.stage.loops.len() >= MAX_LOOPS {
                return Err(format!("Too many 3D loops, limit is {MAX_LOOPS}"));
            }
        }
        let voice = Emitter {
            path,
            pos,
            range,
            volume,
            occlusion: 0.0,
            control: Arc::default(),
        };
        if voice.update(self.listener_pos_3d, axis, bus) <= 0.001 && channel.is_none() {
            return Ok(());
        }
        let bytes = self.load_sfx_bytes(root, pack, &voice.path)?;
        if let Some(tx) = &self.worker_tx {
            tx.send(AudioWorkerMsg::Play3D {
                bytes,
                rel: voice.path.clone(),
                speed: if pitch.is_finite() {
                    pitch.clamp(0.25, 4.0)
                } else {
                    1.0
                },
                control: Arc::clone(&voice.control),
                looping: channel.is_some(),
            })
            .map_err(|_| String::from("Audio worker disconnected"))?;
        } else {
            let _ = Decoder::new(Cursor::new(bytes))
                .map_err(|e| format!("Audio decode error ({}): {e}", voice.path))?;
            self.report_unavailable_once()?;
        }
        if let Some(channel) = channel {
            self.stage.loops.insert(channel, voice);
        } else if self.worker_tx.is_some() {
            self.stage
                .shots
                .retain(|v| Arc::strong_count(&v.control) > 1 && !v.control.stopped());
            if self.stage.shots.len() >= super::MAX_SFX_VOICES {
                self.stage.shots.remove(0);
            }
            self.stage.shots.push(voice);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
