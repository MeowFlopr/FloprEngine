# Spatial audio in Flopr 3D

Use **one listener** and a distinct **named channel per looping emitter**. These sources go to the SFX bus, unlike non-directional `play_ambient` and music. No external DSP or scene component is required.

## Minimal Rhai example

Supply a seamless mono or stereo file at `assets/audio/hum.wav`. This stationary listener faces down -Z; the source starts to its right. Set the global `door_open` to a boolean from a door controller.

```rhai
fn on_start() {
    set_listener_3d(0.0, 1.6, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 0.0);
    play_loop_3d("vent_A", "assets/audio/hum.wav", 0.45, 2.0, 2.6, -3.0, 12.0);
}

fn on_update(dt) {
    let blocked = if get_global_or("door_open", false) { 0.0 } else { 0.85 };
    set_loop_3d("vent_A", 2.0, 2.6, -3.0, 0.45, blocked);
}

fn on_destroy() {
    stop_loop_3d("vent_A");
}
```

For a moving observer, update `set_listener_3d(px, py, pz, fx, fy, fz, ux, uy, uz)` after computing the camera's world position, forward direction (not a target position), and up direction. Do this before triggering one-shots. The engine does not assume which camera or character represents the listener. For individual sounds use `play_sfx_spatial_3d(path, volume, pitch, x, y, z, max_dist)`.

## Semantics

- `play_loop_3d(channel, path, volume, x, y, z, max_dist)`: up to 32 simultaneous named loops. Replaying the same channel and file updates position, volume and range without restarting the decoder or clearing occlusion. Changing the file replaces that loop. Use non-empty, scene-unique channel names.
- `set_loop_3d(channel, x, y, z, volume, occlusion)`: update without loading a file. Occlusion 0.0 = open, 1.0 = quarter gain and an 850 Hz one-pole low-pass. Use a door's state or a collision-masked raycast between the listener and source. No automatic geometry tracing, room reverb or HRTF is implied.
- `stop_loop_3d(channel)`: release the channel. Updates/stops for absent channels are harmless. Scripted scene replacement resets 3D playback and listener state. Additive scenes do not reset other emitters: explicitly stop owned loops before unloading them. Persistent controllers must re-establish their loops after a replacement.
- Attenuation is `(1 - distance / max(max_dist, 0.5))^2` within range, zero outside. Loops keep running silently beyond range to preserve phase; stop inactive loops to reclaim CPU. One-shots below the initial audibility threshold are skipped. Current one-shots and loops follow listener position, orientation and SFX/master volume changes.
- Native playback averages the clip's channels to a point source before equal-power stereo panning. A soft center within 0.1 world units avoids a left/right snap. Gain and occlusion changes are smoothed over milliseconds. Silent/headless mode validates files and commands without opening an output device.

## Verification

```
cargo test --release --locked --offline -p flopr_audio spatial::tests
cargo test --release --locked --offline -p flopr_script rhai_3d_transform_physics_material_and_audio_work
cargo test --release --locked --offline -p flopr_mcp --lib audio_assets
```

The audio tests run a real looped WAV decoder into the stereo adapter offline, verify level and left/right reversal across multiple wraps, filter response and finite release. MCP project validation checks literal asset paths, not channel names or computed strings.
