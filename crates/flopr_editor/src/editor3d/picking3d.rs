use crate::EditorApp;
use crate::editor3d::screen_pos_to_ray_3d;
use flopr_core::pick_entity_3d;

pub(crate) fn pick_scene_3d(
    app: &mut EditorApp,
    ui: &egui::Ui,
    rect: egui::Rect,
    pos: egui::Pos2,
) {
    let aspect = app.viewport_size[0].max(1) as f32 / app.viewport_size[1].max(1) as f32;
    let vp = app.editor_3d.view_proj(
        aspect,
        app.cam_3d_target,
        app.cam_3d_yaw,
        app.cam_3d_pitch,
        app.cam_3d_distance,
    );
    let ray = screen_pos_to_ray_3d(rect, pos, app.viewport_size, vp.inverse());
    let ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
    if let Some(hit) = pick_entity_3d(&app.runtime.world, ray, 500.0) {
        if ctrl {
            app.toggle_select(hit.entity_id);
        } else {
            app.select_single(Some(hit.entity_id));
        }
    } else if !ctrl {
        app.select_single(None);
    }
}
