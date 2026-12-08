model_name("ScoutBot");
model_character(true);
model_anchor_to_ground(true);
model_ao_mode("Fast");
model_target_triangles(11000);

mat("jacket", #{ color: "#2d5c88", roughness: 0.68, metallic: 0.05, sheen: 0.35, diffuse_wrap: 0.45, shadow_color: "#1b3652", pattern: "Fabric", pattern_scale: 8.0, pattern_amount: 0.14 });
mat("hood", #{ color: "#e89b3c", roughness: 0.62, metallic: 0.0, sheen: 0.25, diffuse_wrap: 0.50, shadow_color: "#a86420" });
mat("skin", #{ color: "#f2d3b8", roughness: 0.58, subsurface: 0.22, subsurface_color: "#e69c7a", diffuse_wrap: 0.55, shadow_color: "#c79a82" });
mat("visor", #{ color: "#1c2633", roughness: 0.24, metallic: 0.35, clearcoat: 0.75, clearcoat_roughness: 0.12 });
mat("eye_glow", #{ color: "#3ba8b8", emissive: "#3ba8b8", emissive_strength: 1.8, roughness: 0.20, unlit: true });
mat("boots", #{ color: "#3b322c", roughness: 0.82, metallic: 0.05, pattern: "Leather", pattern_scale: 6.0, pattern_amount: 0.16 });
mat("metal", #{ color: "#a8b4c2", roughness: 0.28, metallic: 0.86, edge_wear: 0.25, cavity_strength: 0.3 });
mat("brass", #{ color: "#d9983e", roughness: 0.26, metallic: 0.85, edge_wear: 0.25 });
mat("solar", #{ color: "#1e3a5f", roughness: 0.24, metallic: 0.50, pattern: "PanelLines", pattern_scale: 5.0, pattern_amount: 0.25 });

let y_hips = 0.46;
let y_chest = 0.76;
let y_neck = 0.84;
let y_head = 1.00;

let head = subdiv_cube(4).deform(|p| {
    v3(p.x * 0.16, p.y * 0.15 + y_head, p.z * 0.145 + 0.025)
});

let hood_shell = subdiv_cube(4).deform(|p| {
    let front_push = smoothstep(0.05, 0.55, p.z);
    let z = p.z * 0.185 - 0.025 - front_push * 0.055;
    v3(p.x * 0.195, p.y * 0.185 + y_head + 0.015, z)
});

let visor = project_poly(head, superellipse(0.0, y_head - 0.01, 0.115, 0.052, 2.8, 24, 0.0), v3(0, 0, -1), 0.006, 5);
let eye_l = project_poly(head, superellipse(0.046, y_head - 0.005, 0.024, 0.028, 2.2, 16, 0.0), v3(0, 0, -1), 0.011, 4);
let eyes = eye_l.join(eye_l.mirror_x());

let body = branch_loft([
    #{ name: "hips", pos: [0.0, y_hips, 0.0], rx: 0.145, rz: 0.115 },
    #{ name: "waist", parent: "hips", pos: [0.0, 0.60, 0.0], rx: 0.140, rz: 0.110 },
    #{ name: "chest", parent: "waist", pos: [0.0, y_chest, 0.0], rx: 0.148, rz: 0.112 },
    #{ name: "neck", parent: "chest", pos: [0.0, y_neck, 0.0], radius: 0.068 },
    #{ name: "arm_l", parent: "chest", pos: [0.175, 0.72, 0.0], radius: 0.054 },
    #{ name: "elbow_l", parent: "arm_l", pos: [0.225, 0.57, 0.01], radius: 0.046 },
    #{ name: "wrist_l", parent: "elbow_l", pos: [0.245, 0.43, 0.02], radius: 0.038, flat_cap: true },
    #{ name: "arm_r", parent: "chest", pos: [-0.175, 0.72, 0.0], radius: 0.054 },
    #{ name: "elbow_r", parent: "arm_r", pos: [-0.225, 0.57, 0.01], radius: 0.046 },
    #{ name: "wrist_r", parent: "elbow_r", pos: [-0.245, 0.43, 0.02], radius: 0.038, flat_cap: true },
    #{ name: "hip_l", parent: "hips", pos: [0.082, 0.41, 0.0], radius: 0.062 },
    #{ name: "knee_l", parent: "hip_l", pos: [0.085, 0.25, 0.0], radius: 0.052 },
    #{ name: "ankle_l", parent: "knee_l", pos: [0.085, 0.11, 0.0], radius: 0.042, flat_cap: true },
    #{ name: "hip_r", parent: "hips", pos: [-0.082, 0.41, 0.0], radius: 0.062 },
    #{ name: "knee_r", parent: "hip_r", pos: [-0.085, 0.25, 0.0], radius: 0.052 },
    #{ name: "ankle_r", parent: "knee_r", pos: [-0.085, 0.11, 0.0], radius: 0.042, flat_cap: true }
], 4, 2);

let scarf = loft([
    [v3(0.145, 0.79, 0.0), v3(0.0, 0.79, 0.13), v3(-0.145, 0.79, 0.0), v3(0.0, 0.79, -0.13)],
    [v3(0.165, 0.84, 0.0), v3(0.0, 0.84, 0.145), v3(-0.165, 0.84, 0.0), v3(0.0, 0.84, -0.145)],
    [v3(0.135, 0.88, 0.0), v3(0.0, 0.88, 0.12), v3(-0.135, 0.88, 0.0), v3(0.0, 0.88, -0.12)]
], true, true).subdivide(1, 180.0);

let belt = loft([
    [v3(0.158, 0.47, 0.0), v3(0.0, 0.47, 0.13), v3(-0.158, 0.47, 0.0), v3(0.0, 0.47, -0.13)],
    [v3(0.155, 0.52, 0.0), v3(0.0, 0.52, 0.126), v3(-0.155, 0.52, 0.0), v3(0.0, 0.52, -0.126)]
], true, true).subdivide(1, 180.0);

let buckle = bevel_box(v3(0.075, 0.058, 0.03), 0.008, 2).translate(0.0, 0.495, 0.132);

let hand_l = subdiv_cube(3).deform(|p| v3(p.x * 0.044 + 0.245, p.y * 0.044 + 0.40, p.z * 0.044 + 0.02));
let boot_l = bevel_box(v3(0.11, 0.115, 0.18), 0.024, 2).translate(0.085, 0.058, 0.032);

let pack_body = bevel_box(v3(0.22, 0.26, 0.11), 0.022, 2).translate(0.0, 0.64, -0.145);
let pack_solar = bevel_box(v3(0.17, 0.18, 0.025), 0.008, 1).translate(0.0, 0.66, -0.20);
let pack_cell = bevel_box(v3(0.09, 0.035, 0.025), 0.006, 1).translate(0.0, 0.535, -0.20);

add_part("head", head, "skin");
add_part("hood", hood_shell, "hood");
add_part("visor", visor, "visor");
add_part("eyes", eyes, "eye_glow");
add_part("body", body, "jacket");
add_part("scarf", scarf, "hood");
add_part("belt", belt, "boots");
add_part("buckle", buckle, "brass");
add_part("hand_l", hand_l, "skin");
add_part("hand_r", hand_l.mirror_x(), "skin");
add_part("boot_l", boot_l, "boots");
add_part("boot_r", boot_l.mirror_x(), "boots");
add_part("pack_body", pack_body, "metal");
add_part("pack_solar", pack_solar, "solar");
add_part("pack_cell", pack_cell, "eye_glow");

add_bone("Root", "", v3(0.0, 0.0, 0.0), v3(0.0, y_hips, 0.0), 0.12);
add_bone("Spine", "Root", v3(0.0, y_hips, 0.0), v3(0.0, y_neck, 0.0), 0.14);
add_bone("Head", "Spine", v3(0.0, y_neck, 0.0), v3(0.0, 1.18, 0.0), 0.16);
add_bone("Arm.L", "Spine", v3(0.16, 0.72, 0.0), v3(0.245, 0.40, 0.02), 0.08);
add_bone("Arm.R", "Spine", v3(-0.16, 0.72, 0.0), v3(-0.245, 0.40, 0.02), 0.08);
add_bone("Leg.L", "Root", v3(0.085, 0.44, 0.0), v3(0.085, 0.25, 0.0), 0.09);
add_bone("Knee.L", "Leg.L", v3(0.085, 0.25, 0.0), v3(0.085, 0.11, 0.0), 0.08);
add_bone("Foot.L", "Knee.L", v3(0.085, 0.11, 0.0), v3(0.085, 0.0, 0.08), 0.09);
add_bone("Leg.R", "Root", v3(-0.085, 0.44, 0.0), v3(-0.085, 0.25, 0.0), 0.09);
add_bone("Knee.R", "Leg.R", v3(-0.085, 0.25, 0.0), v3(-0.085, 0.11, 0.0), 0.08);
add_bone("Foot.R", "Knee.R", v3(-0.085, 0.11, 0.0), v3(-0.085, 0.0, 0.08), 0.09);

bind_rigid("head", "Head");
bind_rigid("hood", "Head");
bind_rigid("visor", "Head");
bind_rigid("eyes", "Head");
bind_rigid("scarf", "Spine");
bind_rigid("belt", "Root");
bind_rigid("buckle", "Root");
bind_rigid("pack_body", "Spine");
bind_rigid("pack_solar", "Spine");
bind_rigid("pack_cell", "Spine");
bind_rigid("hand_l", "Arm.L");
bind_rigid("hand_r", "Arm.R");
bind_rigid("boot_l", "Foot.L");
bind_rigid("boot_r", "Foot.R");

bind_weights("body", |p| {
    if p.x > 0.145 && p.y > 0.40 {
        let w = smoothstep(0.145, 0.195, p.x);
        #{ Spine: 1.0 - w, "Arm.L": w }
    } else if p.x < -0.145 && p.y > 0.40 {
        let w = smoothstep(-0.145, -0.195, p.x);
        #{ Spine: 1.0 - w, "Arm.R": w }
    } else if p.y < 0.25 {
        let k = smoothstep(0.20, 0.29, p.y);
        if p.x >= 0.0 {
            #{ "Knee.L": 1.0 - k, "Leg.L": k }
        } else {
            #{ "Knee.R": 1.0 - k, "Leg.R": k }
        }
    } else if p.y < 0.45 {
        let up = smoothstep(0.36, 0.46, p.y);
        if p.x >= 0.0 {
            #{ "Leg.L": 1.0 - up, Root: up }
        } else {
            #{ "Leg.R": 1.0 - up, Root: up }
        }
    } else {
        let w_sp = smoothstep(0.45, 0.56, p.y);
        let w_hd = smoothstep(0.79, 0.85, p.y);
        #{ Root: 1.0 - w_sp, Spine: w_sp * (1.0 - w_hd), Head: w_hd }
    }
});

add_anim("idle", 1.6, true);
set_anim_interp("idle", "cubic_spline");
key_pos("idle", "Root", 0.0, v3(0.0, 0.0, 0.0));
key_pos("idle", "Root", 0.8, v3(0.0, 0.015, 0.0));
key_pos("idle", "Root", 1.6, v3(0.0, 0.0, 0.0));
key_rot("idle", "Head", 0.0, v3(0.0, 0.0, 0.0));
key_rot("idle", "Head", 0.8, v3(3.0, 4.0, 0.0));
key_rot("idle", "Head", 1.6, v3(0.0, 0.0, 0.0));
key_rot("idle", "Arm.L", 0.0, v3(0.0, 0.0, -4.0));
key_rot("idle", "Arm.L", 0.8, v3(4.0, 0.0, -7.0));
key_rot("idle", "Arm.L", 1.6, v3(0.0, 0.0, -4.0));
key_rot("idle", "Arm.R", 0.0, v3(0.0, 0.0, 4.0));
key_rot("idle", "Arm.R", 0.8, v3(-4.0, 0.0, 7.0));
key_rot("idle", "Arm.R", 1.6, v3(0.0, 0.0, 4.0));

add_anim("walk", 0.72, true);
set_anim_interp("walk", "cubic_spline");
key_pos("walk", "Root", 0.0, v3(0.0, 0.0, 0.0));
key_pos("walk", "Root", 0.18, v3(0.0, 0.032, 0.0));
key_pos("walk", "Root", 0.36, v3(0.0, 0.0, 0.0));
key_pos("walk", "Root", 0.54, v3(0.0, 0.032, 0.0));
key_pos("walk", "Root", 0.72, v3(0.0, 0.0, 0.0));
key_rot("walk", "Spine", 0.0, v3(4.0, -4.0, 0.0));
key_rot("walk", "Spine", 0.36, v3(4.0, 4.0, 0.0));
key_rot("walk", "Spine", 0.72, v3(4.0, -4.0, 0.0));
key_rot("walk", "Leg.L", 0.0, v3(-32.0, 0.0, 0.0));
key_rot("walk", "Leg.L", 0.18, v3(0.0, 0.0, 0.0));
key_rot("walk", "Leg.L", 0.36, v3(30.0, 0.0, 0.0));
key_rot("walk", "Leg.L", 0.54, v3(-8.0, 0.0, 0.0));
key_rot("walk", "Leg.L", 0.72, v3(-32.0, 0.0, 0.0));
key_rot("walk", "Knee.L", 0.0, v3(8.0, 0.0, 0.0));
key_rot("walk", "Knee.L", 0.18, v3(4.0, 0.0, 0.0));
key_rot("walk", "Knee.L", 0.36, v3(12.0, 0.0, 0.0));
key_rot("walk", "Knee.L", 0.54, v3(34.0, 0.0, 0.0));
key_rot("walk", "Knee.L", 0.72, v3(8.0, 0.0, 0.0));
key_rot("walk", "Foot.L", 0.0, v3(12.0, 0.0, 0.0));
key_rot("walk", "Foot.L", 0.36, v3(-10.0, 0.0, 0.0));
key_rot("walk", "Foot.L", 0.54, v3(10.0, 0.0, 0.0));
key_rot("walk", "Foot.L", 0.72, v3(12.0, 0.0, 0.0));
key_rot("walk", "Leg.R", 0.0, v3(30.0, 0.0, 0.0));
key_rot("walk", "Leg.R", 0.18, v3(-8.0, 0.0, 0.0));
key_rot("walk", "Leg.R", 0.36, v3(-32.0, 0.0, 0.0));
key_rot("walk", "Leg.R", 0.54, v3(0.0, 0.0, 0.0));
key_rot("walk", "Leg.R", 0.72, v3(30.0, 0.0, 0.0));
key_rot("walk", "Knee.R", 0.0, v3(12.0, 0.0, 0.0));
key_rot("walk", "Knee.R", 0.18, v3(34.0, 0.0, 0.0));
key_rot("walk", "Knee.R", 0.36, v3(8.0, 0.0, 0.0));
key_rot("walk", "Knee.R", 0.54, v3(4.0, 0.0, 0.0));
key_rot("walk", "Knee.R", 0.72, v3(12.0, 0.0, 0.0));
key_rot("walk", "Foot.R", 0.0, v3(-10.0, 0.0, 0.0));
key_rot("walk", "Foot.R", 0.18, v3(10.0, 0.0, 0.0));
key_rot("walk", "Foot.R", 0.36, v3(12.0, 0.0, 0.0));
key_rot("walk", "Foot.R", 0.72, v3(-10.0, 0.0, 0.0));
key_rot("walk", "Arm.L", 0.0, v3(28.0, 0.0, -5.0));
key_rot("walk", "Arm.L", 0.36, v3(-26.0, 0.0, -5.0));
key_rot("walk", "Arm.L", 0.72, v3(28.0, 0.0, -5.0));
key_rot("walk", "Arm.R", 0.0, v3(-26.0, 0.0, 5.0));
key_rot("walk", "Arm.R", 0.36, v3(28.0, 0.0, 5.0));
key_rot("walk", "Arm.R", 0.72, v3(-26.0, 0.0, 5.0));

add_anim("jump", 0.5, false);
set_anim_interp("jump", "cubic_spline");
key_pos("jump", "Root", 0.0, v3(0.0, 0.0, 0.0));
key_pos("jump", "Root", 0.25, v3(0.0, 0.06, 0.0));
key_pos("jump", "Root", 0.5, v3(0.0, 0.04, 0.0));
key_rot("jump", "Arm.L", 0.0, v3(0.0, 0.0, -10.0));
key_rot("jump", "Arm.L", 0.25, v3(-24.0, 0.0, -35.0));
key_rot("jump", "Arm.L", 0.5, v3(-18.0, 0.0, -28.0));
key_rot("jump", "Arm.R", 0.0, v3(0.0, 0.0, 10.0));
key_rot("jump", "Arm.R", 0.25, v3(-24.0, 0.0, 35.0));
key_rot("jump", "Arm.R", 0.5, v3(-18.0, 0.0, 28.0));
key_rot("jump", "Leg.L", 0.0, v3(0.0, 0.0, 0.0));
key_rot("jump", "Leg.L", 0.25, v3(-28.0, 0.0, 0.0));
key_rot("jump", "Leg.L", 0.5, v3(-20.0, 0.0, 0.0));
key_rot("jump", "Knee.L", 0.0, v3(0.0, 0.0, 0.0));
key_rot("jump", "Knee.L", 0.25, v3(38.0, 0.0, 0.0));
key_rot("jump", "Knee.L", 0.5, v3(28.0, 0.0, 0.0));
key_rot("jump", "Leg.R", 0.0, v3(0.0, 0.0, 0.0));
key_rot("jump", "Leg.R", 0.25, v3(14.0, 0.0, 0.0));
key_rot("jump", "Leg.R", 0.5, v3(10.0, 0.0, 0.0));
key_rot("jump", "Knee.R", 0.0, v3(0.0, 0.0, 0.0));
key_rot("jump", "Knee.R", 0.25, v3(18.0, 0.0, 0.0));
key_rot("jump", "Knee.R", 0.5, v3(12.0, 0.0, 0.0));
