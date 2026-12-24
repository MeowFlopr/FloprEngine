# 3D monitor cameras and picking

## One display, several viewpoints

Keep one active 3D camera with no `render_target` for the main image. Create ordinary
perspective or orthographic 3D cameras for the feeds. Give each source for a single
display the same `render_target` (for example `rt:desk`) and activate only the initial
source. Set the display's UI image or material texture to `rt:desk`. This is a virtual
texture, not a file to package. Camera target and position arguments use world space,
even under a parent.

```rhai
fn on_start() {
    let source = find_id("Hallway");
    set_camera_feed_pose_3d(source, 2.0, 3.1, 4.0, 2.0, 0.8, 0.0, 58.0);
    set_camera_feed_active_3d(source, true);
}

fn on_event(name, data) {
    if name == "select_lobby" {
        set_camera_feed_active_3d(find_id("Lobby"), true);
    }
}
```

- Activating a feed stops its siblings with the same normalized target (`desk` and
  `rt:desk` match). Other displays, player input, cuts and the main camera are independent.
  An unknown ID, main camera or 2D camera is ignored. A source must be active in the
  entity hierarchy before selection. Disabling a feed stops updates, not a guarantee of
  a black image: hide the display or draw a no-signal overlay if needed.
- The 3D renderer updates up to four enabled views in entity ID order. Each dimension of
  `render_target_size` is bounded to 32–1024 pixels. Start with one 512×288 view and
  measure on the target device before enabling several at once. Additional viewpoints on
  one display do not need additional simultaneous views.
- For `set_camera_feed_pose_3d` use a final argument of `0.0` to keep the current lens.
  For orthographic feeds this is the height, not a perspective angle.
- Camera changes are deferred. Query functions use the immutable snapshot for this tick,
  not a new pose queued earlier in the same callback.

## Interaction from the main camera

```rhai
fn on_update(dt) {
    let x = viewport_width() * 0.5;
    let y = viewport_height() * 0.5;
    let hit = screen_raycast_3d(x, y, 3.0);
    if hit != () && hit.tag == "switch" {
        set_ui_visible("UseHint", true);
    } else {
        set_ui_visible("UseHint", false);
    }
}
```

For cursor picking substitute `mouse_x()` and `mouse_y()`. Input is in viewport pixels
from the top left, using the same projection as `world_to_screen_3d`. Both projection
types are supported. `screen_to_ray_3d(x, y)` returns `#{ ox, oy, oz, dx, dy, dz }`,
a point on the visible near plane and a unit direction. Off-viewport input returns `()`.

`screen_raycast_3d(x, y, distance)` returns the nearest solid hit excluding the calling
entity and triggers, or `()`. Use `screen_raycast_3d_mask(x, y, distance, mask)` to
filter layers. Include walls in the mask when they must block interaction, then test
the hit's tag. The hit fields are `id`, `name`, `tag`, `x/y/z`, `nx/ny/nz` and
`distance` (measured from the near plane). Mesh rendering alone does not provide a
collider. Use `Collider3D`, or set `collider` on a terrain. Script raycasts use the same
cached triangle collision geometry as physics, not rendered pixels or animated skin.

For a static glTF `TriMesh`, `submesh = 0` includes every drawn mesh instance and its
primitives in the rest pose. A positive index selects just that mesh, as in the
renderer. Prefer a low-poly proxy for large detailed sets; use simple shapes for moving
objects. Moving mesh colliders retain the original single-primitive behavior. Reload
the scene after replacing a collision asset to rebuild cached triangles.
