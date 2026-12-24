//! Top-down 3D architectural floorplan schema, shared-wall solver, prop placement, and NavGrid3D baker.

use crate::scene3d::navgrid::NavGrid3D;
use serde::{Deserialize, Serialize};

fn default_plan_name() -> String {
    String::from("Floorplan")
}

fn default_cell_size() -> f32 {
    0.35
}

fn default_capsule_radius() -> f32 {
    0.35
}

fn default_true() -> bool {
    true
}

fn default_room_height() -> f32 {
    3.2
}

fn default_wall_thickness() -> f32 {
    0.24
}

fn default_door_width() -> f32 {
    1.1
}

fn default_door_height() -> f32 {
    2.2
}

fn default_prop_size() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_prop_clearance() -> f32 {
    0.15
}

/// Cardinal wall direction in right-handed Y-up XZ space (`North` = `-Z`, `South` = `+Z`, `East` = `+X`, `West` = `-X`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CardinalWall {
    #[default]
    North,
    South,
    East,
    West,
}

impl CardinalWall {
    /// True for walls running along X (`North`/`South`); false for walls running along Z (`East`/`West`).
    pub fn is_horizontal(self) -> bool {
        matches!(self, Self::North | Self::South)
    }

    /// Outward-facing unit XZ normal of this wall relative to its room.
    pub fn outward_normal_xz(self) -> [f32; 2] {
        match self {
            Self::North => [0.0, -1.0],
            Self::South => [0.0, 1.0],
            Self::East => [1.0, 0.0],
            Self::West => [-1.0, 0.0],
        }
    }

    /// Inward-facing unit XZ normal pointing from the wall into its room.
    pub fn inward_normal_xz(self) -> [f32; 2] {
        let [nx, nz] = self.outward_normal_xz();
        [-nx, -nz]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Floorplan3D {
    #[serde(default = "default_plan_name")]
    pub name: String,
    #[serde(default = "default_cell_size")]
    pub cell_size_m: f32,
    #[serde(default = "default_capsule_radius")]
    pub capsule_radius_m: f32,
    #[serde(default = "default_true")]
    pub auto_resolve: bool,
    #[serde(default)]
    pub rooms: Vec<RoomSpec>,
    #[serde(default)]
    pub doors: Vec<DoorOpening>,
    #[serde(default)]
    pub props: Vec<PropSlot>,
    #[serde(default)]
    pub anchors: Vec<FloorplanAnchor>,
}

impl Default for Floorplan3D {
    fn default() -> Self {
        Self {
            name: default_plan_name(),
            cell_size_m: default_cell_size(),
            capsule_radius_m: default_capsule_radius(),
            auto_resolve: true,
            rooms: Vec::new(),
            doors: Vec::new(),
            props: Vec::new(),
            anchors: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoomSpec {
    pub id: String,
    /// Room rectangle `[x0, z0, x1, z1]` in meters (centerline of surrounding walls).
    pub rect: [f32; 4],
    #[serde(default)]
    pub floor_y: f32,
    #[serde(default = "default_room_height")]
    pub height: f32,
    #[serde(default = "default_wall_thickness")]
    pub wall_thickness: f32,
    #[serde(default)]
    pub floor_material: Option<String>,
    #[serde(default)]
    pub wall_material: Option<String>,
    #[serde(default)]
    pub ceiling_material: Option<String>,
    #[serde(default)]
    pub open_ceiling: bool,
    #[serde(default)]
    pub label: Option<String>,
}

impl RoomSpec {
    pub fn normalized_rect(&self) -> [f32; 4] {
        [
            self.rect[0].min(self.rect[2]),
            self.rect[1].min(self.rect[3]),
            self.rect[0].max(self.rect[2]),
            self.rect[1].max(self.rect[3]),
        ]
    }

    pub fn center_xz(&self) -> [f32; 2] {
        let [x0, z0, x1, z1] = self.normalized_rect();
        [(x0 + x1) * 0.5, (z0 + z1) * 0.5]
    }

    pub fn display_label(&self) -> &str {
        self.label
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DoorOpening {
    pub id: String,
    pub room_a: String,
    #[serde(default)]
    pub room_b: Option<String>,
    pub wall: CardinalWall,
    /// Signed offset in meters from the center of `room_a`'s specified wall along `+X` (North/South) or `+Z` (East/West).
    #[serde(default)]
    pub offset_m: f32,
    #[serde(default = "default_door_width")]
    pub width_m: f32,
    #[serde(default = "default_door_height")]
    pub height_m: f32,
    #[serde(default = "default_true")]
    pub has_frame: bool,
    #[serde(default)]
    pub door_hinge: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PropAnchor {
    #[default]
    Center,
    Wall {
        wall: CardinalWall,
        #[serde(default)]
        along_m: f32,
        #[serde(default)]
        gap_m: f32,
    },
    /// Room-local XZ offset relative to the room's minimum corner `[x0, z0]`.
    Local {
        #[serde(default)]
        x: f32,
        #[serde(default)]
        z: f32,
    },
    World {
        #[serde(default)]
        x: f32,
        #[serde(default)]
        z: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropSlot {
    pub id: String,
    pub room: String,
    #[serde(default)]
    pub anchor: PropAnchor,
    /// Y-axis yaw in degrees (`0` faces `+Z`, `90` faces `+X`).
    #[serde(default)]
    pub facing_deg: f32,
    /// Bounding box dimensions `[width, height, depth]` in meters.
    #[serde(default = "default_prop_size")]
    pub size: [f32; 3],
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub primitive: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default = "default_prop_clearance")]
    pub clearance_m: f32,
    #[serde(default = "default_true")]
    pub collidable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnchorKind {
    Spawn,
    #[default]
    Poi,
    Light,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorplanAnchor {
    pub id: String,
    #[serde(default)]
    pub kind: AnchorKind,
    pub room: String,
    /// World `[x, z]` coordinates in meters.
    pub pos: [f32; 2],
    #[serde(default)]
    pub y: Option<f32>,
    #[serde(default)]
    pub color: Option<[f32; 3]>,
    #[serde(default)]
    pub intensity: Option<f32>,
    #[serde(default)]
    pub range: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallAxis {
    X,
    Z,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedWallSegment {
    pub id: String,
    pub axis: WallAxis,
    pub center: [f32; 3],
    pub size: [f32; 3],
    pub is_lintel: bool,
    pub material: Option<String>,
    pub rect_xz: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedDoor {
    pub id: String,
    pub room_a: String,
    pub room_b: Option<String>,
    pub axis: WallAxis,
    pub center: [f32; 3],
    pub width_m: f32,
    pub height_m: f32,
    pub thickness: f32,
    pub has_frame: bool,
    pub door_hinge: bool,
    pub opening_rect_xz: [f32; 4],
    pub clearance_rect_xz: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedProp {
    pub id: String,
    pub room: String,
    pub center_xz: [f32; 2],
    pub floor_y: f32,
    pub facing_deg: f32,
    pub size: [f32; 3],
    pub footprint_xz: [f32; 4],
    pub model: Option<String>,
    pub primitive: Option<String>,
    pub material: Option<String>,
    pub clearance_m: f32,
    pub collidable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedAnchor {
    pub id: String,
    pub kind: AnchorKind,
    pub room: String,
    pub pos: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NudgedProp {
    pub id: String,
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    InvalidRoom,
    InvalidDoor,
    InvalidProp,
    DoorClamped,
    PropOverlap,
    PropWallOverlap,
    PropDoorBlock,
    UnreachableRoom,
    UnreachableAnchor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorplanConflict {
    pub kind: ConflictKind,
    pub message: String,
    pub rect_xz: [f32; 4],
    pub entities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloorplanReport {
    pub name: String,
    pub rooms: Vec<RoomSpec>,
    pub walls: Vec<ResolvedWallSegment>,
    pub doors: Vec<ResolvedDoor>,
    pub props: Vec<ResolvedProp>,
    pub anchors: Vec<ResolvedAnchor>,
    pub nudged_props: Vec<NudgedProp>,
    pub conflicts: Vec<FloorplanConflict>,
    pub reachable_rooms: Vec<String>,
    pub unreachable_rooms: Vec<String>,
    pub reachable_anchors: Vec<String>,
    pub unreachable_anchors: Vec<String>,
    pub all_rooms_reachable: bool,
    pub nav_grid: NavGrid3D,
    pub reachable_mask: Vec<bool>,
    pub bounds_xz: [f32; 4],
}

#[derive(Clone)]
struct RawWall {
    axis: WallAxis,
    coord: f32,
    start: f32,
    end: f32,
    y_bottom: f32,
    y_top: f32,
    thickness: f32,
    material: Option<String>,
}

#[derive(Clone)]
struct DoorCut {
    start: f32,
    end: f32,
    y_top: f32,
}

#[derive(Clone)]
struct MergedWallLine {
    axis: WallAxis,
    coord: f32,
    start: f32,
    end: f32,
    y_bottom: f32,
    y_top: f32,
    thickness: f32,
    material: Option<String>,
    cuts: Vec<DoorCut>,
}

fn rect_overlap(a: [f32; 4], b: [f32; 4], pad: f32) -> bool {
    a[0] - pad < b[2] && a[2] + pad > b[0] && a[1] - pad < b[3] && a[3] + pad > b[1]
}

fn rect_overlap_depths(a: [f32; 4], b: [f32; 4]) -> (f32, f32) {
    let ox = a[2].min(b[2]) - a[0].max(b[0]);
    let oz = a[3].min(b[3]) - a[1].max(b[1]);
    (ox, oz)
}

fn rotated_half_extents(size: [f32; 3], facing_deg: f32) -> [f32; 2] {
    let hw = size[0].abs().max(0.05) * 0.5;
    let hd = size[2].abs().max(0.05) * 0.5;
    let (s, c) = facing_deg.to_radians().sin_cos();
    let ac = c.abs();
    let a_s = s.abs();
    [hw * ac + hd * a_s, hw * a_s + hd * ac]
}

fn footprint_from_center(cx: f32, cz: f32, rx: f32, rz: f32) -> [f32; 4] {
    [cx - rx, cz - rz, cx + rx, cz + rz]
}

fn clamp_prop_to_room(
    cx: f32,
    cz: f32,
    rx: f32,
    rz: f32,
    room_rect: [f32; 4],
    wall_t: f32,
) -> [f32; 2] {
    let ht = wall_t * 0.5;
    let min_x = room_rect[0] + ht + rx;
    let max_x = room_rect[2] - ht - rx;
    let min_z = room_rect[1] + ht + rz;
    let max_z = room_rect[3] - ht - rz;
    let nx = if min_x <= max_x {
        cx.clamp(min_x, max_x)
    } else {
        (room_rect[0] + room_rect[2]) * 0.5
    };
    let nz = if min_z <= max_z {
        cz.clamp(min_z, max_z)
    } else {
        (room_rect[1] + room_rect[3]) * 0.5
    };
    [nx, nz]
}

fn find_room<'a>(rooms: &'a [RoomSpec], id: &str) -> Option<&'a RoomSpec> {
    rooms.iter().find(|r| r.id == id)
}

fn merge_wall_lines(raw_walls: Vec<RawWall>) -> Vec<MergedWallLine> {
    const COORD_EPS: f32 = 0.08;
    const SPAN_EPS: f32 = 0.02;

    let mut groups: Vec<Vec<RawWall>> = Vec::new();
    for rw in raw_walls {
        if let Some(g) = groups
            .iter_mut()
            .find(|g| g[0].axis == rw.axis && (g[0].coord - rw.coord).abs() <= COORD_EPS)
        {
            g.push(rw);
        } else {
            groups.push(vec![rw]);
        }
    }

    let mut merged = Vec::new();
    for mut g in groups {
        let axis = g[0].axis;
        let avg_coord = g.iter().map(|w| w.coord).sum::<f32>() / g.len() as f32;
        g.sort_by(|a, b| a.start.total_cmp(&b.start).then_with(|| a.end.total_cmp(&b.end)));

        let mut cur = MergedWallLine {
            axis,
            coord: avg_coord,
            start: g[0].start,
            end: g[0].end,
            y_bottom: g[0].y_bottom,
            y_top: g[0].y_top,
            thickness: g[0].thickness,
            material: g[0].material.clone(),
            cuts: Vec::new(),
        };
        for w in g.into_iter().skip(1) {
            if w.start <= cur.end + SPAN_EPS {
                cur.end = cur.end.max(w.end);
                cur.y_bottom = cur.y_bottom.min(w.y_bottom);
                cur.y_top = cur.y_top.max(w.y_top);
                cur.thickness = cur.thickness.max(w.thickness);
                if cur.material.is_none() {
                    cur.material = w.material;
                }
            } else {
                merged.push(cur);
                cur = MergedWallLine {
                    axis,
                    coord: avg_coord,
                    start: w.start,
                    end: w.end,
                    y_bottom: w.y_bottom,
                    y_top: w.y_top,
                    thickness: w.thickness,
                    material: w.material,
                    cuts: Vec::new(),
                };
            }
        }
        merged.push(cur);
    }
    merged
}

/// Trims vertical (`Axis::Z`) wall ends where they intersect a horizontal (`Axis::X`) wall
/// and extends horizontal corners by half thickness to prevent coplanar overlap at joints.
fn trim_corner_joints(lines: &mut [MergedWallLine]) {
    let horiz: Vec<(f32, f32, f32, f32)> = lines
        .iter()
        .filter(|l| l.axis == WallAxis::X)
        .map(|l| (l.coord, l.start, l.end, l.thickness * 0.5))
        .collect();

    for l in lines.iter_mut() {
        let ht = l.thickness * 0.5;
        if l.axis == WallAxis::X {
            l.start -= ht;
            l.end += ht;
        } else {
            for &(hz, hx0, hx1, h_ht) in &horiz {
                let covers_x = l.coord >= hx0 - h_ht - 0.05 && l.coord <= hx1 + h_ht + 0.05;
                if !covers_x {
                    continue;
                }
                if (l.start - hz).abs() <= h_ht + 0.08 {
                    l.start = hz + h_ht;
                }
                if (l.end - hz).abs() <= h_ht + 0.08 {
                    l.end = hz - h_ht;
                }
            }
        }
    }
}

fn split_wall_line(line_idx: usize, line: &MergedWallLine) -> Vec<ResolvedWallSegment> {
    if line.end - line.start <= 0.02 {
        return Vec::new();
    }
    let mut cuts = line.cuts.clone();
    cuts.sort_by(|a, b| a.start.total_cmp(&b.start));

    let mut out = Vec::new();
    let mut seg_idx = 0usize;
    let mut cursor = line.start;
    let wall_h = (line.y_top - line.y_bottom).max(0.1);
    let thickness = line.thickness.max(0.05);

    let make_seg = |suffix: String,
                    s: f32,
                    e: f32,
                    yb: f32,
                    yt: f32,
                    is_lintel: bool|
     -> ResolvedWallSegment {
        let len = (e - s).max(0.01);
        let h = (yt - yb).max(0.01);
        let mid_along = (s + e) * 0.5;
        let mid_y = (yb + yt) * 0.5;
        let (center, size, rect_xz) = match line.axis {
            WallAxis::X => (
                [mid_along, mid_y, line.coord],
                [len, h, thickness],
                [s, line.coord - thickness * 0.5, e, line.coord + thickness * 0.5],
            ),
            WallAxis::Z => (
                [line.coord, mid_y, mid_along],
                [thickness, h, len],
                [line.coord - thickness * 0.5, s, line.coord + thickness * 0.5, e],
            ),
        };
        ResolvedWallSegment {
            id: format!("w{line_idx}_{suffix}"),
            axis: line.axis,
            center,
            size,
            is_lintel,
            material: line.material.clone(),
            rect_xz,
        }
    };

    for cut in cuts {
        let cs = cut.start.max(line.start);
        let ce = cut.end.min(line.end);
        if ce - cs <= 0.05 {
            continue;
        }
        if cs > cursor + 0.02 {
            out.push(make_seg(
                format!("s{seg_idx}"),
                cursor,
                cs,
                line.y_bottom,
                line.y_bottom + wall_h,
                false,
            ));
            seg_idx += 1;
        }
        if line.y_top - cut.y_top > 0.02 {
            out.push(make_seg(
                format!("l{seg_idx}"),
                cs,
                ce,
                cut.y_top,
                line.y_top,
                true,
            ));
            seg_idx += 1;
        }
        cursor = cursor.max(ce);
    }

    if line.end > cursor + 0.02 {
        out.push(make_seg(
            format!("s{seg_idx}"),
            cursor,
            line.end,
            line.y_bottom,
            line.y_bottom + wall_h,
            false,
        ));
    }

    out
}

pub fn solve_and_validate_floorplan(plan: &Floorplan3D) -> FloorplanReport {
    let mut conflicts = Vec::new();
    let mut rooms = Vec::with_capacity(plan.rooms.len());
    for r in &plan.rooms {
        let mut nr = r.clone();
        nr.rect = r.normalized_rect();
        nr.height = r.height.max(0.5);
        nr.wall_thickness = r.wall_thickness.clamp(0.06, 1.5);
        if nr.rect[2] - nr.rect[0] < 0.5 || nr.rect[3] - nr.rect[1] < 0.5 {
            conflicts.push(FloorplanConflict {
                kind: ConflictKind::InvalidRoom,
                message: format!("Room '{}' is smaller than 0.5m", nr.id),
                rect_xz: nr.rect,
                entities: vec![nr.id.clone()],
            });
        }
        rooms.push(nr);
    }

    let bounds_xz = if rooms.is_empty() {
        [0.0, 0.0, 4.0, 4.0]
    } else {
        let mut min_x = f32::INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for r in &rooms {
            let ht = r.wall_thickness * 0.5;
            min_x = min_x.min(r.rect[0] - ht);
            min_z = min_z.min(r.rect[1] - ht);
            max_x = max_x.max(r.rect[2] + ht);
            max_z = max_z.max(r.rect[3] + ht);
        }
        [min_x, min_z, max_x, max_z]
    };

    let mut raw_walls = Vec::new();
    for r in &rooms {
        let [x0, z0, x1, z1] = r.rect;
        let yb = r.floor_y;
        let yt = r.floor_y + r.height;
        raw_walls.push(RawWall {
            axis: WallAxis::X,
            coord: z0,
            start: x0,
            end: x1,
            y_bottom: yb,
            y_top: yt,
            thickness: r.wall_thickness,
            material: r.wall_material.clone(),
        });
        raw_walls.push(RawWall {
            axis: WallAxis::X,
            coord: z1,
            start: x0,
            end: x1,
            y_bottom: yb,
            y_top: yt,
            thickness: r.wall_thickness,
            material: r.wall_material.clone(),
        });
        raw_walls.push(RawWall {
            axis: WallAxis::Z,
            coord: x0,
            start: z0,
            end: z1,
            y_bottom: yb,
            y_top: yt,
            thickness: r.wall_thickness,
            material: r.wall_material.clone(),
        });
        raw_walls.push(RawWall {
            axis: WallAxis::Z,
            coord: x1,
            start: z0,
            end: z1,
            y_bottom: yb,
            y_top: yt,
            thickness: r.wall_thickness,
            material: r.wall_material.clone(),
        });
    }

    let mut wall_lines = merge_wall_lines(raw_walls);
    trim_corner_joints(&mut wall_lines);

    let mut doors = Vec::new();
    for d in &plan.doors {
        let Some(ra) = find_room(&rooms, &d.room_a) else {
            conflicts.push(FloorplanConflict {
                kind: ConflictKind::InvalidDoor,
                message: format!("Door '{}' references unknown room_a '{}'", d.id, d.room_a),
                rect_xz: bounds_xz,
                entities: vec![d.id.clone(), d.room_a.clone()],
            });
            continue;
        };
        let [x0, z0, x1, z1] = ra.rect;
        let (axis, coord, w_start, w_end) = match d.wall {
            CardinalWall::North => (WallAxis::X, z0, x0, x1),
            CardinalWall::South => (WallAxis::X, z1, x0, x1),
            CardinalWall::West => (WallAxis::Z, x0, z0, z1),
            CardinalWall::East => (WallAxis::Z, x1, z0, z1),
        };
        let center_along = (w_start + w_end) * 0.5 + d.offset_m;
        let req_half = d.width_m.max(0.4) * 0.5;
        let margin = ra.wall_thickness * 0.5 + 0.08;
        let min_along = w_start + margin;
        let max_along = w_end - margin;
        let mut s = center_along - req_half;
        let mut e = center_along + req_half;
        let mut clamped = false;
        if s < min_along {
            s = min_along;
            clamped = true;
        }
        if e > max_along {
            e = max_along;
            clamped = true;
        }
        if e - s < 0.35 {
            conflicts.push(FloorplanConflict {
                kind: ConflictKind::InvalidDoor,
                message: format!("Door '{}' does not fit on wall {:?}", d.id, d.wall),
                rect_xz: ra.rect,
                entities: vec![d.id.clone(), d.room_a.clone()],
            });
            continue;
        }
        let width_eff = e - s;
        let mid_along = (s + e) * 0.5;
        let height_eff = d.height_m.clamp(0.8, ra.height);
        let y_bottom = ra.floor_y;
        let y_top = y_bottom + height_eff;

        let mut thickness = ra.wall_thickness;
        let mut matched_line = None;
        for (idx, line) in wall_lines.iter().enumerate() {
            if line.axis == axis
                && (line.coord - coord).abs() <= 0.12
                && mid_along >= line.start
                && mid_along <= line.end
            {
                matched_line = Some(idx);
                break;
            }
        }
        if let Some(idx) = matched_line {
            let line = &mut wall_lines[idx];
            thickness = line.thickness;
            line.cuts.push(DoorCut {
                start: s,
                end: e,
                y_top,
            });
        }

        let clear_depth = (width_eff * 0.55).max(0.65);
        let ht = thickness * 0.5;
        let (center, opening_rect_xz, clearance_rect_xz) = match axis {
            WallAxis::X => (
                [mid_along, y_bottom + height_eff * 0.5, coord],
                [s, coord - ht, e, coord + ht],
                [s, coord - ht - clear_depth, e, coord + ht + clear_depth],
            ),
            WallAxis::Z => (
                [coord, y_bottom + height_eff * 0.5, mid_along],
                [coord - ht, s, coord + ht, e],
                [coord - ht - clear_depth, s, coord + ht + clear_depth, e],
            ),
        };

        if clamped {
            conflicts.push(FloorplanConflict {
                kind: ConflictKind::DoorClamped,
                message: format!("Door '{}' was clamped inside wall {:?}", d.id, d.wall),
                rect_xz: opening_rect_xz,
                entities: vec![d.id.clone(), d.room_a.clone()],
            });
        }

        doors.push(ResolvedDoor {
            id: d.id.clone(),
            room_a: d.room_a.clone(),
            room_b: d.room_b.clone(),
            axis,
            center,
            width_m: width_eff,
            height_m: height_eff,
            thickness,
            has_frame: d.has_frame,
            door_hinge: d.door_hinge,
            opening_rect_xz,
            clearance_rect_xz,
        });
    }

    let mut walls = Vec::new();
    for (idx, line) in wall_lines.iter().enumerate() {
        walls.extend(split_wall_line(idx, line));
    }

    let mut props: Vec<ResolvedProp> = Vec::new();
    let mut prop_wall_anchored: Vec<bool> = Vec::new();
    let mut initial_positions: Vec<[f32; 2]> = Vec::new();
    let mut nudge_reasons: Vec<Option<String>> = Vec::new();

    for p in &plan.props {
        let Some(room) = find_room(&rooms, &p.room) else {
            conflicts.push(FloorplanConflict {
                kind: ConflictKind::InvalidProp,
                message: format!("Prop '{}' references unknown room '{}'", p.id, p.room),
                rect_xz: bounds_xz,
                entities: vec![p.id.clone(), p.room.clone()],
            });
            continue;
        };
        let size = [
            p.size[0].abs().max(0.05),
            p.size[1].abs().max(0.05),
            p.size[2].abs().max(0.05),
        ];
        let [rx, rz] = rotated_half_extents(size, p.facing_deg);
        let [x0, z0, x1, z1] = room.rect;
        let ht = room.wall_thickness * 0.5;
        let mut wall_anchored = false;
        let [cx, cz] = match p.anchor {
            PropAnchor::Center => room.center_xz(),
            PropAnchor::Local { x, z } => [x0 + x, z0 + z],
            PropAnchor::World { x, z } => [x, z],
            PropAnchor::Wall {
                wall,
                along_m,
                gap_m,
            } => {
                wall_anchored = true;
                let g = gap_m.max(0.0);
                match wall {
                    CardinalWall::North => [(x0 + x1) * 0.5 + along_m, z0 + ht + g + rz],
                    CardinalWall::South => [(x0 + x1) * 0.5 + along_m, z1 - ht - g - rz],
                    CardinalWall::West => [x0 + ht + g + rx, (z0 + z1) * 0.5 + along_m],
                    CardinalWall::East => [x1 - ht - g - rx, (z0 + z1) * 0.5 + along_m],
                }
            }
        };
        let fp = footprint_from_center(cx, cz, rx, rz);
        initial_positions.push([cx, cz]);
        prop_wall_anchored.push(wall_anchored);
        nudge_reasons.push(None);
        props.push(ResolvedProp {
            id: p.id.clone(),
            room: p.room.clone(),
            center_xz: [cx, cz],
            floor_y: room.floor_y,
            facing_deg: p.facing_deg,
            size,
            footprint_xz: fp,
            model: p.model.clone(),
            primitive: p.primitive.clone(),
            material: p.material.clone(),
            clearance_m: p.clearance_m.max(0.0),
            collidable: p.collidable,
        });
    }

    if plan.auto_resolve {
        for i in 0..props.len() {
            if let Some(room) = find_room(&rooms, &props[i].room) {
                let [rx, rz] = rotated_half_extents(props[i].size, props[i].facing_deg);
                let clamped = clamp_prop_to_room(
                    props[i].center_xz[0],
                    props[i].center_xz[1],
                    rx,
                    rz,
                    room.rect,
                    room.wall_thickness,
                );
                if (clamped[0] - props[i].center_xz[0]).abs() > 1e-3
                    || (clamped[1] - props[i].center_xz[1]).abs() > 1e-3
                {
                    props[i].center_xz = clamped;
                    props[i].footprint_xz = footprint_from_center(clamped[0], clamped[1], rx, rz);
                    nudge_reasons[i] = Some(String::from("clamped inside room walls"));
                }
            }
        }

        for _ in 0..16 {
            let mut moved = false;

            for i in 0..props.len() {
                let room_opt = find_room(&rooms, &props[i].room).cloned();
                let Some(room) = room_opt else { continue };
                let [rx, rz] = rotated_half_extents(props[i].size, props[i].facing_deg);
                for door in &doors {
                    if !rect_overlap(props[i].footprint_xz, door.clearance_rect_xz, 0.0) {
                        continue;
                    }
                    let (ox, oz) =
                        rect_overlap_depths(props[i].footprint_xz, door.clearance_rect_xz);
                    if ox <= 0.0 || oz <= 0.0 {
                        continue;
                    }
                    let d_cx = (door.clearance_rect_xz[0] + door.clearance_rect_xz[2]) * 0.5;
                    let d_cz = (door.clearance_rect_xz[1] + door.clearance_rect_xz[3]) * 0.5;
                    let (mut nx, mut nz) = (props[i].center_xz[0], props[i].center_xz[1]);
                    match door.axis {
                        WallAxis::X => {
                            let dir = if nx >= d_cx { 1.0 } else { -1.0 };
                            nx += dir * (ox + props[i].clearance_m.max(0.05));
                        }
                        WallAxis::Z => {
                            let dir = if nz >= d_cz { 1.0 } else { -1.0 };
                            nz += dir * (oz + props[i].clearance_m.max(0.05));
                        }
                    }
                    let c = clamp_prop_to_room(nx, nz, rx, rz, room.rect, room.wall_thickness);
                    if (c[0] - props[i].center_xz[0]).abs() > 1e-3
                        || (c[1] - props[i].center_xz[1]).abs() > 1e-3
                    {
                        props[i].center_xz = c;
                        props[i].footprint_xz = footprint_from_center(c[0], c[1], rx, rz);
                        nudge_reasons[i] = Some(format!("cleared doorway '{}'", door.id));
                        moved = true;
                    }
                }
            }

            for i in 0..props.len() {
                for j in (i + 1)..props.len() {
                    if props[i].room != props[j].room {
                        continue;
                    }
                    let pad = props[i].clearance_m.max(props[j].clearance_m);
                    if !rect_overlap(props[i].footprint_xz, props[j].footprint_xz, pad) {
                        continue;
                    }
                    let expanded_a = [
                        props[i].footprint_xz[0] - pad * 0.5,
                        props[i].footprint_xz[1] - pad * 0.5,
                        props[i].footprint_xz[2] + pad * 0.5,
                        props[i].footprint_xz[3] + pad * 0.5,
                    ];
                    let expanded_b = [
                        props[j].footprint_xz[0] - pad * 0.5,
                        props[j].footprint_xz[1] - pad * 0.5,
                        props[j].footprint_xz[2] + pad * 0.5,
                        props[j].footprint_xz[3] + pad * 0.5,
                    ];
                    let (ox, oz) = rect_overlap_depths(expanded_a, expanded_b);
                    if ox <= 0.0 || oz <= 0.0 {
                        continue;
                    }
                    let dx = props[j].center_xz[0] - props[i].center_xz[0];
                    let dz = props[j].center_xz[1] - props[i].center_xz[1];
                    let (push_x, push_z) = if ox < oz {
                        let sgn = if dx >= 0.0 { 1.0 } else { -1.0 };
                        (sgn * (ox + 0.02), 0.0)
                    } else {
                        let sgn = if dz >= 0.0 { 1.0 } else { -1.0 };
                        (0.0, sgn * (oz + 0.02))
                    };
                    let room_opt = find_room(&rooms, &props[j].room).cloned();
                    let Some(room) = room_opt else { continue };
                    let [rjx, rjz] = rotated_half_extents(props[j].size, props[j].facing_deg);
                    let [rix, riz] = rotated_half_extents(props[i].size, props[i].facing_deg);

                    let cand_j = clamp_prop_to_room(
                        props[j].center_xz[0] + push_x,
                        props[j].center_xz[1] + push_z,
                        rjx,
                        rjz,
                        room.rect,
                        room.wall_thickness,
                    );
                    let j_moved = (cand_j[0] - props[j].center_xz[0]).abs() > 1e-3
                        || (cand_j[1] - props[j].center_xz[1]).abs() > 1e-3;
                    if j_moved && (!prop_wall_anchored[j] || prop_wall_anchored[i]) {
                        props[j].center_xz = cand_j;
                        props[j].footprint_xz = footprint_from_center(cand_j[0], cand_j[1], rjx, rjz);
                        nudge_reasons[j] =
                            Some(format!("resolved overlap with '{}'", props[i].id));
                        moved = true;
                    } else {
                        let cand_i = clamp_prop_to_room(
                            props[i].center_xz[0] - push_x,
                            props[i].center_xz[1] - push_z,
                            rix,
                            riz,
                            room.rect,
                            room.wall_thickness,
                        );
                        if (cand_i[0] - props[i].center_xz[0]).abs() > 1e-3
                            || (cand_i[1] - props[i].center_xz[1]).abs() > 1e-3
                        {
                            props[i].center_xz = cand_i;
                            props[i].footprint_xz =
                                footprint_from_center(cand_i[0], cand_i[1], rix, riz);
                            nudge_reasons[i] =
                                Some(format!("resolved overlap with '{}'", props[j].id));
                            moved = true;
                        }
                    }
                }
            }

            if !moved {
                break;
            }
        }
    }

    let mut nudged_props = Vec::new();
    for i in 0..props.len() {
        let from = initial_positions[i];
        let to = props[i].center_xz;
        if (to[0] - from[0]).abs() > 1e-3 || (to[1] - from[1]).abs() > 1e-3 {
            nudged_props.push(NudgedProp {
                id: props[i].id.clone(),
                from,
                to,
                reason: nudge_reasons[i]
                    .clone()
                    .unwrap_or_else(|| String::from("auto_resolve")),
            });
        }
    }

    for i in 0..props.len() {
        if let Some(room) = find_room(&rooms, &props[i].room) {
            let ht = room.wall_thickness * 0.5;
            let [x0, z0, x1, z1] = room.rect;
            let fp = props[i].footprint_xz;
            if fp[0] < x0 + ht - 0.02
                || fp[2] > x1 - ht + 0.02
                || fp[1] < z0 + ht - 0.02
                || fp[3] > z1 - ht + 0.02
            {
                conflicts.push(FloorplanConflict {
                    kind: ConflictKind::PropWallOverlap,
                    message: format!(
                        "Prop '{}' overlaps walls of room '{}'",
                        props[i].id, props[i].room
                    ),
                    rect_xz: fp,
                    entities: vec![props[i].id.clone(), props[i].room.clone()],
                });
            }
        }
        for door in &doors {
            if rect_overlap(props[i].footprint_xz, door.clearance_rect_xz, 0.0) {
                conflicts.push(FloorplanConflict {
                    kind: ConflictKind::PropDoorBlock,
                    message: format!(
                        "Prop '{}' encroaches on clearance zone of door '{}'",
                        props[i].id, door.id
                    ),
                    rect_xz: props[i].footprint_xz,
                    entities: vec![props[i].id.clone(), door.id.clone()],
                });
            }
        }
        for j in (i + 1)..props.len() {
            let pad = props[i].clearance_m.max(props[j].clearance_m);
            let hard = rect_overlap(props[i].footprint_xz, props[j].footprint_xz, 0.0);
            let soft = rect_overlap(props[i].footprint_xz, props[j].footprint_xz, pad);
            if hard || (soft && !plan.auto_resolve) {
                conflicts.push(FloorplanConflict {
                    kind: ConflictKind::PropOverlap,
                    message: format!(
                        "Prop '{}' overlaps prop '{}'",
                        props[i].id, props[j].id
                    ),
                    rect_xz: [
                        props[i].footprint_xz[0].min(props[j].footprint_xz[0]),
                        props[i].footprint_xz[1].min(props[j].footprint_xz[1]),
                        props[i].footprint_xz[2].max(props[j].footprint_xz[2]),
                        props[i].footprint_xz[3].max(props[j].footprint_xz[3]),
                    ],
                    entities: vec![props[i].id.clone(), props[j].id.clone()],
                });
            }
        }
    }

    let mut anchors = Vec::with_capacity(plan.anchors.len());
    for a in &plan.anchors {
        let room = find_room(&rooms, &a.room);
        let default_y = match (a.kind, room) {
            (AnchorKind::Light, Some(r)) => r.floor_y + (r.height - 0.35).max(0.5),
            (_, Some(r)) => r.floor_y,
            (AnchorKind::Light, None) => 2.6,
            _ => 0.0,
        };
        anchors.push(ResolvedAnchor {
            id: a.id.clone(),
            kind: a.kind,
            room: a.room.clone(),
            pos: [a.pos[0], a.y.unwrap_or(default_y), a.pos[1]],
            color: a.color.unwrap_or([1.0, 0.94, 0.84]),
            intensity: a.intensity.unwrap_or(3.0),
            range: a.range.unwrap_or(8.0),
        });
    }

    let cell_size = plan.cell_size_m.clamp(0.15, 2.0);
    let capsule_radius = plan.capsule_radius_m.clamp(0.05, 1.5);
    let base_floor_y = rooms.first().map(|r| r.floor_y).unwrap_or(0.0);
    let pad = cell_size * 2.0;
    let origin = [bounds_xz[0] - pad, bounds_xz[1] - pad];
    let gw = (((bounds_xz[2] - bounds_xz[0]) + pad * 2.0) / cell_size)
        .ceil()
        .max(1.0) as u32;
    let gh = (((bounds_xz[3] - bounds_xz[1]) + pad * 2.0) / cell_size)
        .ceil()
        .max(1.0) as u32;

    let mut raw_grid = NavGrid3D::new(origin, cell_size, gw, gh, base_floor_y, false);
    for r in &rooms {
        raw_grid.mark_rect_world(r.rect[0], r.rect[1], r.rect[2], r.rect[3], true);
    }
    for w in &walls {
        if w.is_lintel {
            continue;
        }
        raw_grid.mark_rect_world(w.rect_xz[0], w.rect_xz[1], w.rect_xz[2], w.rect_xz[3], false);
    }
    for d in &doors {
        raw_grid.mark_rect_world(
            d.opening_rect_xz[0],
            d.opening_rect_xz[1],
            d.opening_rect_xz[2],
            d.opening_rect_xz[3],
            true,
        );
    }
    for p in &props {
        if p.collidable {
            raw_grid.mark_rect_world(
                p.footprint_xz[0],
                p.footprint_xz[1],
                p.footprint_xz[2],
                p.footprint_xz[3],
                false,
            );
        }
    }

    let nav_grid = raw_grid.erode(capsule_radius);

    let spawn_xz = anchors
        .iter()
        .find(|a| a.kind == AnchorKind::Spawn)
        .map(|a| [a.pos[0], a.pos[2]])
        .or_else(|| rooms.first().map(RoomSpec::center_xz))
        .unwrap_or([0.0, 0.0]);
    let (_, reachable_mask) = nav_grid.flood_fill_from_world(spawn_xz[0], spawn_xz[1]);

    let mut reachable_rooms = Vec::new();
    let mut unreachable_rooms = Vec::new();
    for r in &rooms {
        let [x0, z0, x1, z1] = r.rect;
        let (cx0, cz0) = nav_grid.world_to_cell_i32(x0, z0);
        let (cx1, cz1) = nav_grid.world_to_cell_i32(x1, z1);
        let mut ok = false;
        'scan: for cz in cz0.max(0)..=cz1.min(nav_grid.height as i32 - 1) {
            for cx in cx0.max(0)..=cx1.min(nav_grid.width as i32 - 1) {
                if nav_grid.is_cell_reachable(&reachable_mask, cx as u32, cz as u32) {
                    ok = true;
                    break 'scan;
                }
            }
        }
        if ok {
            reachable_rooms.push(r.id.clone());
        } else {
            unreachable_rooms.push(r.id.clone());
            conflicts.push(FloorplanConflict {
                kind: ConflictKind::UnreachableRoom,
                message: format!("Room '{}' is unreachable from spawn", r.id),
                rect_xz: r.rect,
                entities: vec![r.id.clone()],
            });
        }
    }

    let mut reachable_anchors = Vec::new();
    let mut unreachable_anchors = Vec::new();
    let snap_r = ((0.75 / cell_size).ceil() as i32).max(2);
    for a in &anchors {
        let ok = nav_grid
            .nearest_walkable_cell(a.pos[0], a.pos[2], snap_r)
            .is_some_and(|(cx, cz)| nav_grid.is_cell_reachable(&reachable_mask, cx, cz));
        if ok || matches!(a.kind, AnchorKind::Light) {
            if ok {
                reachable_anchors.push(a.id.clone());
            }
        } else {
            unreachable_anchors.push(a.id.clone());
            conflicts.push(FloorplanConflict {
                kind: ConflictKind::UnreachableAnchor,
                message: format!("Anchor '{}' is unreachable from spawn", a.id),
                rect_xz: [a.pos[0] - 0.3, a.pos[2] - 0.3, a.pos[0] + 0.3, a.pos[2] + 0.3],
                entities: vec![a.id.clone(), a.room.clone()],
            });
        }
    }

    let all_rooms_reachable = unreachable_rooms.is_empty();

    FloorplanReport {
        name: plan.name.clone(),
        rooms,
        walls,
        doors,
        props,
        anchors,
        nudged_props,
        conflicts,
        reachable_rooms,
        unreachable_rooms,
        reachable_anchors,
        unreachable_anchors,
        all_rooms_reachable,
        nav_grid,
        reachable_mask,
        bounds_xz,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_room_plan() -> Floorplan3D {
        Floorplan3D {
            name: String::from("Duplex"),
            cell_size_m: 0.35,
            capsule_radius_m: 0.35,
            auto_resolve: true,
            rooms: vec![
                RoomSpec {
                    id: String::from("hall"),
                    rect: [0.0, 0.0, 5.0, 4.0],
                    floor_y: 0.0,
                    height: 3.2,
                    wall_thickness: 0.24,
                    floor_material: None,
                    wall_material: None,
                    ceiling_material: None,
                    open_ceiling: false,
                    label: Some(String::from("Hall")),
                },
                RoomSpec {
                    id: String::from("study"),
                    rect: [5.0, 0.0, 10.0, 4.0],
                    floor_y: 0.0,
                    height: 3.2,
                    wall_thickness: 0.24,
                    floor_material: None,
                    wall_material: None,
                    ceiling_material: None,
                    open_ceiling: false,
                    label: Some(String::from("Study")),
                },
            ],
            doors: vec![DoorOpening {
                id: String::from("d1"),
                room_a: String::from("hall"),
                room_b: Some(String::from("study")),
                wall: CardinalWall::East,
                offset_m: 0.0,
                width_m: 1.2,
                height_m: 2.2,
                has_frame: true,
                door_hinge: true,
            }],
            props: Vec::new(),
            anchors: vec![FloorplanAnchor {
                id: String::from("player_spawn"),
                kind: AnchorKind::Spawn,
                room: String::from("hall"),
                pos: [1.5, 2.0],
                y: None,
                color: None,
                intensity: None,
                range: None,
            }],
        }
    }

    #[test]
    fn shared_wall_dedup_door_split_and_reachability() {
        let report = solve_and_validate_floorplan(&two_room_plan());
        assert!(report.all_rooms_reachable, "conflicts: {:?}", report.conflicts);
        assert_eq!(report.unreachable_rooms.len(), 0);

        // Middle wall at x = 5.0 must be deduplicated and split into 2 solid segments + 1 lintel.
        let mid_segs: Vec<&ResolvedWallSegment> = report
            .walls
            .iter()
            .filter(|w| w.axis == WallAxis::Z && (w.center[0] - 5.0).abs() < 0.05)
            .collect();
        assert_eq!(mid_segs.len(), 3, "expected left+right+lintel, got {mid_segs:?}");
        let lintels = mid_segs.iter().filter(|w| w.is_lintel).count();
        assert_eq!(lintels, 1);

        // Zero overlapping coplanar wall segments across the entire floorplan.
        for i in 0..report.walls.len() {
            for j in (i + 1)..report.walls.len() {
                let a = &report.walls[i];
                let b = &report.walls[j];
                if a.axis == b.axis && a.is_lintel == b.is_lintel {
                    let y_overlap = a.center[1] - a.size[1] * 0.5 < b.center[1] + b.size[1] * 0.5 - 0.01
                        && a.center[1] + a.size[1] * 0.5 > b.center[1] - b.size[1] * 0.5 + 0.01;
                    if y_overlap {
                        assert!(
                            !rect_overlap(a.rect_xz, b.rect_xz, -0.01),
                            "overlapping coplanar walls: {a:?} vs {b:?}"
                        );
                    }
                }
            }
        }

        let path = report
            .nav_grid
            .find_path_world([1.5, 0.0, 2.0], [8.5, 0.0, 2.0]);
        assert!(path.len() >= 2, "expected nav path between rooms");
        assert!(!report.nav_grid.is_walkable_world(5.0, 0.5));
    }

    #[test]
    fn blocked_doorway_reports_unreachable_room_and_conflict() {
        let mut plan = two_room_plan();
        plan.auto_resolve = false;
        plan.props.push(PropSlot {
            id: String::from("blocker"),
            room: String::from("hall"),
            anchor: PropAnchor::World { x: 4.7, z: 2.0 },
            facing_deg: 0.0,
            size: [1.0, 2.0, 2.2],
            model: None,
            primitive: Some(String::from("cube")),
            material: None,
            clearance_m: 0.1,
            collidable: true,
        });
        let report = solve_and_validate_floorplan(&plan);
        assert!(!report.all_rooms_reachable);
        assert_eq!(report.unreachable_rooms, vec!["study"]);
        assert!(
            report
                .conflicts
                .iter()
                .any(|c| c.kind == ConflictKind::PropDoorBlock)
        );
    }

    #[test]
    fn auto_resolve_nudges_overlapping_props() {
        let mut plan = two_room_plan();
        plan.auto_resolve = true;
        plan.props.push(PropSlot {
            id: String::from("desk_a"),
            room: String::from("hall"),
            anchor: PropAnchor::Center,
            facing_deg: 0.0,
            size: [1.2, 0.8, 0.8],
            model: None,
            primitive: Some(String::from("cube")),
            material: None,
            clearance_m: 0.15,
            collidable: true,
        });
        plan.props.push(PropSlot {
            id: String::from("desk_b"),
            room: String::from("hall"),
            anchor: PropAnchor::Center,
            facing_deg: 0.0,
            size: [1.2, 0.8, 0.8],
            model: None,
            primitive: Some(String::from("cube")),
            material: None,
            clearance_m: 0.15,
            collidable: true,
        });
        let report = solve_and_validate_floorplan(&plan);
        assert!(!report.nudged_props.is_empty());
        assert!(
            !report
                .conflicts
                .iter()
                .any(|c| c.kind == ConflictKind::PropOverlap),
            "conflicts: {:?}",
            report.conflicts
        );
        assert!(!rect_overlap(
            report.props[0].footprint_xz,
            report.props[1].footprint_xz,
            0.0
        ));
    }

    #[test]
    fn floorplan_ron_defaults_deserialize_cleanly() {
        let minimal = r#"(
            rooms: [(id: "r1", rect: (0.0, 0.0, 4.0, 4.0))],
        )"#;
        let plan: Floorplan3D = ron::from_str(minimal).unwrap();
        assert_eq!(plan.name, "Floorplan");
        assert!((plan.cell_size_m - 0.35).abs() < 1e-4);
        assert!(plan.auto_resolve);
        assert!((plan.rooms[0].height - 3.2).abs() < 1e-4);
        assert!((plan.rooms[0].wall_thickness - 0.24).abs() < 1e-4);
    }
}
