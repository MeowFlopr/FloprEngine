use super::tests::pack_glb;
use super::*;
use serde_json::{Value, json};

#[derive(Default)]
struct Fixture {
    bin: Vec<u8>,
    views: Vec<Value>,
}

impl Fixture {
    fn append(&mut self, data: &[u8]) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let id = self.views.len();
        self.views
            .push(json!({"buffer":0, "byteOffset":self.bin.len(), "byteLength":data.len()}));
        self.bin.extend_from_slice(data);
        id
    }

    fn floats(&mut self, data: &[f32]) -> usize {
        self.append(
            &data
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>(),
        )
    }

    fn glb(&self, mut doc: Value) -> Vec<u8> {
        doc["asset"] = json!({"version":"2.0"});
        doc["buffers"] = json!([{"byteLength":self.bin.len()}]);
        doc["bufferViews"] = json!(self.views);
        pack_glb(&doc.to_string(), &self.bin)
    }

    fn parse(&self, doc: Value) -> Result<GltfSceneAsset, GltfError> {
        parse_gltf_bytes(&self.glb(doc), None)
    }
}

fn triangle() -> (Fixture, Value) {
    let mut f = Fixture::default();
    let rows = f.append(&[255, 1, 2]);
    let xyz = f.floats(&[99.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    let indices = f.append(&[1, 0, 2, 0]);
    let doc = json!({
        "accessors":[
            {"type":"VEC3", "componentType":5126, "count":3, "min":[0,0,0], "max":[1,1,0],
             "sparse":{"count":2, "indices":{"bufferView":rows,"byteOffset":1,"componentType":5121},
             "values":{"bufferView":xyz,"byteOffset":4}}},
            {"type":"SCALAR","componentType":5123,"count":3,
             "sparse":{"count":2,"indices":{"bufferView":indices,"componentType":5123},
             "values":{"bufferView":indices}}}
        ],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],
        "nodes":[{"mesh":0}],
        "scenes":[{"nodes":[0]}],
        "scene":0
    });
    (f, doc)
}

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-5, "{a} != {b}");
}

#[test]
fn sparse_positions_and_indices_reach_file_loader_and_normal_generation() {
    let (f, doc) = triangle();
    let dir = std::env::current_exe().unwrap();
    let path = dir.with_file_name(format!("flopr-sparse-{}.glb", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &f.glb(doc)).unwrap();
    drop(file);
    let parsed = load_gltf_from_file(&path);
    std::fs::remove_file(path).unwrap();
    let asset = parsed.unwrap();
    let mesh = &asset.meshes[0].primitives[0].mesh;
    assert_eq!(mesh.indices, [0, 1, 2]);
    assert_eq!(mesh.vertices[0].position, [0.0; 3]);
    assert_eq!(mesh.vertices[1].position, [1.0, 0.0, 0.0]);
    assert_eq!(mesh.vertices[2].position, [0.0, 1.0, 0.0]);
    assert!(mesh.vertices.iter().all(|v| v.normal == [0.0, 0.0, 1.0]));
}

#[test]
fn sparse_strided_uv_transform_keeps_pbr_maps_and_linear_vertex_color() {
    let (mut f, mut doc) = triangle();
    let base = f.append(&[
        0, 0, 0, 0, 128, 16, 40, 255, 0, 0, 0, 0, 16, 32, 64, 255, 0, 0, 255, 255, 0, 0, 0, 255,
    ]);
    f.views[base]["byteStride"] = json!(8);
    let row = f.append(&1u32.to_le_bytes());
    let replacement = f.append(&[255, 255, 0, 0]);
    let streams = doc["accessors"].as_array_mut().unwrap();
    streams.push(json!({"type":"VEC2","componentType":5123,"normalized":true,"count":3,"bufferView":base,
        "sparse":{"count":1,"indices":{"bufferView":row,"componentType":5125},"values":{"bufferView":replacement}}}));
    streams.push(json!({"type":"VEC4","componentType":5121,"normalized":true,"count":3,"bufferView":base,"byteOffset":4}));
    streams.push(
        json!({"type":"VEC2","componentType":5123,"normalized":true,"count":3,"bufferView":base}),
    );
    let prim = &mut doc["meshes"][0]["primitives"][0];
    prim["attributes"] = json!({"POSITION":0,"TEXCOORD_1":2,"COLOR_0":3,"TEXCOORD_0":4});
    prim["material"] = json!(0);
    let texture = |i: usize| {
        json!({"index":i, "extensions":{"KHR_texture_transform":{
        "offset":[0.5,0.25], "rotation":std::f32::consts::FRAC_PI_2, "scale":[0.5,0.25],"texCoord":1}}})
    };
    let mut normal = texture(2);
    normal["scale"] = json!(0.7);
    let mut ao = texture(3);
    ao["strength"] = json!(0.8);
    let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    doc["images"] = json!(vec![json!({"uri":png}); 5]);
    doc["textures"] = json!([{"source":4},{"source":3},{"source":2},{"source":1},{"source":0}]);
    doc["extensionsUsed"] = json!(["KHR_texture_transform", "KHR_materials_emissive_strength"]);
    doc["materials"] = json!([{"pbrMetallicRoughness":{
        "baseColorTexture":texture(0),"baseColorFactor":[0.25,0.5,1.0,0.6],
        "metallicRoughnessTexture":texture(1),"metallicFactor":0.9,"roughnessFactor":0.3},
        "normalTexture":normal,"occlusionTexture":ao,"emissiveTexture":texture(4),"emissiveFactor":[0.5,0.0,0.0],
        "extensions":{"KHR_materials_emissive_strength":{"emissiveStrength":4.0}}}]);
    let asset = f.parse(doc).unwrap();
    let m = &asset.materials[0];
    assert_eq!(
        [
            m.albedo_tex_index,
            m.mr_tex_index,
            m.normal_tex_index,
            m.ao_tex_index,
            m.emissive_tex_index
        ],
        [Some(4), Some(3), Some(2), Some(1), Some(0)]
    );
    close(m.material.normal_scale, 0.7);
    close(m.material.ao_strength, 0.8);
    close(m.material.metallic, 0.9);
    close(m.material.roughness, 0.3);
    close(m.material.base_color[0], 0.5370987);
    close(m.material.base_color[3], 0.6);
    close(m.material.emissive[0], 0.735357);
    close(m.material.emissive_strength, 4.0);
    let vertices = &asset.meshes[0].primitives[0].mesh.vertices;
    close(vertices[0].color[0], 128.0 / 255.0);
    close(vertices[1].color[1], 32.0 / 255.0);
    for (v, expected) in vertices
        .iter()
        .zip([[0.5, 0.25], [0.5, 0.75], [0.25, 0.25]])
    {
        close(v.uv[0], expected[0]);
        close(v.uv[1], expected[1]);
    }
}

#[test]
fn uv_selection_uses_shared_set_and_preserves_fallback_for_mixed_mappings() {
    let (mut f, mut doc) = triangle();
    let uv0 = f.floats(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let uv1 = f.floats(&[0.2, 0.3, 1.0, 0.0, 0.0, 1.0]);
    for view in [uv0, uv1] {
        doc["accessors"].as_array_mut().unwrap().push(json!({
            "type":"VEC2","componentType":5126,"count":3,"bufferView":view
        }));
    }
    let prim = &mut doc["meshes"][0]["primitives"][0];
    prim["attributes"] = json!({"POSITION":0,"TEXCOORD_0":2,"TEXCOORD_1":3});
    prim["material"] = json!(0);
    doc["images"] = json!([{"uri":"data:image/png;base64,AA=="}]);
    doc["textures"] = json!([{"source":0}]);
    doc["materials"] =
        json!([{"pbrMetallicRoughness":{"baseColorTexture":{"index":0,"texCoord":1}}}]);
    let first = |doc: &Value| {
        f.parse(doc.clone()).unwrap().meshes[0].primitives[0]
            .mesh
            .vertices[0]
            .uv
    };
    assert_eq!(first(&doc), [0.2, 0.3]);
    doc["materials"][0]["normalTexture"] = json!({"index":0,"texCoord":1,
        "extensions":{"KHR_texture_transform":{"offset":[0.5,0.7]}}});
    assert_eq!(first(&doc), [0.2, 0.3]);
    doc["materials"][0]["normalTexture"] = json!({"index":0});
    assert_eq!(first(&doc), [0.0, 0.0]);
}

#[test]
fn secondary_joint_influences_keep_largest_four_and_normalize_after_truncation() {
    let (mut f, mut doc) = triangle();
    for (i, data) in [[0, 1, 2, 3], [1, 2, 20, 30], [4, 5, 6, 7], [120, 70, 7, 5]]
        .into_iter()
        .enumerate()
    {
        let view = f.append(&data.repeat(3));
        doc["accessors"].as_array_mut().unwrap().push(json!({
            "type":"VEC4","componentType":5121,"count":3,"bufferView":view,"normalized":i % 2 == 1
        }));
    }
    doc["meshes"][0]["primitives"][0]["attributes"] = json!({
        "POSITION":0, "JOINTS_0":2,"WEIGHTS_0":3,"JOINTS_1":4,"WEIGHTS_1":5
    });
    doc["nodes"] = json!([{"mesh":0,"skin":0},{"children":[2,3,4,5,6,7,8]},{},{},{},{},{},{},{}]);
    doc["skins"] = json!([{"joints":[1,2,3,4,5,6,7,8]}]);
    doc["scenes"][0]["nodes"] = json!([0, 1]);
    let asset = f.parse(doc).unwrap();
    let v = &asset.meshes[0].primitives[0].mesh.vertices[0];
    assert_eq!(v.joints, [4, 5, 2, 3]);
    for (w, original) in v.weights.iter().zip([120.0, 70.0, 20.0, 30.0]) {
        close(*w, original / 240.0);
    }
    close(v.weights.iter().sum(), 1.0);
}

#[test]
fn sparse_animation_key_drives_world_and_skinning_transforms() {
    let mut f = Fixture::default();
    let times = f.floats(&[0.0, 1.0]);
    let row = f.append(&[1]);
    let values = f.floats(&[2.0, 0.0, 0.0]);
    let doc = json!({
        "accessors":[
            {"type":"SCALAR","componentType":5126,"count":2,"bufferView":times, "min":[0],"max":[1]},
            {"type":"VEC3","componentType":5126,"count":2,"sparse":{"count":1,
             "indices":{"bufferView":row,"componentType":5121},"values":{"bufferView":values}}}
        ],
        "nodes":[{"translation":[0,3,0],"children":[1]},{"name":"arm"}],
        "skins":[{"joints":[1]}],
        "animations":[{"name":"Reach","channels":[{"sampler":0,"target":{"node":1,"path":"translation"}}],
                       "samplers":[{"input":0,"output":1,"interpolation":"LINEAR"}]}]
    });
    let asset = f.parse(doc).unwrap();
    let globals = asset.evaluate_nodes(Some(&Animator3D {
        current_clip: "Reach".to_owned(),
        time: 0.5,
        ..Default::default()
    }));
    assert_eq!(
        globals[1].transform_point3(Vec3::ZERO),
        Vec3::new(1.0, 3.0, 0.0)
    );
    let skin = asset.evaluate_skin(0, Some(0), &globals);
    assert_eq!(skin[0].transform_point3(Vec3::ZERO), Vec3::X);
}

#[test]
fn invalid_sparse_inputs_are_rejected_without_panics_or_dense_expansion() {
    for invalid_rows in [[1, 1], [2, 1], [1, 3]] {
        let (mut f, doc) = triangle();
        f.bin[1..3].copy_from_slice(&invalid_rows);
        assert!(matches!(f.parse(doc), Err(GltfError::InvalidFormat(_))));
    }
    let (mut f, doc) = triangle();
    for (path, value) in [
        ("/accessors/0/count", json!(usize::MAX)),
        ("/accessors/0/sparse/count", json!(0)),
        ("/accessors/0/sparse/indices/componentType", json!(5126)),
        ("/accessors/0/sparse/values/byteOffset", json!(usize::MAX)),
        ("/accessors/0/sparse/values/bufferView", json!(27)),
        ("/accessors/0/sparse/indices/byteOffset", json!(2)),
    ] {
        let mut bad = doc.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(
            matches!(f.parse(bad), Err(GltfError::InvalidFormat(_))),
            "{path}"
        );
    }
    f.views[1]["byteStride"] = json!(16);
    assert!(matches!(
        f.parse(doc.clone()),
        Err(GltfError::InvalidFormat(_))
    ));
    f.views[1].as_object_mut().unwrap().remove("byteStride");
    f.views[1]["byteLength"] = json!(27);
    assert!(matches!(f.parse(doc), Err(GltfError::InvalidFormat(_))));
}

#[test]
fn truncated_and_overflowing_glb_chunks_are_errors() {
    let (f, doc) = triangle();
    let mut glb = f.glb(doc);
    assert!(matches!(
        parse_gltf_bytes(&glb[..glb.len() - 1], None),
        Err(GltfError::InvalidFormat(_))
    ));
    glb[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        parse_gltf_bytes(&glb, None),
        Err(GltfError::InvalidFormat(_))
    ));
}

#[test]
fn strips_and_fans_are_triangulated_with_consistent_winding() {
    let mut f = Fixture::default();
    let pos = f.floats(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0]);
    let fan = f.append(&[0, 1, 3, 2]);
    let doc = json!({
        "accessors":[
            {"bufferView":pos,"type":"VEC3","componentType":5126,"count":4,"min":[0,0,0],"max":[1,1,0]},
            {"bufferView":fan,"type":"SCALAR","componentType":5121,"count":4}
        ],
        "meshes":[{"primitives":[
            {"attributes":{"POSITION":0},"mode":5},
            {"attributes":{"POSITION":0},"indices":1,"mode":6},
            {"attributes":{"POSITION":0},"mode":1}
        ]}],
        "nodes":[{"mesh":0}]
    });
    let asset = f.parse(doc.clone()).unwrap();
    let primitives = &asset.meshes[0].primitives;
    assert_eq!(primitives.len(), 2);
    assert_eq!(primitives[0].mesh.indices, [0, 1, 2, 2, 1, 3]);
    assert_eq!(primitives[1].mesh.indices, [0, 1, 3, 0, 3, 2]);
    for p in primitives {
        assert!(p.mesh.vertices.iter().all(|v| v.normal == [0.0, 0.0, 1.0]));
    }
    let bad = f.bin.last_mut().unwrap();
    *bad = 4;
    assert!(matches!(f.parse(doc), Err(GltfError::InvalidFormat(_))));
}

#[test]
fn external_and_embedded_buffers_share_sparse_decoding_and_scene_flags() {
    let (f, mut doc) = triangle();
    doc["asset"] = json!({"version":"2.0"});
    doc["extras"] = json!({"flopr_character":true,"flopr_single_primitive":true});
    doc["buffers"] = json!([
        {"uri":"mesh.bin","byteLength":f.bin.len()},
        {"uri":"data:application/octet-stream;base64,AQACAA==","byteLength":4}
    ]);
    doc["bufferViews"] = json!(f.views);
    doc["bufferViews"][2]["buffer"] = json!(1);
    doc["bufferViews"][2]["byteOffset"] = json!(0);
    let resolve = |path: &str| (path == "mesh.bin").then(|| f.bin.clone());
    let asset = parse_gltf_bytes(doc.to_string().as_bytes(), Some(&resolve)).unwrap();
    assert!(asset.character && asset.single_primitive);
    let mesh = &asset.meshes[0].primitives[0].mesh;
    assert_eq!(mesh.vertices[1].position, [1.0, 0.0, 0.0]);
    assert_eq!(mesh.indices, [0, 1, 2]);
}
