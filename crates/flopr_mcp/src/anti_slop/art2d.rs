use flopr_art::{ArtSpec, FillStyle, ShadingMode, SurfaceTexture};
use flopr_core::{Collider2D, EngineWorld, EntityMeta, Sprite2D, UiElement, ViewMode};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

fn inspect_raw_layers(layers: Option<&Vec<Value>>, scope: &str, warnings: &mut Vec<String>) {
    let Some(items) = layers else {
        return;
    };
    for (idx, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        if obj.contains_key("color") && !obj.contains_key("fill") {
            let label = obj
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("{scope}[{idx}]"));
            warnings.push(format!(
                "Layer '{label}' passed top-level 'color', which ArtLayer ignores (defaults to flat white #ffffff). Use fill: {{ \"type\": \"solid\", \"color\": \"#...\" }} (or linear_gradient / radial_gradient)."
            ));
        }
    }
}

pub(crate) fn review_generated_art(spec: &ArtSpec, raw_args: &Value) -> Value {
    let mut warnings = Vec::new();
    inspect_raw_layers(raw_args.get("layers").and_then(Value::as_array), "layers", &mut warnings);
    if let Some(scatters) = raw_args.get("scatters").and_then(Value::as_array) {
        for (s_idx, scatter) in scatters.iter().enumerate() {
            inspect_raw_layers(
                scatter.get("layers").and_then(Value::as_array),
                &format!("scatters[{s_idx}].layers"),
                &mut warnings,
            );
        }
    }

    let mut layer_count = 0usize;
    let mut has_shading = false;
    let mut has_outline = false;
    let mut has_texture = false;
    let mut has_shadow_or_ao = false;
    let mut has_gradient = false;

    for layer in spec
        .layers
        .iter()
        .chain(spec.scatters.iter().flat_map(|s| s.layers.iter()))
    {
        layer_count += 1;
        if !matches!(layer.shading, ShadingMode::Flat) {
            has_shading = true;
        }
        if layer.outline.is_some() {
            has_outline = true;
        }
        if !matches!(layer.texture, SurfaceTexture::None) {
            has_texture = true;
        }
        if layer.shadow.is_some() || layer.inner_ao.is_some() {
            has_shadow_or_ao = true;
        }
        if !matches!(layer.fill, FillStyle::Solid { .. }) {
            has_gradient = true;
        }
    }

    let flat_single_primitive = spec.layers.len() <= 1
        && spec.scatters.is_empty()
        && !has_shading
        && !has_outline
        && !has_texture
        && !has_shadow_or_ao
        && !has_gradient;
    if flat_single_primitive {
        warnings.push(String::from(
            "Single-layer flat solid primitive detected: compose multi-layer details with shading (cel/soft_bevel/metallic), outline, texture, or gradients instead of tinting flat mask shapes.",
        ));
    }

    json!({
        "layer_count": layer_count,
        "has_shading": has_shading,
        "has_outline": has_outline,
        "has_texture": has_texture,
        "has_shadow_or_ao": has_shadow_or_ao,
        "has_gradient": has_gradient,
        "flat_single_primitive": flat_single_primitive,
        "warnings": warnings,
    })
}

#[derive(Default)]
pub(crate) struct Art2dAuditSummary {
    pub textured_sprites: usize,
    pub monochrome_sprites: usize,
    pub monochrome_textures: Vec<String>,
}

fn is_monochrome_mask_png(bytes: &[u8]) -> Option<bool> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let mut opaque_pixels = 0usize;
    let mut buckets: HashSet<(u8, u8, u8)> = HashSet::new();
    for p in rgba.pixels() {
        if p.0[3] < 200 {
            continue;
        }
        opaque_pixels += 1;
        buckets.insert((p.0[0] >> 3, p.0[1] >> 3, p.0[2] >> 3));
        if buckets.len() >= 2 {
            return Some(false);
        }
    }
    Some(opaque_pixels >= 32 && buckets.len() <= 1)
}

pub(crate) fn audit_2d_sprites(
    world: &EngineWorld,
    warnings: &mut Vec<String>,
) -> Art2dAuditSummary {
    let mut summary = Art2dAuditSummary::default();
    if world.view_mode != ViewMode::Mode2D {
        return summary;
    }

    let mut cache: HashMap<String, Option<bool>> = HashMap::new();
    let mut mono_set = BTreeSet::new();

    for (meta, ui, sprite, col2) in world
        .ecs
        .query::<(
            &EntityMeta,
            Option<&UiElement>,
            Option<&Sprite2D>,
            Option<&Collider2D>,
        )>()
        .iter()
    {
        if !world.is_entity_active_in_hierarchy(meta.id)
            || ui.is_some()
            || col2.is_some_and(|c| c.is_trigger)
        {
            continue;
        }
        let Some(sp) = sprite else {
            continue;
        };
        let Some(tp) = sp.texture.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        if sp.size[0].max(sp.size[1]) < 24.0 {
            continue;
        }
        summary.textured_sprites += 1;
        let is_mono = *cache.entry(tp.to_string()).or_insert_with(|| {
            world
                .read_project_bytes(tp)
                .ok()
                .and_then(|bytes| is_monochrome_mask_png(&bytes))
        });
        if is_mono == Some(true) {
            summary.monochrome_sprites += 1;
            mono_set.insert(tp.to_string());
        }
    }

    summary.monochrome_textures = mono_set.into_iter().collect();
    if summary.textured_sprites >= 2
        && summary.monochrome_sprites >= 2
        && (summary.monochrome_sprites as f32 / summary.textured_sprites as f32) >= 0.5
    {
        let preview: Vec<&str> = summary
            .monochrome_textures
            .iter()
            .take(4)
            .map(String::as_str)
            .collect();
        warnings.push(format!(
            "{}/{} 2D gameplay sprites use flat single-color mask textures ({}): author multi-layer sprites with shading, outlines, or surface detail in generate_art / generate_pixel_sprite instead of tinting flat primitive masks",
            summary.monochrome_sprites,
            summary.textured_sprites,
            preview.join(", ")
        ));
    }

    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EngineRuntime;
    use std::fs;

    #[test]
    fn review_generated_art_flags_top_level_color_and_flat_primitive() {
        let args = json!({
            "path": "assets/textures/disc.png",
            "width": 128,
            "height": 128,
            "layers": [{
                "name": "mask",
                "color": "#ff8800",
                "shape": { "shape": "circle", "cx": 64.0, "cy": 64.0, "r": 50.0 }
            }]
        });
        let spec: ArtSpec = serde_json::from_value(args.clone()).expect("valid spec");
        let review = review_generated_art(&spec, &args);
        assert_eq!(review["flat_single_primitive"], true);
        let warns = review["warnings"].as_array().expect("warnings array");
        assert!(warns.len() >= 2);
        assert!(warns.iter().any(|w| w.as_str().is_some_and(|s| s.contains("top-level 'color'"))));
        assert!(warns.iter().any(|w| w.as_str().is_some_and(|s| s.contains("Single-layer flat solid primitive"))));
    }

    #[test]
    fn review_generated_art_passes_shaded_outlined_multilayer_spec() {
        let args = json!({
            "path": "assets/textures/star.png",
            "width": 128,
            "height": 128,
            "layers": [
                {
                    "name": "body",
                    "shape": { "shape": "star", "cx": 64.0, "cy": 64.0, "r_outer": 48.0, "r_inner": 22.0, "points": 5 },
                    "fill": { "type": "solid", "color": "#ffcc54" },
                    "shading": { "mode": "cel", "steps": 3, "bevel_px": 10.0 },
                    "outline": { "width": 3.0, "color": "#132446" }
                },
                {
                    "name": "core",
                    "shape": { "shape": "circle", "cx": 64.0, "cy": 64.0, "r": 12.0 },
                    "fill": { "type": "solid", "color": "#fff6df" }
                }
            ]
        });
        let spec: ArtSpec = serde_json::from_value(args.clone()).expect("valid spec");
        let review = review_generated_art(&spec, &args);
        assert_eq!(review["flat_single_primitive"], false);
        assert_eq!(review["has_shading"], true);
        assert_eq!(review["has_outline"], true);
        assert_eq!(review["warnings"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn audit_2d_sprites_flags_monochrome_masks_and_passes_multicolor_art() {
        let dir = std::env::temp_dir().join("flopr_mcp_art2d_audit_test");
        let _ = fs::remove_dir_all(&dir);
        let mut rt = EngineRuntime::new_headless();
        assert!(
            rt.execute_tool(
                "create_project",
                &json!({ "path": dir.display().to_string(), "name": "Art2dAudit", "view_mode": "2d" }),
                None,
            )
            .ok
        );

        assert!(
            rt.execute_tool(
                "generate_art",
                &json!({
                    "path": "assets/textures/disc.png",
                    "width": 64,
                    "height": 64,
                    "layers": [{
                        "name": "disc",
                        "shape": { "shape": "circle", "cx": 32.0, "cy": 32.0, "r": 28.0 },
                        "fill": { "type": "solid", "color": "#ffffff" }
                    }]
                }),
                None,
            )
            .ok
        );
        assert!(
            rt.execute_tool(
                "generate_art",
                &json!({
                    "path": "assets/textures/rich_coin.png",
                    "width": 64,
                    "height": 64,
                    "layers": [
                        {
                            "name": "rim",
                            "shape": { "shape": "circle", "cx": 32.0, "cy": 32.0, "r": 28.0 },
                            "fill": { "type": "solid", "color": "#ffcc54" },
                            "shading": { "mode": "cel", "steps": 3, "bevel_px": 8.0 },
                            "outline": { "width": 3.0, "color": "#132446" }
                        },
                        {
                            "name": "inner",
                            "shape": { "shape": "circle", "cx": 32.0, "cy": 32.0, "r": 14.0 },
                            "fill": { "type": "solid", "color": "#fff6df" }
                        }
                    ]
                }),
                None,
            )
            .ok
        );

        assert!(
            rt.execute_tool(
                "spawn_entities",
                &json!({
                    "entities": [
                        { "name": "MaskA", "sprite": { "texture": "assets/textures/disc.png", "size": [64.0, 64.0], "pixel_art": false } },
                        { "name": "MaskB", "sprite": { "texture": "assets/textures/disc.png", "size": [64.0, 64.0], "pixel_art": false } },
                        { "name": "Rich", "sprite": { "texture": "assets/textures/rich_coin.png", "size": [64.0, 64.0], "pixel_art": false } }
                    ]
                }),
                None,
            )
            .ok
        );

        let mut warnings = Vec::new();
        let summary = audit_2d_sprites(&rt.world, &mut warnings);
        assert_eq!(summary.textured_sprites, 3);
        assert_eq!(summary.monochrome_sprites, 2);
        assert_eq!(summary.monochrome_textures, vec!["assets/textures/disc.png"]);
        assert_eq!(warnings.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }
}
