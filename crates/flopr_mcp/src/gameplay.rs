use crate::json_to_script_value;
use flopr_core::{
    DialogueChoice, DialogueNode, EntityData, NarrativeCondition, NarrativeEffect, QuestDef,
    QuestStatus, QuestStep, TopDownFacingMode,
};
use serde_json::{Value, json};

fn parse_condition(val: &Value) -> Result<NarrativeCondition, String> {
    if let Ok(parsed) = serde_json::from_value::<NarrativeCondition>(val.clone()) {
        return Ok(parsed);
    }
    let kind = val
        .get("type")
        .or_else(|| val.get("kind"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| String::from("Dialogue condition missing 'type'"))?;
    match kind.trim().to_ascii_lowercase().as_str() {
        "global_equals" => Ok(NarrativeCondition::GlobalEquals {
            key: val
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("global_equals missing 'key'"))?
                .to_string(),
            value: json_to_script_value(val.get("value").unwrap_or(&Value::Null)),
        }),
        "global_at_least" => Ok(NarrativeCondition::GlobalAtLeast {
            key: val
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("global_at_least missing 'key'"))?
                .to_string(),
            value: val
                .get("value")
                .and_then(|v| v.as_f64())
                .ok_or_else(|| String::from("global_at_least missing numeric 'value'"))?,
        }),
        "global_flag" => Ok(NarrativeCondition::GlobalFlag {
            key: val
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("global_flag missing 'key'"))?
                .to_string(),
            expected: val
                .get("expected")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
        }),
        "quest_status" => {
            let status_str = val
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("active");
            let status = QuestStatus::from_str_loose(status_str)
                .ok_or_else(|| format!("Unknown quest status '{status_str}'"))?;
            Ok(NarrativeCondition::QuestStatus {
                quest_id: val
                    .get("quest_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| String::from("quest_status missing 'quest_id'"))?
                    .to_string(),
                status,
            })
        }
        "quest_step_completed" => Ok(NarrativeCondition::QuestStepCompleted {
            quest_id: val
                .get("quest_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("quest_step_completed missing 'quest_id'"))?
                .to_string(),
            step_id: val
                .get("step_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("quest_step_completed missing 'step_id'"))?
                .to_string(),
        }),
        other => Err(format!("Unknown dialogue condition type '{other}'")),
    }
}

fn parse_effect(val: &Value) -> Result<NarrativeEffect, String> {
    if let Ok(parsed) = serde_json::from_value::<NarrativeEffect>(val.clone()) {
        return Ok(parsed);
    }
    let kind = val
        .get("type")
        .or_else(|| val.get("kind"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| String::from("Dialogue effect missing 'type'"))?;
    match kind.trim().to_ascii_lowercase().as_str() {
        "set_global" => Ok(NarrativeEffect::SetGlobal {
            key: val
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("set_global missing 'key'"))?
                .to_string(),
            value: json_to_script_value(val.get("value").unwrap_or(&Value::Null)),
        }),
        "add_global" => Ok(NarrativeEffect::AddGlobal {
            key: val
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("add_global missing 'key'"))?
                .to_string(),
            delta: val.get("delta").and_then(|v| v.as_f64()).unwrap_or(1.0),
        }),
        "start_quest" => Ok(NarrativeEffect::StartQuest {
            quest_id: val
                .get("quest_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("start_quest missing 'quest_id'"))?
                .to_string(),
        }),
        "advance_quest" => Ok(NarrativeEffect::AdvanceQuest {
            quest_id: val
                .get("quest_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("advance_quest missing 'quest_id'"))?
                .to_string(),
            step_id: val
                .get("step_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("advance_quest missing 'step_id'"))?
                .to_string(),
            amount: val.get("amount").and_then(|v| v.as_i64()).unwrap_or(1),
        }),
        "complete_quest" => Ok(NarrativeEffect::CompleteQuest {
            quest_id: val
                .get("quest_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("complete_quest missing 'quest_id'"))?
                .to_string(),
        }),
        "fail_quest" => Ok(NarrativeEffect::FailQuest {
            quest_id: val
                .get("quest_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("fail_quest missing 'quest_id'"))?
                .to_string(),
        }),
        "emit_event" => Ok(NarrativeEffect::EmitEvent {
            name: val
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("emit_event missing 'name'"))?
                .to_string(),
            data: val
                .get("data")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        }),
        other => Err(format!("Unknown dialogue effect type '{other}'")),
    }
}

fn parse_dialogue_node(val: &Value) -> Result<DialogueNode, String> {
    let id = val
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| String::from("Dialogue node missing 'id'"))?
        .to_string();
    let speaker = val
        .get("speaker")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let text = val
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let portrait = val
        .get("portrait")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string);
    let next = val
        .get("next")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string);
    let mut conditions = Vec::new();
    if let Some(arr) = val.get("conditions").and_then(|v| v.as_array()) {
        for c in arr {
            conditions.push(parse_condition(c)?);
        }
    }
    let mut effects = Vec::new();
    if let Some(arr) = val.get("effects").and_then(|v| v.as_array()) {
        for e in arr {
            effects.push(parse_effect(e)?);
        }
    }
    let mut choices = Vec::new();
    if let Some(arr) = val.get("choices").and_then(|v| v.as_array()) {
        for ch in arr {
            let ctext = ch
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let cnext = ch
                .get("next")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(ToString::to_string);
            let mut cconds = Vec::new();
            if let Some(carr) = ch.get("conditions").and_then(|v| v.as_array()) {
                for c in carr {
                    cconds.push(parse_condition(c)?);
                }
            }
            let mut ceffs = Vec::new();
            if let Some(earr) = ch.get("effects").and_then(|v| v.as_array()) {
                for e in earr {
                    ceffs.push(parse_effect(e)?);
                }
            }
            choices.push(DialogueChoice {
                text: ctext,
                next: cnext,
                conditions: cconds,
                effects: ceffs,
            });
        }
    }
    Ok(DialogueNode {
        id,
        speaker,
        text,
        portrait,
        next,
        choices,
        conditions,
        effects,
    })
}

fn parse_quest_def(val: &Value) -> Result<QuestDef, String> {
    let id = val
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| String::from("Quest missing 'id'"))?
        .to_string();
    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let description = val
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let status = val
        .get("status")
        .and_then(|v| v.as_str())
        .and_then(QuestStatus::from_str_loose)
        .unwrap_or(QuestStatus::Inactive);
    let auto_complete = val
        .get("auto_complete")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let mut steps = Vec::new();
    if let Some(arr) = val.get("steps").and_then(|v| v.as_array()) {
        for sv in arr {
            let sid = sv
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| String::from("Quest step missing 'id'"))?
                .to_string();
            let sdesc = sv
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let target = sv.get("target").and_then(|v| v.as_i64()).unwrap_or(1).max(1);
            let current = sv
                .get("current")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                .clamp(0, target);
            let optional = sv.get("optional").and_then(|v| v.as_bool()).unwrap_or(false);
            let completed = sv
                .get("completed")
                .and_then(|v| v.as_bool())
                .unwrap_or(current >= target);
            steps.push(QuestStep {
                id: sid,
                description: sdesc,
                target,
                current,
                optional,
                completed,
            });
        }
    }
    Ok(QuestDef {
        id,
        title,
        description,
        status,
        steps,
        auto_complete,
    })
}

pub(crate) fn apply_entity_patch_gameplay(
    data: &mut EntityData,
    args: &Value,
) -> Result<(), String> {
    if let Some(pv) = args.get("platformer2d") {
        if pv.is_null() {
            data.platformer2d = None;
        } else {
            let mut c = data.platformer2d.clone().unwrap_or_default();
            if let Some(v) = pv.get("enabled").and_then(|v| v.as_bool()) {
                c.enabled = v;
            }
            if let Some(v) = pv.get("move_speed").and_then(|v| v.as_f64()) {
                c.move_speed = (v as f32).max(0.0);
            }
            if let Some(v) = pv.get("ground_accel").and_then(|v| v.as_f64()) {
                c.ground_accel = (v as f32).max(0.0);
            }
            if let Some(v) = pv.get("ground_decel").and_then(|v| v.as_f64()) {
                c.ground_decel = (v as f32).max(0.0);
            }
            if let Some(v) = pv.get("air_accel").and_then(|v| v.as_f64()) {
                c.air_accel = (v as f32).max(0.0);
            }
            if let Some(v) = pv.get("air_decel").and_then(|v| v.as_f64()) {
                c.air_decel = (v as f32).max(0.0);
            }
            if let Some(v) = pv.get("jump_velocity").and_then(|v| v.as_f64()) {
                c.jump_velocity = (v as f32).max(0.0);
            }
            if let Some(v) = pv.get("jump_cut_multiplier").and_then(|v| v.as_f64()) {
                c.jump_cut_multiplier = (v as f32).clamp(0.0, 1.0);
            }
            if let Some(v) = pv.get("coyote_time").and_then(|v| v.as_f64()) {
                c.coyote_time = (v as f32).max(0.0);
            }
            if let Some(v) = pv.get("jump_buffer_time").and_then(|v| v.as_f64()) {
                c.jump_buffer_time = (v as f32).max(0.0);
            }
            if let Some(v) = pv.get("max_fall_speed").and_then(|v| v.as_f64()) {
                c.max_fall_speed = (v as f32).max(0.0);
            }
            if let Some(v) = pv.get("max_air_jumps").and_then(|v| v.as_u64()) {
                c.max_air_jumps = v.min(10) as u8;
            }
            if let Some(v) = pv.get("allow_drop_through").and_then(|v| v.as_bool()) {
                c.allow_drop_through = v;
            }
            if let Some(v) = pv.get("auto_flip_x").and_then(|v| v.as_bool()) {
                c.auto_flip_x = v;
            }
            if let Some(v) = pv.get("facing_right").and_then(|v| v.as_bool()) {
                c.facing_right = v;
            }
            if let Some(v) = pv.get("pause_during_dialogue").and_then(|v| v.as_bool()) {
                c.pause_during_dialogue = v;
            }
            if let Some(v) = pv.get("left_action").and_then(|v| v.as_str()) {
                c.left_action = v.to_string();
            }
            if let Some(v) = pv.get("right_action").and_then(|v| v.as_str()) {
                c.right_action = v.to_string();
            }
            if let Some(v) = pv.get("down_action").and_then(|v| v.as_str()) {
                c.down_action = v.to_string();
            }
            if let Some(v) = pv.get("jump_action").and_then(|v| v.as_str()) {
                c.jump_action = v.to_string();
            }
            if let Some(v) = pv.get("idle_clip").and_then(|v| v.as_str()) {
                c.idle_clip = v.to_string();
            }
            if let Some(v) = pv.get("run_clip").and_then(|v| v.as_str()) {
                c.run_clip = v.to_string();
            }
            if let Some(v) = pv.get("jump_clip").and_then(|v| v.as_str()) {
                c.jump_clip = v.to_string();
            }
            if let Some(v) = pv.get("fall_clip").and_then(|v| v.as_str()) {
                c.fall_clip = v.to_string();
            }
            data.platformer2d = Some(c);
        }
    }

    if let Some(tv) = args.get("topdown2d") {
        if tv.is_null() {
            data.topdown2d = None;
        } else {
            let mut c = data.topdown2d.clone().unwrap_or_default();
            if let Some(v) = tv.get("enabled").and_then(|v| v.as_bool()) {
                c.enabled = v;
            }
            if let Some(v) = tv.get("move_speed").and_then(|v| v.as_f64()) {
                c.move_speed = (v as f32).max(0.0);
            }
            if let Some(v) = tv.get("acceleration").and_then(|v| v.as_f64()) {
                c.acceleration = (v as f32).max(0.0);
            }
            if let Some(v) = tv.get("friction").and_then(|v| v.as_f64()) {
                c.friction = (v as f32).max(0.0);
            }
            if let Some(v) = tv.get("dash_enabled").and_then(|v| v.as_bool()) {
                c.dash_enabled = v;
            }
            if let Some(v) = tv.get("dash_speed").and_then(|v| v.as_f64()) {
                c.dash_speed = (v as f32).max(0.0);
            }
            if let Some(v) = tv.get("dash_duration").and_then(|v| v.as_f64()) {
                c.dash_duration = (v as f32).max(0.01);
            }
            if let Some(v) = tv.get("dash_cooldown").and_then(|v| v.as_f64()) {
                c.dash_cooldown = (v as f32).max(0.0);
            }
            if let Some(v) = tv.get("dash_action").and_then(|v| v.as_str()) {
                c.dash_action = v.to_string();
            }
            if let Some(fm) = tv.get("facing_mode").and_then(|v| v.as_str())
                && let Some(parsed) = TopDownFacingMode::from_str_loose(fm)
            {
                c.facing_mode = parsed;
            }
            if let Some(v) = tv.get("rotation_offset_deg").and_then(|v| v.as_f64()) {
                c.rotation_offset_deg = v as f32;
            }
            if let Some(v) = tv.get("turn_speed_deg").and_then(|v| v.as_f64()) {
                c.turn_speed_deg = (v as f32).max(1.0);
            }
            if let Some(v) = tv.get("pause_during_dialogue").and_then(|v| v.as_bool()) {
                c.pause_during_dialogue = v;
            }
            if let Some(v) = tv.get("left_action").and_then(|v| v.as_str()) {
                c.left_action = v.to_string();
            }
            if let Some(v) = tv.get("right_action").and_then(|v| v.as_str()) {
                c.right_action = v.to_string();
            }
            if let Some(v) = tv.get("up_action").and_then(|v| v.as_str()) {
                c.up_action = v.to_string();
            }
            if let Some(v) = tv.get("down_action").and_then(|v| v.as_str()) {
                c.down_action = v.to_string();
            }
            if let Some(v) = tv.get("idle_clip").and_then(|v| v.as_str()) {
                c.idle_clip = v.to_string();
            }
            if let Some(v) = tv.get("move_clip").and_then(|v| v.as_str()) {
                c.move_clip = v.to_string();
            }
            if let Some(v) = tv.get("dash_clip").and_then(|v| v.as_str()) {
                c.dash_clip = v.to_string();
            }
            data.topdown2d = Some(c);
        }
    }

    if let Some(tpv) = args.get("third_person3d") {
        if tpv.is_null() {
            data.third_person3d = None;
        } else {
            let mut c = data.third_person3d.clone().unwrap_or_default();
            if let Some(v) = tpv.get("enabled").and_then(|v| v.as_bool()) {
                c.enabled = v;
            }
            if let Some(v) = tpv.get("move_speed").and_then(|v| v.as_f64()) {
                c.move_speed = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("sprint_speed").and_then(|v| v.as_f64()) {
                c.sprint_speed = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("acceleration").and_then(|v| v.as_f64()) {
                c.acceleration = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("deceleration").and_then(|v| v.as_f64()) {
                c.deceleration = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("air_control").and_then(|v| v.as_f64()) {
                c.air_control = (v as f32).clamp(0.0, 1.0);
            }
            if let Some(v) = tpv.get("jump_velocity").and_then(|v| v.as_f64()) {
                c.jump_velocity = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("gravity_scale").and_then(|v| v.as_f64()) {
                c.gravity_scale = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("coyote_time").and_then(|v| v.as_f64()) {
                c.coyote_time = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("jump_buffer_time").and_then(|v| v.as_f64()) {
                c.jump_buffer_time = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("turn_speed_deg").and_then(|v| v.as_f64()) {
                c.turn_speed_deg = (v as f32).max(1.0);
            }
            if let Some(v) = tpv.get("model_yaw_offset_deg").and_then(|v| v.as_f64()) {
                c.model_yaw_offset_deg = v as f32;
            }
            if let Some(v) = tpv.get("camera_follow").and_then(|v| v.as_bool()) {
                c.camera_follow = v;
            }
            if let Some(v) = tpv.get("camera_distance").and_then(|v| v.as_f64()) {
                c.camera_distance = (v as f32).max(0.5);
            }
            if let Some(v) = tpv.get("camera_height").and_then(|v| v.as_f64()) {
                c.camera_height = v as f32;
            }
            if let Some(v) = tpv.get("camera_look_height").and_then(|v| v.as_f64()) {
                c.camera_look_height = v as f32;
            }
            if let Some(v) = tpv.get("camera_smooth").and_then(|v| v.as_f64()) {
                c.camera_smooth = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("camera_orbit_speed_deg").and_then(|v| v.as_f64()) {
                c.camera_orbit_speed_deg = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("camera_yaw_deg").and_then(|v| v.as_f64()) {
                c.camera_yaw_deg = v as f32;
            }
            if let Some(v) = tpv.get("mouse_look").and_then(|v| v.as_bool()) {
                c.mouse_look = v;
            }
            if let Some(v) = tpv.get("mouse_sensitivity").and_then(|v| v.as_f64()) {
                c.mouse_sensitivity = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("camera_pitch_deg").and_then(|v| v.as_f64()) {
                c.camera_pitch_deg = v as f32;
            }
            if let Some(v) = tpv.get("camera_pitch_min_deg").and_then(|v| v.as_f64()) {
                c.camera_pitch_min_deg = v as f32;
            }
            if let Some(v) = tpv.get("camera_pitch_max_deg").and_then(|v| v.as_f64()) {
                c.camera_pitch_max_deg = v as f32;
            }
            if let Some(v) = tpv.get("camera_collision").and_then(|v| v.as_bool()) {
                c.camera_collision = v;
            }
            if let Some(v) = tpv.get("first_person_toggle_action").and_then(|v| v.as_str()) {
                c.first_person_toggle_action = v.to_string();
            }
            if let Some(v) = tpv.get("first_person_eye_height").and_then(|v| v.as_f64()) {
                c.first_person_eye_height = v as f32;
            }
            if let Some(v) = tpv.get("orbit_left_key").and_then(|v| v.as_str()) {
                c.orbit_left_key = v.to_string();
            }
            if let Some(v) = tpv.get("orbit_right_key").and_then(|v| v.as_str()) {
                c.orbit_right_key = v.to_string();
            }
            if let Some(v) = tpv.get("sprint_action").and_then(|v| v.as_str()) {
                c.sprint_action = v.to_string();
            }
            if let Some(v) = tpv.get("left_action").and_then(|v| v.as_str()) {
                c.left_action = v.to_string();
            }
            if let Some(v) = tpv.get("right_action").and_then(|v| v.as_str()) {
                c.right_action = v.to_string();
            }
            if let Some(v) = tpv.get("forward_action").and_then(|v| v.as_str()) {
                c.forward_action = v.to_string();
            }
            if let Some(v) = tpv.get("backward_action").and_then(|v| v.as_str()) {
                c.backward_action = v.to_string();
            }
            if let Some(v) = tpv.get("jump_action").and_then(|v| v.as_str()) {
                c.jump_action = v.to_string();
            }
            if let Some(v) = tpv.get("auto_animate").and_then(|v| v.as_bool()) {
                c.auto_animate = v;
            }
            if let Some(v) = tpv.get("anim_crossfade").and_then(|v| v.as_f64()) {
                c.anim_crossfade = (v as f32).max(0.0);
            }
            if let Some(v) = tpv.get("idle_clip").and_then(|v| v.as_str()) {
                c.idle_clip = v.to_string();
            }
            if let Some(v) = tpv.get("walk_clip").and_then(|v| v.as_str()) {
                c.walk_clip = v.to_string();
            }
            if let Some(v) = tpv.get("run_clip").and_then(|v| v.as_str()) {
                c.run_clip = v.to_string();
            }
            if let Some(v) = tpv.get("jump_clip").and_then(|v| v.as_str()) {
                c.jump_clip = v.to_string();
            }
            if let Some(v) = tpv.get("pause_during_dialogue").and_then(|v| v.as_bool()) {
                c.pause_during_dialogue = v;
            }
            data.third_person3d = Some(c);
        }
    }

    if let Some(iv) = args.get("interactable") {
        if iv.is_null() {
            data.interactable = None;
        } else {
            let mut inter = data.interactable.clone().unwrap_or_default();
            if let Some(v) = iv.get("enabled").and_then(|v| v.as_bool()) {
                inter.enabled = v;
            }
            if let Some(v) = iv.get("radius").and_then(|v| v.as_f64()) {
                inter.radius = (v as f32).max(0.0);
            }
            if let Some(v) = iv.get("prompt").and_then(|v| v.as_str()) {
                inter.prompt = v.to_string();
            }
            if let Some(v) = iv.get("action").and_then(|v| v.as_str()) {
                inter.action = v.to_string();
            }
            if let Some(v) = iv.get("actor_tag").and_then(|v| v.as_str()) {
                inter.actor_tag = v.to_string();
            }
            if let Some(v) = iv.get("one_shot").and_then(|v| v.as_bool()) {
                inter.one_shot = v;
            }
            if let Some(v) = iv.get("cooldown").and_then(|v| v.as_f64()) {
                inter.cooldown = (v as f32).max(0.0);
            }
            if let Some(v) = iv.get("event").and_then(|v| v.as_str()) {
                inter.event = v.to_string();
            }
            if let Some(v) = iv.get("event_data").and_then(|v| v.as_str()) {
                inter.event_data = v.to_string();
            }
            if let Some(v) = iv.get("auto_start_dialogue").and_then(|v| v.as_bool()) {
                inter.auto_start_dialogue = v;
            }
            data.interactable = Some(inter);
        }
    }

    if let Some(dv) = args.get("dialogue") {
        if dv.is_null() {
            data.dialogue = None;
        } else {
            let mut dlg = data.dialogue.clone().unwrap_or_default();
            if let Some(v) = dv.get("start_node").and_then(|v| v.as_str()) {
                dlg.start_node = v.to_string();
            }
            if let Some(v) = dv.get("auto_advance_input").and_then(|v| v.as_bool()) {
                dlg.auto_advance_input = v;
            }
            if let Some(arr) = dv.get("nodes").and_then(|v| v.as_array()) {
                let mut nodes = Vec::with_capacity(arr.len());
                for nv in arr {
                    nodes.push(parse_dialogue_node(nv)?);
                }
                dlg.nodes = nodes;
            }
            data.dialogue = Some(dlg);
        }
    }

    if let Some(qv) = args.get("quest_tracker") {
        if qv.is_null() {
            data.quest_tracker = None;
        } else {
            let mut qt = data.quest_tracker.clone().unwrap_or_default();
            if let Some(arr) = qv.get("quests").and_then(|v| v.as_array()) {
                let mut quests = Vec::with_capacity(arr.len());
                for item in arr {
                    quests.push(parse_quest_def(item)?);
                }
                qt.quests = quests;
            }
            data.quest_tracker = Some(qt);
        }
    }

    Ok(())
}

pub(crate) fn engine_api_gameplay_section() -> Value {
    let third_person3d = json!({
        "enabled": "bool", "move_speed": "f32", "sprint_speed": "f32", "acceleration": "f32",
        "deceleration": "f32", "air_control": "f32", "jump_velocity": "f32", "gravity_scale": "f32",
        "coyote_time": "f32", "jump_buffer_time": "f32", "turn_speed_deg": "f32",
        "model_yaw_offset_deg": "f32", "camera_follow": "bool", "camera_distance": "f32",
        "camera_height": "f32", "camera_look_height": "f32", "camera_smooth": "f32",
        "camera_orbit_speed_deg": "f32", "camera_yaw_deg": "f32", "mouse_look": "bool",
        "mouse_sensitivity": "f32", "camera_pitch_deg": "f32", "camera_pitch_min_deg": "f32",
        "camera_pitch_max_deg": "f32", "camera_collision": "bool",
        "first_person_toggle_action": "string", "first_person_eye_height": "f32",
        "orbit_left_key": "string", "orbit_right_key": "string", "sprint_action": "string",
        "jump_action": "string (default 'space')", "auto_animate": "bool",
        "anim_crossfade": "f32", "idle_clip": "string", "walk_clip": "string",
        "run_clip": "string", "jump_clip": "string", "pause_during_dialogue": "bool"
    });
    json!({
        "spawn_entity_gameplay_fields": {
            "platformer2d": { "enabled": "bool", "move_speed": "f32", "ground_accel": "f32", "ground_decel": "f32", "air_accel": "f32", "air_decel": "f32", "jump_velocity": "f32", "jump_cut_multiplier": "f32", "coyote_time": "f32", "jump_buffer_time": "f32", "max_fall_speed": "f32", "max_air_jumps": "u8", "allow_drop_through": "bool", "auto_flip_x": "bool", "pause_during_dialogue": "bool", "idle_clip": "string", "run_clip": "string", "jump_clip": "string", "fall_clip": "string" },
            "topdown2d": { "enabled": "bool", "move_speed": "f32", "acceleration": "f32", "friction": "f32", "dash_enabled": "bool", "dash_speed": "f32", "dash_duration": "f32", "dash_cooldown": "f32", "dash_action": "string", "facing_mode": "none|flip_x|rotate_to_move", "rotation_offset_deg": "f32", "turn_speed_deg": "f32", "pause_during_dialogue": "bool", "idle_clip": "string", "move_clip": "string", "dash_clip": "string" },
            "third_person3d": third_person3d,
            "interactable": { "enabled": "bool", "radius": "f32 (0=auto: 64 in 2D, 2.8 in 3D)", "prompt": "string", "action": "string (default 'action')", "actor_tag": "string (default 'player')", "one_shot": "bool", "cooldown": "f32", "event": "string", "event_data": "string", "auto_start_dialogue": "bool" },
            "dialogue": { "start_node": "string", "auto_advance_input": "bool", "nodes": "[{ id, speaker, text, portrait?, next?, conditions?: [{ type: 'global_equals|global_at_least|global_flag|quest_status|quest_step_completed', ... }], effects?: [{ type: 'set_global|add_global|start_quest|advance_quest|complete_quest|fail_quest|emit_event', ... }], choices?: [{ text, next?, conditions?, effects? }] }]" },
            "quest_tracker": { "quests": "[{ id, title, description?, status?: 'inactive|active|completed|failed', auto_complete?: bool, steps: [{ id, description, target, current?, optional?, completed? }] }]" }
        },
        "gameplay_systems": {
            "controllers": "Attach platformer2d, topdown2d, or third_person3d directly to player entities to get coyote time, jump buffering, one-way drop-through, dash, camera-relative 3D motion, follow camera, and automatic clip switching without Rhai movement boilerplate.",
            "narrative": "Attach interactable + dialogue + quest_tracker to NPCs/objects/managers; EngineWorld automatically resolves nearest interactable, pauses movement during dialogue, evaluates conditions/effects, emits events (interact, dialogue_started, dialogue_node, dialogue_choice, dialogue_ended, quest_started, quest_progress, quest_step_completed, quest_completed, quest_failed), and syncs bound UI."
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use serde_json::json;

    #[test]
    fn mcp_spawns_and_simulates_builtin_controllers_and_narrative() {
        let mut rt = EngineRuntime::new_headless();
        let api_res = rt.execute_tool("get_engine_api", &json!({ "section": "all" }), None);
        assert!(api_res.ok);
        assert!(api_res.result.get("spawn_entity_gameplay_fields").is_some());

        let floor = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Ground",
                "position": [0.0, -32.0, 0.0],
                "collider2d": { "half_extents": [300.0, 16.0], "is_static": true }
            }),
            None,
        );
        assert!(floor.ok);

        let hero = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Hero",
                "tag": "player",
                "position": [0.0, 0.0, 0.0],
                "collider2d": { "half_extents": [12.0, 16.0] },
                "platformer2d": { "move_speed": 220.0 }
            }),
            None,
        );
        assert!(hero.ok);

        let npc = rt.execute_tool(
            "spawn_entity",
            &json!({
                "name": "Elder",
                "position": [24.0, 0.0, 0.0],
                "interactable": { "radius": 64.0, "prompt": "[E] Talk" },
                "dialogue": {
                    "start_node": "s0",
                    "nodes": [
                        {
                            "id": "s0",
                            "speaker": "Elder",
                            "text": "Bring me 2 apples.",
                            "choices": [
                                {
                                    "text": "Sure!",
                                    "effects": [
                                        { "type": "start_quest", "quest_id": "apples" },
                                        { "type": "advance_quest", "quest_id": "apples", "step_id": "pick", "amount": 2 }
                                    ]
                                }
                            ]
                        }
                    ]
                },
                "quest_tracker": {
                    "quests": [
                        {
                            "id": "apples",
                            "title": "Apple Pie",
                            "steps": [{ "id": "pick", "description": "Pick apples", "target": 2 }]
                        }
                    ]
                }
            }),
            None,
        );
        assert!(npc.ok);

        let summary = rt.execute_tool("query_entities", &json!({ "summary": true }), None);
        assert!(summary.ok);
        let summary_text = serde_json::to_string(&summary.result).unwrap();
        assert!(summary_text.contains("platformer2d"));
        assert!(summary_text.contains("interactable"));
        assert!(summary_text.contains("dialogue"));
        assert!(summary_text.contains("quest_tracker"));

        rt.start_play();
        rt.execute_tool("step_simulation", &json!({ "frames": 8 }), None);
        rt.execute_tool("simulate_input", &json!({ "key": "d", "down": true }), None);
        rt.execute_tool("step_simulation", &json!({ "frames": 10 }), None);
        rt.execute_tool("simulate_input", &json!({ "key": "d", "down": false }), None);
        let hero_x = rt.world.get_entity_data(2).unwrap().transform.position[0];
        assert!(hero_x > 10.0);

        rt.execute_tool("simulate_input", &json!({ "key": "e", "down": true }), None);
        rt.execute_tool("step_simulation", &json!({ "frames": 1 }), None);
        rt.execute_tool("simulate_input", &json!({ "key": "e", "down": false }), None);
        rt.execute_tool("step_simulation", &json!({ "frames": 1 }), None);
        assert!(rt.world.dialogue.active);

        rt.execute_tool("simulate_input", &json!({ "key": "e", "down": true }), None);
        rt.execute_tool("step_simulation", &json!({ "frames": 1 }), None);
        rt.execute_tool("simulate_input", &json!({ "key": "e", "down": false }), None);
        assert!(!rt.world.dialogue.active);
        assert_eq!(
            rt.world.quests.status("apples"),
            Some(flopr_core::QuestStatus::Completed)
        );
        rt.stop_play();
        assert_eq!(
            rt.world.quests.status("apples"),
            Some(flopr_core::QuestStatus::Inactive)
        );
    }
}
