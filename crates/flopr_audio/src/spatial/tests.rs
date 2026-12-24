use super::*;
use std::sync::mpsc;

fn fixture() -> AudioEngine {
    let mut engine = AudioEngine::new_silent();
    let wav =
        flopr_sfx::AudioBuffer::from_mono([0.5, 0.5, -0.5, -0.5].repeat(40), 8000).to_wav_bytes();
    engine.sfx_cache.insert("fan.wav".into(), Arc::from(wav));
    engine
}

fn start(channel: &str, x: f32) -> AudioCommand {
    AudioCommand::PlayLoop3D {
        channel: channel.into(),
        path: "fan.wav".into(),
        pos: [x, 0.0, 0.0],
        max_distance: 10.0,
        volume: 1.0,
    }
}

fn listener(x: f32, forward: f32) -> AudioCommand {
    AudioCommand::SetListener3D {
        pos: [x, 0.0, 0.0],
        forward: [0.0, 0.0, forward],
        up: [0.0, 1.0, 0.0],
    }
}

fn apply(engine: &mut AudioEngine, commands: Vec<AudioCommand>) {
    let errors = engine.process_commands(None, commands);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn silent_loop_keeps_phase_out_of_range_and_tracks_listener_bus_and_occlusion() {
    let mut engine = fixture();
    apply(&mut engine, vec![start("vent", 15.0)]);
    let control = engine.stage.loops["vent"].control.clone();
    assert_eq!(control.read(), [0.0; 3]);
    apply(&mut engine, vec![listener(10.0, -2.0)]);
    assert_eq!(control.read(), [0.0, 0.25, 0.0]);
    apply(
        &mut engine,
        vec![
            start("vent", 15.0),
            listener(10.0, 2.0),
            AudioCommand::SetMasterVolume(0.5),
            AudioCommand::SetSfxVolume(0.5),
        ],
    );
    assert!(Arc::ptr_eq(&control, &engine.stage.loops["vent"].control));
    assert_eq!(control.read(), [0.0625, 0.0, 0.0]);
    apply(
        &mut engine,
        vec![AudioCommand::SetLoop3D {
            channel: "vent".into(),
            pos: [5.0, 0.0, 0.0],
            volume: 0.5,
            occlusion: 3.0,
        }],
    );
    assert_eq!(control.read(), [0.0, 0.0078125, 1.0]);
    apply(&mut engine, vec![AudioCommand::ResetSpatial3D]);
    assert!(control.stopped() && engine.stage.loops.is_empty());
    assert_eq!(engine.listener_pos_3d, [0.0; 3]);
}

#[test]
fn channel_limits_replacements_and_global_stop_are_deterministic() {
    let mut engine = fixture();
    apply(
        &mut engine,
        (0..MAX_LOOPS).map(|i| start(&i.to_string(), 1.0)).collect(),
    );
    assert_eq!(
        engine
            .process_commands(None, vec![start("", 1.0), start("overflow", 0.0)])
            .len(),
        2
    );
    let old = engine.stage.loops["0"].control.clone();
    let mut replacement = start("0", 1.0);
    if let AudioCommand::PlayLoop3D { path, .. } = &mut replacement {
        *path = "fan2.wav".into();
    }
    assert_eq!(
        engine
            .process_commands(None, vec![replacement.clone()])
            .len(),
        1
    );
    assert!(!old.stopped());
    let bytes = engine.sfx_cache.values().next().unwrap().clone();
    engine.sfx_cache.insert("fan2.wav".into(), bytes);
    apply(&mut engine, vec![replacement]);
    assert!(old.stopped());
    let new = engine.stage.loops["0"].control.clone();
    assert!(!new.stopped());
    engine.stop_all();
    assert!(new.stopped() && engine.stage.loops.is_empty());
}

#[test]
fn near_field_center_is_continuous_and_invalid_inputs_stay_finite() {
    let mut engine = fixture();
    apply(&mut engine, vec![listener(0.0, 0.0), start("near", 0.0)]);
    let control = engine.stage.loops["near"].control.clone();
    let [l, r, _] = control.read();
    assert_eq!(l, r);
    assert!((l * l + r * r - 1.0).abs() < 1e-5);
    apply(&mut engine, vec![start("near", 1.0e-5)]);
    let [l, r, _] = control.read();
    assert!(l < r && r - l < 0.001);
    apply(
        &mut engine,
        vec![listener(f32::NAN, f32::INFINITY), start("near", f32::NAN)],
    );
    assert_eq!(control.read(), [0.0; 3]);
}

#[test]
fn one_shots_follow_listener_until_decoder_finishes_and_far_shots_skip_io() {
    let mut engine = fixture();
    let (tx, rx) = mpsc::channel();
    engine.worker_tx = Some(tx);
    let shot = |path: &str, x: f32| AudioCommand::PlaySfxSpatial3D {
        path: path.into(),
        pos: [x, 0.0, 0.0],
        max_distance: 10.0,
        volume: 1.0,
        pitch: 1.2,
    };
    apply(
        &mut engine,
        vec![shot("missing.wav", 20.0), shot("fan.wav", 5.0)],
    );
    let AudioWorkerMsg::Play3D {
        control,
        looping: false,
        speed: 1.2,
        ..
    } = rx.try_recv().unwrap()
    else {
        panic!("expected 3D shot");
    };
    assert!(rx.try_recv().is_err());
    assert_eq!(control.read(), [0.0, 0.25, 0.0]);
    apply(&mut engine, vec![listener(0.0, 1.0)]);
    assert_eq!(control.read(), [0.25, 0.0, 0.0]);
    drop(control);
    apply(&mut engine, vec![listener(0.0, 1.0)]);
    assert!(engine.stage.shots.is_empty());
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn real_looped_decoder_preserves_stereo_level_moves_filters_and_releases() {
    use crate::stereo::Stereo;
    use rodio::Source;
    let mut engine = fixture();
    let (tx, rx) = mpsc::channel();
    engine.worker_tx = Some(tx);
    apply(&mut engine, vec![start("vent", 5.0)]);
    let AudioWorkerMsg::Play3D {
        control,
        looping: true,
        bytes,
        ..
    } = rx.try_recv().unwrap()
    else {
        panic!("expected 3D loop");
    };
    let source = Decoder::new_looped(Cursor::new(bytes)).unwrap();
    let mut stereo = Stereo::new(source, control, true);
    assert_eq!(stereo.channels().get(), 2);
    assert_eq!(stereo.sample_rate().get(), 8000);
    let measure = |out: &mut dyn Iterator<Item = f32>| {
        for _ in 0..960 {
            out.next().unwrap();
        }
        let mut peak = [0.0f32; 2];
        for _ in 0..80 {
            for p in &mut peak {
                *p = (*p).max(out.next().unwrap().abs());
            }
        }
        peak
    };
    let [l, r] = measure(&mut stereo);
    assert!(l.abs() < 1e-6 && (r - 0.125).abs() < 1e-4);
    apply(&mut engine, vec![listener(0.0, 1.0), start("vent", 5.0)]);
    assert!(
        rx.try_recv().is_err(),
        "replaying a channel must not restart its decoder"
    );
    let [l, r] = measure(&mut stereo);
    assert!(r.abs() < 1e-5 && (l - 0.125).abs() < 1e-4);
    apply(
        &mut engine,
        vec![AudioCommand::SetLoop3D {
            channel: "vent".into(),
            pos: [5.0, 0.0, 0.0],
            volume: 1.0,
            occlusion: 1.0,
        }],
    );
    let [l, r] = measure(&mut stereo);
    assert!(
        r.abs() < 1e-5 && l > 0.0 && l < 0.125 * 0.2,
        "high frequencies should be muffled as well as attenuated"
    );
    apply(&mut engine, vec![AudioCommand::StopLoop3D("vent".into())]);
    let tail = stereo.take(3000).count();
    assert!(
        tail > 0 && tail < 3000,
        "finite release, got {tail} samples"
    );
}
