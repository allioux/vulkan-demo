use std::path::Path;

use nalgebra_glm::{Mat4, Quat, Vec3, quat_to_mat4, scaling, translation, vec3, vec4};
use serde_json::{Value, json};

use super::*;

/// An asymmetric open room that exposes axis, scale, winding, and UV mistakes:
/// a textured floor, two coloured walls, and a transformed two-material cube.
fn map() -> MapData {
    map_with(|_| {})
}

fn map_with(change: impl FnOnce(&mut Value)) -> MapData {
    const VERTEX: usize = 34962;
    const INDEX: usize = 34963;
    let floor: [f32; 12] = [-4., 0., -3., -4., 0., 3., 4., 0., 3., 4., 0., -3.];
    let floor_uvs: [f32; 8] = [0., 0., 0., 3., 4., 3., 4., 0.];
    let back: [f32; 12] = [-4., 0., -3., 4., 0., -3., 4., 3., -3., -4., 3., -3.];
    let left: [f32; 12] = [-4., 0., -3., -4., 3., -3., -4., 3., 3., -4., 0., 3.];
    // Corners of each cube face, counter-clockwise seen from outside.
    let sides: [[[f32; 3]; 4]; 5] = [
        [[1., -1., -1.], [1., 1., -1.], [1., 1., 1.], [1., -1., 1.]],
        [
            [-1., -1., 1.],
            [-1., 1., 1.],
            [-1., 1., -1.],
            [-1., -1., -1.],
        ],
        [
            [-1., -1., -1.],
            [1., -1., -1.],
            [1., -1., 1.],
            [-1., -1., 1.],
        ],
        [[-1., -1., 1.], [1., -1., 1.], [1., 1., 1.], [-1., 1., 1.]],
        [
            [1., -1., -1.],
            [-1., -1., -1.],
            [-1., 1., -1.],
            [1., 1., -1.],
        ],
    ];
    let top = [[[-1., 1., -1.], [-1., 1., 1.], [1., 1., 1.], [1., 1., -1.]]];
    let triangles = |faces: &[[[f32; 3]; 4]]| -> Vec<f32> {
        faces
            .iter()
            .flat_map(|face| [0, 1, 2, 0, 2, 3].map(|corner| face[corner]))
            .flatten()
            .collect()
    };
    let sides = triangles(&sides);
    let top = triangles(&top);

    let mut binary = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut push = |bytes: Vec<u8>, target: usize, component: usize, count: usize, kind: &str| {
        views.push(json!({
            "buffer": 0,
            "byteOffset": binary.len(),
            "byteLength": bytes.len(),
            "target": target
        }));
        accessors.push(json!({
            "bufferView": accessors.len(),
            "componentType": component,
            "count": count,
            "type": kind
        }));
        binary.extend(bytes);
    };
    let bytes = |values: &[f32]| {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    };
    for positions in [&floor[..], &back, &left, &sides, &top] {
        push(bytes(positions), VERTEX, 5126, positions.len() / 3, "VEC3");
    }
    push(bytes(&floor_uvs), VERTEX, 5126, 4, "VEC2");
    let quad = [0_u16, 1, 2, 0, 2, 3];
    let quad = quad.iter().flat_map(|index| index.to_le_bytes()).collect();
    push(quad, INDEX, 5123, 6, "SCALAR");

    let colored = |color: [f32; 4]| json!({"pbrMetallicRoughness": {"baseColorFactor": color}});
    let mut document = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0, 1, 2, 3]}],
        "nodes": [
            {"mesh": 0},
            {"mesh": 1},
            {"mesh": 2},
            {
                "translation": [1.5, 0.0, 0.5],
                "rotation": [0.0, 0.382_683_43, 0.0, 0.923_879_5],
                "scale": [0.5, 0.75, 0.5],
                "children": [4]
            },
            {"translation": [0.0, 1.0, 0.0], "mesh": 3}
        ],
        "meshes": [
            {"primitives": [{
                "attributes": {"POSITION": 0, "TEXCOORD_0": 5}, "indices": 6, "material": 0
            }]},
            {"primitives": [{"attributes": {"POSITION": 1}, "indices": 6, "material": 1}]},
            {"primitives": [{"attributes": {"POSITION": 2}, "indices": 6, "material": 2}]},
            {"primitives": [
                {"attributes": {"POSITION": 3}, "material": 3},
                {"attributes": {"POSITION": 4}, "material": 4}
            ]}
        ],
        "materials": [
            {"pbrMetallicRoughness": {
                "baseColorFactor": [1.0, 1.0, 1.0, 0.25],
                "baseColorTexture": {"index": 0}
            }},
            colored([0.25, 0.45, 0.8, 0.5]),
            colored([0.8, 0.35, 0.2, 1.0]),
            colored([0.95, 0.75, 0.2, 1.0]),
            colored([0.2, 0.9, 0.55, 1.0])
        ],
        "samplers": [{"magFilter": 9728, "minFilter": 9728, "wrapS": 10497, "wrapT": 10497}],
        "images": [{"uri": "unused.png"}],
        "textures": [{"sampler": 0, "source": 0}],
        "bufferViews": views,
        "accessors": accessors,
        "buffers": [{"byteLength": binary.len()}]
    });
    change(&mut document);
    // Distinct colours and non-opaque alpha check orientation and opacity.
    let image = ImageData {
        pixels: vec![
            255, 0, 0, 128, 0, 255, 0, 64, 0, 0, 255, 192, 255, 255, 255, 0,
        ],
        format: ImageFormat::R8G8B8A8,
        width: 2,
        height: 2,
    };
    import_json(document, binary, vec![image]).unwrap()
}

fn matrix(transform: Transform) -> Mat4 {
    Mat4::from_fn(|row, column| transform.model[column][row])
}

fn assert_matrix_close(actual: Mat4, expected: Mat4) {
    for row in 0..4 {
        for column in 0..4 {
            assert!(
                (actual[(row, column)] - expected[(row, column)]).abs() < 1e-5,
                "component ({row}, {column}): expected {}, got {}",
                expected[(row, column)],
                actual[(row, column)]
            );
        }
    }
}

fn world_normal(mesh: &MeshData, transform: Transform) -> Vec3 {
    let model = matrix(transform);
    let point = |index: usize| {
        let position = mesh.vertices[index].position;
        model * vec4(position[0], position[1], position[2], 1.0)
    };
    let a = point(0);
    let b = point(1);
    let c = point(2);
    let ab = vec3(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let ac = vec3(c[0] - a[0], c[1] - a[1], c[2] - a[2]);
    ab.cross(&ac).normalize()
}

#[test]
fn loads_asymmetric_map_and_default_resources() {
    let map = map();
    assert_eq!(map.meshes.len(), 5);
    assert_eq!(map.textures.len(), 2);
    assert_eq!(map.materials.len(), 6);
    assert_eq!(map.instances.len(), 5);

    assert_eq!(map.textures[0].width, 1);
    assert_eq!(map.textures[0].height, 1);
    assert_eq!(map.textures[0].pixels, vec![255; 4]);
    assert!(!map.textures[0].generate_mipmaps);
    assert_eq!(map.materials[0].base_color_factor, [1.0; 4]);
    assert_eq!(map.materials[0].base_color_texture, 0);

    let floor = &map.materials[1];
    assert_eq!(floor.base_color_factor, [1.0; 4]);
    assert_eq!(floor.base_color_texture, 1);
    assert_eq!(floor.sampler.min_filter, Filter::Nearest);
    assert_eq!(floor.sampler.mag_filter, Filter::Nearest);
    assert_eq!(floor.sampler.mipmap_filter, None);
    assert_eq!(floor.sampler.address_mode, AddressMode::Repeat);
    assert!(floor.sampler.anisotropy);
    assert_eq!(map.materials[2].base_color_factor, [0.25, 0.45, 0.8, 1.0]);
    assert_eq!(map.materials[2].base_color_texture, 0);

    assert_eq!(map.textures[1].width, 2);
    assert_eq!(map.textures[1].height, 2);
    assert_eq!(
        map.textures[1].pixels,
        vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ]
    );
}

/// Imports a bundled map with stand-in images: decoding the large JPEG files
/// takes too long without optimizations.
fn load_without_images(name: &str) -> MapData {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(name);
    let gltf::Gltf { document, blob } = gltf::Gltf::open(path).unwrap();
    let buffers = gltf::import_buffers(&document, None, blob).unwrap();
    let images: Vec<_> = document
        .images()
        .map(|_| ImageData {
            pixels: vec![0; 3],
            format: ImageFormat::R8G8B8,
            width: 1,
            height: 1,
        })
        .collect();
    import_document(&document, &buffers, &images).unwrap()
}

#[test]
fn loads_reactor_maps_with_matching_geometry() {
    let index_count = |map: &MapData| -> usize {
        let meshes = &map.meshes;
        meshes.iter().map(|mesh| mesh.indices.len()).sum()
    };
    let [lit, tiled] = ["reactor_painted_lit.glb", "reactor_painted.glb"].map(load_without_images);
    assert!(index_count(&lit) > 0);
    assert_eq!(index_count(&lit), index_count(&tiled));
    assert_eq!(lit.sounds, tiled.sounds);
    let reactor = lit.sounds.iter().find(|sound| sound.name == "reactor");
    let reactor = reactor.expect("the map places the reactor sound");
    assert_eq!(reactor.position, [0.0, 17.0, 4.0]);
    assert_eq!(reactor.range, Some((4.0, 40.0)));
    assert!(tiled.materials.iter().any(|material| {
        material.base_color_texture != 0
            && material.sampler.address_mode == AddressMode::Repeat
            && material.sampler.max_mip_level.is_none()
    }));
    for map in [&lit, &tiled] {
        let mut textured_count = 0;
        let mut clamped_count = 0;
        for material in &map.materials {
            if material.base_color_texture == 0 {
                continue;
            }
            textured_count += 1;
            assert_eq!(material.sampler.min_filter, Filter::Linear);
            assert_eq!(material.sampler.mipmap_filter, Some(Filter::Linear));
            assert!(map.textures[material.base_color_texture].generate_mipmaps);
            match material.sampler.address_mode {
                AddressMode::ClampToEdge => {
                    clamped_count += 1;
                    assert_eq!(material.sampler.max_mip_level, Some(1));
                }
                AddressMode::Repeat => assert_eq!(material.sampler.max_mip_level, None),
            }
        }
        assert!(textured_count > 0);
        assert!(clamped_count > 0);
    }
}

#[test]
fn loads_dream_garden_map() {
    let map = load_without_images("dream_garden.glb");
    assert!(!map.meshes.is_empty());
    assert!(!map.collision.is_empty());
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    assert!(map.sounds.len() > 1);
    for sound in &map.sounds {
        assert!(assets.join(format!("sounds/{}.flac", sound.name)).is_file());
    }

    let lightmaps: Vec<_> = map.materials.iter().filter_map(|m| m.lightmap).collect();
    assert!(lightmaps.len() > 40);
    for lightmap in lightmaps {
        assert_eq!(lightmap.sampler.address_mode, AddressMode::ClampToEdge);
        assert_eq!(lightmap.sampler.max_mip_level, Some(1));
    }
}

#[test]
fn collision_shapes_are_solid_but_invisible() {
    let visible = map();
    let drawn: usize = visible.meshes.iter().map(|mesh| mesh.indices.len()).sum();
    assert!(visible.collision.len() * 3 >= drawn);
    // The floor lies level in the Z-up world.
    assert!(visible.collision[0].iter().all(|point| point.z == 0.0));

    let map = map_with(|document| {
        document["nodes"][0]["extras"] = json!({"collision": true});
    });
    assert_eq!(map.instances.len() + 1, visible.instances.len());
    assert!(map.meshes.len() < visible.meshes.len());
    assert_eq!(map.collision.len(), 2);
    for instance in &map.instances {
        assert!(instance.mesh < map.meshes.len());
    }
}

#[test]
fn preserves_uvs_and_generates_missing_indices() {
    let map = map();
    let floor = &map.meshes[0];
    assert_eq!(floor.indices, vec![0, 1, 2, 0, 2, 3]);
    assert_eq!(floor.vertices[0].tex_coord, [0.0, 0.0]);
    assert_eq!(floor.vertices[1].tex_coord, [0.0, 3.0]);
    assert_eq!(floor.vertices[2].tex_coord, [4.0, 3.0]);
    assert_eq!(floor.vertices[3].tex_coord, [4.0, 0.0]);

    assert_eq!(map.meshes[3].vertices.len(), 30);
    assert_eq!(map.meshes[3].indices, (0..30).collect::<Vec<_>>());
    assert_eq!(map.meshes[4].vertices.len(), 6);
    assert_eq!(map.meshes[4].indices, (0..6).collect::<Vec<_>>());
    assert!(
        map.meshes[1]
            .vertices
            .iter()
            .all(|vertex| { vertex.tex_coord == [0.0; 2] && vertex.color == [1.0; 3] })
    );
}

#[test]
fn converts_axes_without_reversing_winding() {
    let map = map();
    let floor_normal = world_normal(&map.meshes[0], map.instances[0].transform);
    let back_normal = world_normal(&map.meshes[1], map.instances[1].transform);
    let left_normal = world_normal(&map.meshes[2], map.instances[2].transform);
    assert!((floor_normal - vec3(0.0, 0.0, 1.0)).norm() < 1e-5);
    assert!((back_normal - vec3(0.0, -1.0, 0.0)).norm() < 1e-5);
    assert!((left_normal - vec3(1.0, 0.0, 0.0)).norm() < 1e-5);

    let converted = matrix(map.instances[0].transform) * vec4(1.0, 2.0, 3.0, 1.0);
    assert_eq!(converted, vec4(1.0, -3.0, 2.0, 1.0));
}

#[test]
fn flattens_primitive_instances_and_node_transforms() {
    let map = map();
    let bindings: Vec<(usize, usize)> = map
        .instances
        .iter()
        .map(|instance| (instance.mesh, instance.material))
        .collect();
    assert_eq!(bindings, vec![(0, 1), (1, 2), (2, 3), (3, 4), (4, 5)]);

    let angle = 45.0_f32.to_radians();
    let parent = translation(&vec3(1.5, 0.0, 0.5))
        * quat_to_mat4(&Quat::new(
            (angle / 2.0).cos(),
            0.0,
            (angle / 2.0).sin(),
            0.0,
        ))
        * scaling(&vec3(0.5, 0.75, 0.5));
    let expected = yup_to_zup() * parent * translation(&vec3(0.0, 1.0, 0.0));
    assert_matrix_close(matrix(map.instances[3].transform), expected);
    assert_matrix_close(matrix(map.instances[4].transform), expected);
}

fn base_asset() -> (Value, Vec<u8>) {
    let positions = [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let mut binary = Vec::new();
    for position in positions {
        for value in position {
            binary.extend(value.to_le_bytes());
        }
    }
    for index in [0_u16, 1, 2] {
        binary.extend(index.to_le_bytes());
    }
    while !binary.len().is_multiple_of(4) {
        binary.push(0);
    }

    let document = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0},
            "indices": 1,
            "mode": 4
        }]}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 36, "target": 34962},
            {"buffer": 0, "byteOffset": 36, "byteLength": 6, "target": 34963}
        ],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5126,
                "count": 3,
                "type": "VEC3",
                "min": [0.0, 0.0, 0.0],
                "max": [1.0, 1.0, 0.0]
            },
            {
                "bufferView": 1,
                "componentType": 5123,
                "count": 3,
                "type": "SCALAR"
            }
        ],
        "buffers": [{"byteLength": binary.len()}]
    });
    (document, binary)
}

fn import_json(document: Value, binary: Vec<u8>, images: Vec<ImageData>) -> Result<MapData> {
    let bytes = serde_json::to_vec(&document).unwrap();
    let gltf = gltf::Gltf::from_slice_without_validation(&bytes).unwrap();
    let buffers = [buffer::Data(binary)];
    import_document(&gltf.document, &buffers, &images)
}

fn textured_asset() -> (Value, Vec<u8>, Vec<ImageData>) {
    let (mut document, binary) = base_asset();
    document["images"] = json!([{"uri": "unused.png"}]);
    document["textures"] = json!([{"source": 0, "sampler": 0}]);
    document["samplers"] = json!([{}]);
    document["materials"] = json!([{
        "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}
    }]);
    document["meshes"][0]["primitives"][0]["material"] = json!(0);
    let image = ImageData {
        pixels: vec![255; 4],
        format: ImageFormat::R8G8B8A8,
        width: 1,
        height: 1,
    };
    (document, binary, vec![image])
}

const LIGHTMAP_UV: [[f32; 2]; 3] = [[0.1, 0.2], [0.3, 0.4], [0.5, 0.6]];

fn push_uv(document: &mut Value, binary: &mut Vec<u8>, coordinates: [[f32; 2]; 3], semantic: &str) {
    let offset = binary.len();
    for coordinate in coordinates {
        for value in coordinate {
            binary.extend(value.to_le_bytes());
        }
    }
    let view = document["bufferViews"].as_array().unwrap().len();
    document["bufferViews"].as_array_mut().unwrap().push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": 24,
        "target": 34962
    }));
    let accessor = document["accessors"].as_array().unwrap().len();
    document["accessors"].as_array_mut().unwrap().push(json!({
        "bufferView": view,
        "componentType": 5126,
        "count": 3,
        "type": "VEC2"
    }));
    document["meshes"][0]["primitives"][0]["attributes"][semantic] = json!(accessor);
    document["buffers"][0]["byteLength"] = json!(binary.len());
}

fn lightmapped_asset() -> (Value, Vec<u8>, Vec<ImageData>) {
    let (mut document, mut binary, mut images) = textured_asset();
    push_uv(
        &mut document,
        &mut binary,
        [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        "TEXCOORD_0",
    );
    push_uv(&mut document, &mut binary, LIGHTMAP_UV, "TEXCOORD_1");

    document["images"]
        .as_array_mut()
        .unwrap()
        .push(json!({"uri": "lightmap.png"}));
    document["textures"]
        .as_array_mut()
        .unwrap()
        .push(json!({"source": 1, "sampler": 0}));
    document["samplers"] = json!([{
        "magFilter": 9729,
        "minFilter": 9987,
        "wrapS": 33071,
        "wrapT": 33071,
        "extras": {"maxMipLevel": 1}
    }]);
    document["materials"][0]["extras"] = json!({
        "lightmap": {
            "version": 1,
            "texture": 1,
            "texCoord": 1,
            "scale": 8.535,
            "encoding": "srgb8-scaled-linear"
        }
    });
    images.push(ImageData {
        pixels: vec![128; 4],
        format: ImageFormat::R8G8B8A8,
        width: 1,
        height: 1,
    });
    (document, binary, images)
}

fn imported_sampler(document: Value) -> Result<SamplerDesc> {
    let bytes = serde_json::to_vec(&document).unwrap();
    let gltf = gltf::Gltf::from_slice_without_validation(&bytes).unwrap();
    let texture = gltf.document.textures().next().unwrap();
    import_sampler(&texture.sampler(), 0)
}

#[test]
fn imports_lightmaps_and_uv1_with_role_specific_samplers() {
    let (document, binary, images) = lightmapped_asset();
    let map = import_json(document, binary, images).unwrap();
    assert_eq!(map.textures.len(), 3);
    assert!(map.textures[1].generate_mipmaps);
    assert!(map.textures[2].generate_mipmaps);

    let material = &map.materials[1];
    assert!(material.sampler.anisotropy);
    let lightmap = material.lightmap.unwrap();
    assert_eq!(lightmap.texture, 2);
    assert_eq!(lightmap.scale, 8.535);
    assert!(!lightmap.sampler.anisotropy);
    assert_eq!(lightmap.sampler.min_filter, Filter::Linear);
    assert_eq!(lightmap.sampler.mag_filter, Filter::Linear);
    assert_eq!(lightmap.sampler.mipmap_filter, Some(Filter::Linear));
    assert_eq!(lightmap.sampler.max_mip_level, Some(1));
    assert_eq!(lightmap.sampler.address_mode, AddressMode::ClampToEdge);

    assert_eq!(map.meshes[0].vertices[1].tex_coord, [1.0, 0.0]);
    assert_eq!(
        map.meshes[0].lightmap_tex_coords.as_deref(),
        Some(LIGHTMAP_UV.as_slice())
    );
}

#[test]
fn unlit_primitives_ignore_optional_uv1_data() {
    let (mut document, binary, images) = lightmapped_asset();
    document["materials"][0]["extras"] = json!({"unrelated": true});
    let map = import_json(document, binary, images).unwrap();
    assert!(map.materials[1].lightmap.is_none());
    assert!(map.meshes[0].lightmap_tex_coords.is_none());
    assert_eq!(map.textures.len(), 2);
}

#[test]
fn rejects_invalid_lightmap_metadata() {
    let cases: [fn(&mut Value); 7] = [
        |document| document["materials"][0]["extras"]["lightmap"]["version"] = json!(2),
        |document| document["materials"][0]["extras"]["lightmap"]["encoding"] = json!("linear"),
        |document| document["materials"][0]["extras"]["lightmap"]["texCoord"] = json!(0),
        |document| document["materials"][0]["extras"]["lightmap"]["scale"] = json!(0),
        |document| document["materials"][0]["extras"]["lightmap"]["scale"] = json!("8.535"),
        |document| document["materials"][0]["extras"]["lightmap"]["texture"] = json!(99),
        |document| document["materials"][0]["extras"]["lightmap"] = json!(null),
    ];
    for mutate in cases {
        let (mut document, binary, images) = lightmapped_asset();
        mutate(&mut document);
        assert!(matches!(
            import_json(document, binary, images),
            Err(ImportError::InvalidLightmap { material: 0, .. })
        ));
    }
}

#[test]
fn rejects_missing_and_invalid_lightmap_uv1() {
    let (mut document, binary, images) = lightmapped_asset();
    document["meshes"][0]["primitives"][0]["attributes"]
        .as_object_mut()
        .unwrap()
        .remove("TEXCOORD_1");
    assert!(matches!(
        import_json(document, binary, images),
        Err(ImportError::MissingLightmapTexCoords { .. })
    ));

    let (mut document, binary, images) = lightmapped_asset();
    document["accessors"][3]["count"] = json!(2);
    assert!(matches!(
        import_json(document, binary, images),
        Err(ImportError::TexCoordCount {
            actual: 2,
            expected: 3,
            ..
        })
    ));

    let (document, mut binary, images) = lightmapped_asset();
    let offset = binary.len() - 24;
    binary[offset..offset + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(matches!(
        import_json(document, binary, images),
        Err(ImportError::NonFiniteTexCoords { .. })
    ));
}

#[test]
fn rejects_a_noncanonical_lightmap_sampler() {
    let (mut document, binary, images) = lightmapped_asset();
    document["samplers"][0]["wrapS"] = json!(10497);
    document["samplers"][0]["wrapT"] = json!(10497);
    assert!(matches!(
        import_json(document, binary, images),
        Err(ImportError::SamplerMode { texture: 1, .. })
    ));
}

#[test]
fn generates_indices_for_an_unindexed_primitive() {
    let (mut document, binary) = base_asset();
    document["meshes"][0]["primitives"][0]
        .as_object_mut()
        .unwrap()
        .remove("indices");
    let map = import_json(document, binary, Vec::new()).unwrap();
    assert_eq!(map.meshes[0].indices, vec![0, 1, 2]);
}

#[test]
fn rejects_unsupported_primitives_and_required_extensions() {
    let (mut document, binary) = base_asset();
    document["meshes"][0]["primitives"][0]["mode"] = json!(0);
    assert!(matches!(
        import_json(document, binary.clone(), Vec::new()),
        Err(ImportError::PrimitiveMode {
            mode: Mode::Points,
            ..
        })
    ));

    let (mut document, _) = base_asset();
    document["extensionsRequired"] = json!(["TEST_required_extension"]);
    assert!(matches!(
        import_json(document, binary, Vec::new()),
        Err(ImportError::RequiredExtension(name)) if name == "TEST_required_extension"
    ));
}

#[test]
fn rejects_invalid_position_and_index_data() {
    let (document, mut binary) = base_asset();
    binary[0..4].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(matches!(
        import_json(document, binary, Vec::new()),
        Err(ImportError::NonFinitePositions { .. })
    ));

    let (mut document, binary) = base_asset();
    document["accessors"][1]["count"] = json!(2);
    assert!(matches!(
        import_json(document, binary.clone(), Vec::new()),
        Err(ImportError::InvalidIndexCount { count: 2, .. })
    ));

    let (mut document, binary) = base_asset();
    document["bufferViews"][1]["byteLength"] = json!(2);
    assert!(matches!(
        import_json(document, binary, Vec::new()),
        Err(ImportError::UnreadableIndices { .. })
    ));

    let (document, mut binary) = base_asset();
    binary[36..38].copy_from_slice(&3_u16.to_le_bytes());
    assert!(matches!(
        import_json(document, binary, Vec::new()),
        Err(ImportError::IndexOutOfBounds {
            index: 3,
            vertex_count: 3,
            ..
        })
    ));
}

#[test]
fn rejects_unsupported_materials_and_texture_interfaces() {
    let (mut document, binary) = base_asset();
    document["materials"] = json!([{"alphaMode": "MASK"}]);
    document["meshes"][0]["primitives"][0]["material"] = json!(0);
    assert!(matches!(
        import_json(document, binary, Vec::new()),
        Err(ImportError::AlphaMode {
            mode: gltf::material::AlphaMode::Mask,
            ..
        })
    ));

    let (document, binary, images) = textured_asset();
    assert!(matches!(
        import_json(document, binary, images),
        Err(ImportError::MissingTexCoords { .. })
    ));

    let (mut document, binary, images) = textured_asset();
    document["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["texCoord"] = json!(1);
    assert!(matches!(
        import_json(document, binary, images),
        Err(ImportError::TexCoordSet { set: 1, .. })
    ));
}

#[test]
fn rejects_unsupported_sampler_and_image_formats() {
    let (mut document, binary, images) = textured_asset();
    document["samplers"][0]["wrapS"] = json!(33648);
    assert!(matches!(
        import_json(document, binary, images),
        Err(ImportError::SamplerMode { .. })
    ));

    let (document, binary, mut images) = textured_asset();
    images[0].format = ImageFormat::R16;
    images[0].pixels = vec![0; 2];
    assert!(matches!(
        import_json(document, binary, images),
        Err(ImportError::ImageFormat {
            texture: 0,
            format: ImageFormat::R16,
        })
    ));
}

#[test]
fn imports_every_minification_filter_mode() {
    let (document, _, _) = textured_asset();
    let sampler = imported_sampler(document).unwrap();
    assert_eq!(sampler.min_filter, Filter::Linear);
    assert_eq!(sampler.mipmap_filter, None);
    assert_eq!(sampler.max_mip_level, None);

    let (mut document, _, _) = textured_asset();
    document["samplers"][0]["minFilter"] = json!(9987);
    document["samplers"][0]["extras"] = json!({"maxMipLevel": 1});
    let sampler = imported_sampler(document).unwrap();
    assert_eq!(sampler.mipmap_filter, Some(Filter::Linear));
    assert_eq!(sampler.max_mip_level, Some(1));

    let cases = [
        (9728, Filter::Nearest, None),
        (9729, Filter::Linear, None),
        (9984, Filter::Nearest, Some(Filter::Nearest)),
        (9985, Filter::Linear, Some(Filter::Nearest)),
        (9986, Filter::Nearest, Some(Filter::Linear)),
        (9987, Filter::Linear, Some(Filter::Linear)),
    ];
    for (value, min_filter, mipmap_filter) in cases {
        let (mut document, _, _) = textured_asset();
        document["samplers"][0]["minFilter"] = json!(value);
        let sampler = imported_sampler(document).unwrap();
        assert_eq!(sampler.min_filter, min_filter, "minFilter {value}");
        assert_eq!(sampler.mipmap_filter, mipmap_filter, "minFilter {value}");
    }
}

#[test]
fn ignores_unrelated_sampler_extras() {
    for extras in [
        json!(null),
        json!("note"),
        json!(42),
        json!([]),
        json!({"unrelated": true}),
    ] {
        let (mut document, _, _) = textured_asset();
        document["samplers"][0]["extras"] = extras;
        let sampler = imported_sampler(document).unwrap();
        assert_eq!(sampler.max_mip_level, None);
    }

    let (mut document, _, _) = textured_asset();
    document["samplers"][0]["extras"] = json!({"maxMipLevel": 0});
    let sampler = imported_sampler(document).unwrap();
    assert_eq!(sampler.max_mip_level, Some(0));
}

#[test]
fn rejects_invalid_sampler_mip_level_caps() {
    for extras in [
        json!({"maxMipLevel": -1}),
        json!({"maxMipLevel": 1.5}),
        json!({"maxMipLevel": "1"}),
        json!({"maxMipLevel": 4294967296u64}),
    ] {
        let (mut document, _, _) = textured_asset();
        document["samplers"][0]["extras"] = extras;
        assert!(matches!(
            imported_sampler(document),
            Err(ImportError::SamplerMode { texture: 0, .. })
        ));
    }
}

#[test]
fn imports_only_used_textures_and_preserves_filter_modes() {
    let (mut document, _, mut images) = textured_asset();
    document["images"] = json!([{"uri": "unused.png"}, {"uri": "used.png"}]);
    document["textures"] = json!([
        {"source": 0, "sampler": 0},
        {"source": 1, "sampler": 1}
    ]);
    document["samplers"] = json!([
        {"minFilter": 9987, "wrapS": 33648},
        {"minFilter": 9729, "magFilter": 9728}
    ]);
    document["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"] = json!(1);
    images[0].format = ImageFormat::R16;
    images[0].pixels = vec![0; 2];
    images.push(ImageData {
        pixels: vec![255; 4],
        format: ImageFormat::R8G8B8A8,
        width: 1,
        height: 1,
    });

    let bytes = serde_json::to_vec(&document).unwrap();
    let gltf = gltf::Gltf::from_slice_without_validation(&bytes).unwrap();
    let used = base_color_texture_usage(&gltf.document);
    assert_eq!(used, vec![false, true]);
    let (textures, samplers, indices) = import_textures(&gltf.document, &images, &used).unwrap();
    assert_eq!(textures.len(), 2);
    assert_eq!(indices, vec![0, 1]);
    assert_eq!(samplers[1].min_filter, Filter::Linear);
    assert_eq!(samplers[1].mag_filter, Filter::Nearest);
    assert_eq!(samplers[1].mipmap_filter, None);
    assert!(!textures[1].generate_mipmaps);
}

#[test]
fn rejects_invalid_factors_and_unsupported_static_features() {
    let (mut document, binary) = base_asset();
    document["materials"] = json!([{
        "pbrMetallicRoughness": {"baseColorFactor": [1.5, 1.0, 1.0, 1.0]}
    }]);
    document["meshes"][0]["primitives"][0]["material"] = json!(0);
    assert!(matches!(
        import_json(document, binary, Vec::new()),
        Err(ImportError::BaseColorFactor { .. })
    ));

    let (mut document, binary) = base_asset();
    document["meshes"][0]["primitives"][0]["attributes"]["COLOR_0"] = json!(1);
    assert!(matches!(
        import_json(document, binary, Vec::new()),
        Err(ImportError::VertexColors { .. })
    ));

    let (mut document, binary) = base_asset();
    document["meshes"][0]["primitives"][0]["targets"] = json!([{"POSITION": 0}]);
    assert!(matches!(
        import_json(document, binary, Vec::new()),
        Err(ImportError::MorphTargets { .. })
    ));

    let (mut document, binary) = base_asset();
    document["skins"] = json!([{"joints": []}]);
    document["nodes"][0]["skin"] = json!(0);
    assert!(matches!(
        import_json(document, binary, Vec::new()),
        Err(ImportError::SkinnedNode { .. })
    ));
}

#[test]
fn rejects_invalid_image_buffer_lengths() {
    let image = ImageData {
        pixels: vec![0; 3],
        format: ImageFormat::R8G8B8A8,
        width: 1,
        height: 1,
    };
    assert!(matches!(
        convert_image(&image, 0, false),
        Err(ImportError::ImageData { texture: 0 })
    ));
}
