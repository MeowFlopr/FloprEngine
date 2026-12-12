use crate::curve::{
    AudioBand, Interpolation, Keyframe, TrackModifier, TrackValue,
};
use crate::tracks::{
    AudioClipSpan, CameraCutClip, EntityProperty, PropertyTarget, SceneProperty, SkeletalClipSpan,
    Track, TrackKind,
};
use crate::{Sequence, TimelineError, TimelineMarker};
use rhai::{Dynamic, Engine, Map};
use std::sync::{Arc, Mutex};

fn to_f32(v: Dynamic) -> Result<f32, Box<rhai::EvalAltResult>> {
    if let Ok(f) = v.as_float() {
        Ok(f as f32)
    } else if let Ok(i) = v.as_int() {
        Ok(i as f32)
    } else {
        Err(format!("expected number, got {}", v.type_name()).into())
    }
}

fn parse_interp(v: Option<Dynamic>) -> Result<Interpolation, Box<rhai::EvalAltResult>> {
    let Some(val) = v else {
        return Ok(Interpolation::Linear);
    };
    if let Ok(s) = val.clone().into_string() {
        return Interpolation::from_name(&s)
            .ok_or_else(|| format!("unknown interpolation '{s}'").into());
    }
    if let Ok(arr) = val.into_array() {
        if arr.len() == 4 {
            let x1 = to_f32(arr[0].clone())?;
            let y1 = to_f32(arr[1].clone())?;
            let x2 = to_f32(arr[2].clone())?;
            let y2 = to_f32(arr[3].clone())?;
            return Ok(Interpolation::CubicBezier {
                out_tangent: [x1, y1],
                in_tangent: [x2, y2],
            });
        }
    }
    Err("expected interpolation string or [x1, y1, x2, y2]".into())
}

fn dynamic_to_track_value(v: Dynamic) -> Result<TrackValue, Box<rhai::EvalAltResult>> {
    if let Ok(b) = v.as_bool() {
        return Ok(TrackValue::Bool(b));
    }
    if let Ok(s) = v.clone().into_string() {
        return Ok(TrackValue::String(s));
    }
    if let Ok(arr) = v.clone().into_array() {
        let mut nums = Vec::with_capacity(arr.len());
        for item in arr {
            nums.push(to_f32(item)?);
        }
        return match nums.len() {
            2 => Ok(TrackValue::Vec2([nums[0], nums[1]])),
            3 => Ok(TrackValue::Vec3([nums[0], nums[1], nums[2]])),
            4 => Ok(TrackValue::Color([nums[0], nums[1], nums[2], nums[3]])),
            n => Err(format!("expected array of 2..=4 numbers, got {n}").into()),
        };
    }
    Ok(TrackValue::Scalar(to_f32(v)?))
}

fn parse_keyframes(arr: rhai::Array) -> Result<Vec<Keyframe<TrackValue>>, Box<rhai::EvalAltResult>> {
    let mut keys = Vec::with_capacity(arr.len());
    for entry in arr {
        let item = entry
            .into_array()
            .map_err(|_| "keyframe must be [time, value] or [time, value, interp]")?;
        if item.len() < 2 {
            return Err("keyframe requires [time, value]".into());
        }
        let time = to_f32(item[0].clone())?;
        let value = dynamic_to_track_value(item[1].clone())?;
        let interp = parse_interp(item.get(2).cloned())?;
        keys.push(Keyframe {
            time,
            value,
            interp,
        });
    }
    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok(keys)
}

fn parse_vec3_keyframes(
    arr: rhai::Array,
) -> Result<Vec<Keyframe<[f32; 3]>>, Box<rhai::EvalAltResult>> {
    let mut keys = Vec::with_capacity(arr.len());
    for entry in arr {
        let item = entry
            .into_array()
            .map_err(|_| "vec3 keyframe must be [time, [x, y, z]]")?;
        if item.len() < 2 {
            return Err("vec3 keyframe requires [time, [x, y, z]]".into());
        }
        let time = to_f32(item[0].clone())?;
        let vec = item[1]
            .clone()
            .into_array()
            .map_err(|_| "expected [x, y, z] array")?;
        if vec.len() != 3 {
            return Err("expected 3 numbers for vec3 keyframe".into());
        }
        let value = [
            to_f32(vec[0].clone())?,
            to_f32(vec[1].clone())?,
            to_f32(vec[2].clone())?,
        ];
        let interp = if let Some(raw_i) = item.get(2).cloned() {
            parse_interp(Some(raw_i))?
        } else {
            Interpolation::CatmullRom
        };
        keys.push(Keyframe {
            time,
            value,
            interp,
        });
    }
    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok(keys)
}

fn parse_scalar_keyframes(arr: rhai::Array) -> Result<Vec<Keyframe<f32>>, Box<rhai::EvalAltResult>> {
    let mut keys = Vec::with_capacity(arr.len());
    for entry in arr {
        let item = entry
            .into_array()
            .map_err(|_| "scalar keyframe must be [time, value]")?;
        if item.len() < 2 {
            return Err("scalar keyframe requires [time, value]".into());
        }
        let time = to_f32(item[0].clone())?;
        let value = to_f32(item[1].clone())?;
        let interp = parse_interp(item.get(2).cloned())?;
        keys.push(Keyframe {
            time,
            value,
            interp,
        });
    }
    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok(keys)
}

fn push_modifier(seq: &Arc<Mutex<Sequence>>, track_name: &str, modifier: TrackModifier) {
    let mut guard = seq.lock().expect("sequence mutex");
    if let Some(track) = guard.tracks.iter_mut().rev().find(|t| t.name == track_name)
        && let TrackKind::Property { modifiers, .. } = &mut track.kind
    {
        modifiers.push(modifier);
    }
}

pub fn compile_rhai_sequence(script: &str) -> Result<Sequence, TimelineError> {
    let seq = Arc::new(Mutex::new(Sequence::default()));
    let mut engine = Engine::new();
    engine.set_max_operations(500_000);

    {
        let s = Arc::clone(&seq);
        engine.register_fn("sequence", move |name: &str, fps: Dynamic, duration: Dynamic| -> Result<(), Box<rhai::EvalAltResult>> {
            let mut g = s.lock().expect("sequence mutex");
            g.name = name.to_string();
            g.fps = to_f32(fps)?;
            g.duration = to_f32(duration)?;
            Ok(())
        });
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn("resolution", move |width: rhai::INT, height: rhai::INT| {
            let mut g = s.lock().expect("sequence mutex");
            g.width = width.max(2) as u32;
            g.height = height.max(2) as u32;
        });
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn("looping", move |flag: bool| {
            s.lock().expect("sequence mutex").looping = flag;
        });
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn("marker", move |time: Dynamic, label: &str| -> Result<(), Box<rhai::EvalAltResult>> {
            let mut g = s.lock().expect("sequence mutex");
            g.markers.push(TimelineMarker {
                time: to_f32(time)?,
                label: label.to_string(),
                color: [1.0, 0.78, 0.25, 1.0],
            });
            Ok(())
        });
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "track_prop",
            move |entity: &str, prop_name: &str, keys: rhai::Array| -> Result<String, Box<rhai::EvalAltResult>> {
                let property = EntityProperty::from_name(prop_name)
                    .ok_or_else(|| format!("unknown entity property '{prop_name}'"))?;
                let keyframes = parse_keyframes(keys)?;
                let track_name = format!("{entity}.{prop_name}");
                s.lock().expect("sequence mutex").tracks.push(Track {
                    name: track_name.clone(),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::Property {
                        target: PropertyTarget::Entity {
                            entity: entity.to_string(),
                            property,
                        },
                        keyframes,
                        modifiers: Vec::new(),
                    },
                });
                Ok(track_name)
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "track_pos",
            move |entity: &str, keys: rhai::Array| -> Result<String, Box<rhai::EvalAltResult>> {
                let keyframes = parse_keyframes(keys)?;
                let track_name = format!("{entity}.position");
                s.lock().expect("sequence mutex").tracks.push(Track {
                    name: track_name.clone(),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::Property {
                        target: PropertyTarget::Entity {
                            entity: entity.to_string(),
                            property: EntityProperty::Position,
                        },
                        keyframes,
                        modifiers: Vec::new(),
                    },
                });
                Ok(track_name)
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "track_rot",
            move |entity: &str, keys: rhai::Array| -> Result<String, Box<rhai::EvalAltResult>> {
                let keyframes = parse_keyframes(keys)?;
                let track_name = format!("{entity}.rotation_deg");
                s.lock().expect("sequence mutex").tracks.push(Track {
                    name: track_name.clone(),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::Property {
                        target: PropertyTarget::Entity {
                            entity: entity.to_string(),
                            property: EntityProperty::RotationDeg,
                        },
                        keyframes,
                        modifiers: Vec::new(),
                    },
                });
                Ok(track_name)
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "track_scale",
            move |entity: &str, keys: rhai::Array| -> Result<String, Box<rhai::EvalAltResult>> {
                let keyframes = parse_keyframes(keys)?;
                let track_name = format!("{entity}.scale");
                s.lock().expect("sequence mutex").tracks.push(Track {
                    name: track_name.clone(),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::Property {
                        target: PropertyTarget::Entity {
                            entity: entity.to_string(),
                            property: EntityProperty::Scale,
                        },
                        keyframes,
                        modifiers: Vec::new(),
                    },
                });
                Ok(track_name)
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "env_track",
            move |prop_name: &str, keys: rhai::Array| -> Result<String, Box<rhai::EvalAltResult>> {
                let property = SceneProperty::from_name(prop_name)
                    .ok_or_else(|| format!("unknown scene/env property '{prop_name}'"))?;
                let keyframes = parse_keyframes(keys)?;
                let track_name = format!("scene.{prop_name}");
                s.lock().expect("sequence mutex").tracks.push(Track {
                    name: track_name.clone(),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::Property {
                        target: PropertyTarget::Scene { property },
                        keyframes,
                        modifiers: Vec::new(),
                    },
                });
                Ok(track_name)
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "add_wiggle",
            move |track_name: &str, freq: Dynamic, amp: Dynamic, seed: rhai::INT| -> Result<(), Box<rhai::EvalAltResult>> {
                push_modifier(
                    &s,
                    track_name,
                    TrackModifier::Wiggle {
                        frequency: to_f32(freq)?,
                        amplitude: to_f32(amp)?,
                        seed: seed as u64,
                    },
                );
                Ok(())
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "add_oscillate",
            move |track_name: &str, freq: Dynamic, amp: Dynamic, phase: Dynamic| -> Result<(), Box<rhai::EvalAltResult>> {
                push_modifier(
                    &s,
                    track_name,
                    TrackModifier::Oscillate {
                        frequency: to_f32(freq)?,
                        amplitude: to_f32(amp)?,
                        phase: to_f32(phase)?,
                    },
                );
                Ok(())
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "add_audio_reactive",
            move |track_name: &str, clip_index: rhai::INT, band: &str, gain: Dynamic, bias: Dynamic| -> Result<(), Box<rhai::EvalAltResult>> {
                push_modifier(
                    &s,
                    track_name,
                    TrackModifier::AudioReactive {
                        clip_index: clip_index.max(0) as usize,
                        band: AudioBand::from_name(band),
                        gain: to_f32(gain)?,
                        bias: to_f32(bias)?,
                    },
                );
                Ok(())
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "camera_cut",
            move |camera: &str, start: Dynamic, end: Dynamic| -> Result<(), Box<rhai::EvalAltResult>> {
                let clip = CameraCutClip {
                    camera: camera.to_string(),
                    start: to_f32(start)?,
                    end: to_f32(end)?,
                };
                let mut g = s.lock().expect("sequence mutex");
                if let Some(clips) = g
                    .tracks
                    .iter_mut()
                    .find_map(|t| match &mut t.kind {
                        TrackKind::CameraCut { clips } => Some(clips),
                        _ => None,
                    })
                {
                    clips.push(clip);
                } else {
                    g.tracks.push(Track {
                        name: String::from("CameraCuts"),
                        enabled: true,
                        muted: false,
                        kind: TrackKind::CameraCut { clips: vec![clip] },
                    });
                }
                Ok(())
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "spline_camera",
            move |camera: &str, pos_keys: rhai::Array, target_keys: rhai::Array| -> Result<(), Box<rhai::EvalAltResult>> {
                let p = parse_vec3_keyframes(pos_keys)?;
                let tgt = parse_vec3_keyframes(target_keys)?;
                s.lock().expect("sequence mutex").tracks.push(Track {
                    name: format!("{camera}.spline"),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::SplineCamera {
                        camera: camera.to_string(),
                        pos_keys: p,
                        target_keys: tgt,
                        fov_keys: Vec::new(),
                        roll_keys: Vec::new(),
                    },
                });
                Ok(())
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "spline_camera",
            move |camera: &str, pos_keys: rhai::Array, target_keys: rhai::Array, fov_keys: rhai::Array| -> Result<(), Box<rhai::EvalAltResult>> {
                let p = parse_vec3_keyframes(pos_keys)?;
                let tgt = parse_vec3_keyframes(target_keys)?;
                let f = parse_scalar_keyframes(fov_keys)?;
                s.lock().expect("sequence mutex").tracks.push(Track {
                    name: format!("{camera}.spline"),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::SplineCamera {
                        camera: camera.to_string(),
                        pos_keys: p,
                        target_keys: tgt,
                        fov_keys: f,
                        roll_keys: Vec::new(),
                    },
                });
                Ok(())
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "skeletal_clip",
            move |entity: &str, clip_name: &str, start: Dynamic, end: Dynamic, speed: Dynamic| -> Result<(), Box<rhai::EvalAltResult>> {
                let span = SkeletalClipSpan {
                    clip_name: clip_name.to_string(),
                    start: to_f32(start)?,
                    end: to_f32(end)?,
                    speed: to_f32(speed)?,
                    looping: true,
                };
                let mut g = s.lock().expect("sequence mutex");
                if let Some(clips) = g
                    .tracks
                    .iter_mut()
                    .find_map(|t| match &mut t.kind {
                        TrackKind::SkeletalClip { entity: e, clips } if e == entity => Some(clips),
                        _ => None,
                    })
                {
                    clips.push(span);
                } else {
                    g.tracks.push(Track {
                        name: format!("{entity}.skeletal"),
                        enabled: true,
                        muted: false,
                        kind: TrackKind::SkeletalClip {
                            entity: entity.to_string(),
                            clips: vec![span],
                        },
                    });
                }
                Ok(())
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "audio_clip",
            move |path: &str, start: Dynamic, volume: Dynamic| -> Result<(), Box<rhai::EvalAltResult>> {
                let clip = AudioClipSpan {
                    path: path.to_string(),
                    start: to_f32(start)?,
                    duration: None,
                    trim_start: 0.0,
                    volume: to_f32(volume)?,
                    fade_in: 0.0,
                    fade_out: 0.0,
                    looping: false,
                };
                s.lock().expect("sequence mutex").tracks.push(Track {
                    name: format!("audio:{path}"),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::Audio { clips: vec![clip] },
                });
                Ok(())
            },
        );
    }
    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "audio_clip_opts",
            move |path: &str, opts: Map| -> Result<(), Box<rhai::EvalAltResult>> {
                let start = opts.get("start").cloned().map(to_f32).transpose()?.unwrap_or(0.0);
                let duration = opts.get("duration").cloned().map(to_f32).transpose()?;
                let trim_start = opts
                    .get("trim_start")
                    .cloned()
                    .map(to_f32)
                    .transpose()?
                    .unwrap_or(0.0);
                let volume = opts
                    .get("volume")
                    .cloned()
                    .map(to_f32)
                    .transpose()?
                    .unwrap_or(1.0);
                let fade_in = opts
                    .get("fade_in")
                    .cloned()
                    .map(to_f32)
                    .transpose()?
                    .unwrap_or(0.0);
                let fade_out = opts
                    .get("fade_out")
                    .cloned()
                    .map(to_f32)
                    .transpose()?
                    .unwrap_or(0.0);
                let looping = opts
                    .get("looping")
                    .and_then(|v| v.as_bool().ok())
                    .unwrap_or(false);
                s.lock().expect("sequence mutex").tracks.push(Track {
                    name: format!("audio:{path}"),
                    enabled: true,
                    muted: false,
                    kind: TrackKind::Audio {
                        clips: vec![AudioClipSpan {
                            path: path.to_string(),
                            start,
                            duration,
                            trim_start,
                            volume,
                            fade_in,
                            fade_out,
                            looping,
                        }],
                    },
                });
                Ok(())
            },
        );
    }

    {
        let s = Arc::clone(&seq);
        engine.register_fn(
            "text_stagger",
            move |entities: rhai::Array, start: Dynamic, step: Dynamic, duration: Dynamic, y_slide: Dynamic| -> Result<(), Box<rhai::EvalAltResult>> {
                let start_s = to_f32(start)?;
                let step_s = to_f32(step)?;
                let dur_s = to_f32(duration)?.max(0.02);
                let slide_y = to_f32(y_slide)?;
                let mut g = s.lock().expect("sequence mutex");
                for (i, item) in entities.into_iter().enumerate() {
                    let name = item
                        .into_string()
                        .map_err(|_| "text_stagger entities must be strings")?;
                    let t0 = start_s + (i as f32) * step_s;
                    let t1 = t0 + dur_s;
                    g.tracks.push(Track {
                        name: format!("{name}.stagger_alpha"),
                        enabled: true,
                        muted: false,
                        kind: TrackKind::Property {
                            target: PropertyTarget::Entity {
                                entity: name.clone(),
                                property: EntityProperty::UiAlpha,
                            },
                            keyframes: vec![
                                Keyframe { time: 0.0, value: TrackValue::Scalar(0.0), interp: Interpolation::Step },
                                Keyframe { time: t0, value: TrackValue::Scalar(0.0), interp: Interpolation::ease_out() },
                                Keyframe { time: t1, value: TrackValue::Scalar(1.0), interp: Interpolation::Linear },
                            ],
                            modifiers: Vec::new(),
                        },
                    });
                    g.tracks.push(Track {
                        name: format!("{name}.stagger_scale"),
                        enabled: true,
                        muted: false,
                        kind: TrackKind::Property {
                            target: PropertyTarget::Entity {
                                entity: name.clone(),
                                property: EntityProperty::UiScale,
                            },
                            keyframes: vec![
                                Keyframe { time: 0.0, value: TrackValue::Scalar(0.8), interp: Interpolation::Step },
                                Keyframe { time: t0, value: TrackValue::Scalar(0.8), interp: Interpolation::Spring { stiffness: 160.0, damping: 14.0 } },
                                Keyframe { time: t1, value: TrackValue::Scalar(1.0), interp: Interpolation::Linear },
                            ],
                            modifiers: Vec::new(),
                        },
                    });
                    if slide_y.abs() > 1e-4 {
                        g.tracks.push(Track {
                            name: format!("{name}.stagger_offset"),
                            enabled: true,
                            muted: false,
                            kind: TrackKind::Property {
                                target: PropertyTarget::Entity {
                                    entity: name,
                                    property: EntityProperty::UiOffset,
                                },
                                keyframes: vec![
                                    Keyframe { time: 0.0, value: TrackValue::Vec2([0.0, slide_y]), interp: Interpolation::Step },
                                    Keyframe { time: t0, value: TrackValue::Vec2([0.0, slide_y]), interp: Interpolation::ease_out() },
                                    Keyframe { time: t1, value: TrackValue::Vec2([0.0, 0.0]), interp: Interpolation::Linear },
                                ],
                                modifiers: Vec::new(),
                            },
                        });
                    }
                }
                Ok(())
            },
        );
    }

    engine
        .run(script)
        .map_err(|e| TimelineError::Rhai(e.to_string()))?;

    let built = seq.lock().expect("sequence mutex").clone();
    built.validate()?;
    Ok(built)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rhai_dsl_builds_valid_multi_track_sequence() {
        let script = r#"
            sequence("TrailerClip", 60, 6.0);
            resolution(1920, 1080);
            marker(0.0, "Intro");
            let t = track_pos("Hero", [
                [0.0, [0.0, 0.0, 0.0], "ease_out"],
                [3.0, [5.0, 1.5, 0.0], [0.34, 1.56, 0.64, 1.0]]
            ]);
            add_wiggle(t, 2.0, 0.1, 42);
            env_track("exposure", [[0.0, 0.8], [3.0, 1.25]]);
            camera_cut("CamMain", 0.0, 3.0);
            camera_cut("CamClose", 3.0, 6.0);
            spline_camera("CamSpline", [[0.0, [0, 2, 10]], [3.0, [4, 3, 6]]], [[0.0, [0, 0, 0]], [3.0, [1, 1, 0]]]);
            audio_clip("audio/theme.music.ron", 0.0, 0.85);
        "#;
        let seq = compile_rhai_sequence(script).unwrap();
        assert_eq!(seq.name, "TrailerClip");
        assert_eq!(seq.width, 1920);
        assert_eq!(seq.height, 1080);
        assert_eq!(seq.tracks.len(), 5);
        assert_eq!(seq.markers.len(), 1);
    }

    #[test]
    fn shape2d_trim_paths_and_text_stagger_evaluate_cleanly() {
        use crate::{EvalContext, SceneBaseSnapshot, evaluate_sequence};
        use flopr_core::{EntityData, Shape2D, UiAnchor, UiElement, UiKind, ViewMode, EngineWorld};

        let mut world = EngineWorld::new();
        world.view_mode = ViewMode::Mode2D;

        let mut shape_ent = EntityData::new_empty(0, "Ring");
        shape_ent.shape2d = Some(Shape2D::default());
        let ring_id = world.spawn_from_data(shape_ent);

        let mut w1 = EntityData::new_empty(0, "Word1");
        w1.ui = Some(UiElement {
            anchor: UiAnchor::Center,
            kind: UiKind::Label {
                text: "HELLO".into(),
                font_size: 32.0,
                color: [1.0, 1.0, 1.0, 1.0],
                font: None,
                align: flopr_core::UiTextAlign::Center,
                wrap: false,
                visible_chars: Some(5),
                shadow_color: None,
                shadow_offset: [0.0, 0.0],
                outline_color: None,
                outline_width: 0.0,
            },
            ..Default::default()
        });
        let w1_id = world.spawn_from_data(w1);

        let mut w2 = EntityData::new_empty(0, "Word2");
        w2.ui = Some(UiElement::default());
        world.spawn_from_data(w2);

        let script = r#"
            sequence("Motion2D", 60, 2.0);
            track_prop("Ring", "trim_end", [[0.0, 0.0, "ease_out"], [1.0, 1.0]]);
            track_prop("Word1", "visible_chars", [[0.0, 0], [1.0, 5]]);
            text_stagger(["Word1", "Word2"], 0.2, 0.25, 0.5, 0.0);
        "#;
        let seq = compile_rhai_sequence(script).unwrap();
        let base = SceneBaseSnapshot::capture(&world);
        let ctx = EvalContext::default();

        evaluate_sequence(&mut world, &base, &seq, 1.0, &ctx).unwrap();
        let ring = world.ecs.get::<&Shape2D>(world.id_to_entity[&ring_id]).unwrap();
        assert!((ring.trim_end - 1.0).abs() < 1e-4);

        let ui1 = world.ecs.get::<&UiElement>(world.id_to_entity[&w1_id]).unwrap();
        assert!(ui1.alpha() > 0.99);
        assert!(matches!(ui1.kind, UiKind::Label { visible_chars: Some(5), .. }));
    }
}
