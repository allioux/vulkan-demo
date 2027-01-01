use std::path::Path;

use engine::{
    AddressMode, Filter, MeshData, SamplerDesc, TextureData, TextureFormat, Transform, Vertex,
};
use gltf::{
    Document, buffer,
    image::{Data as ImageData, Format as ImageFormat},
    mesh::{Mode, Primitive, Semantic},
    scene::Node,
    texture::{MagFilter, MinFilter, Sampler, WrappingMode},
};
use image::{DynamicImage, ImageBuffer};
use nalgebra_glm::{Mat4, vec3};

use crate::collision::Triangle;

#[derive(Debug)]
pub(crate) struct MapData {
    pub(crate) meshes: Vec<MeshData>,
    pub(crate) textures: Vec<TextureData>,
    pub(crate) materials: Vec<MapMaterial>,
    pub(crate) instances: Vec<MapInstance>,
    pub(crate) sounds: Vec<MapSound>,
    /// Solid triangles in world space.
    pub(crate) collision: Vec<Triangle>,
}

/// A looping sound placed in the map.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MapSound {
    pub(crate) name: String,
    pub(crate) position: [f32; 3],
    /// Distances at which the sound is loudest and silent. `None` plays it everywhere.
    pub(crate) range: Option<(f32, f32)>,
}

/// Custom node properties that place a sound. Other properties are ignored.
#[derive(serde::Deserialize)]
struct SoundProperties {
    sound: Option<String>,
    sound_range: Option<[f32; 2]>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct MapLightmap {
    pub(crate) texture: usize,
    pub(crate) sampler: SamplerDesc,
    pub(crate) scale: f32,
}

#[derive(Clone, Copy, Debug)]
struct LightmapMetadata {
    texture: usize,
    scale: f32,
}

#[derive(serde::Deserialize)]
struct LightmapProperties {
    version: u32,
    texture: usize,
    #[serde(rename = "texCoord")]
    tex_coord: u32,
    scale: f32,
    encoding: String,
}

#[derive(Debug)]
pub(crate) struct MapMaterial {
    pub(crate) base_color_factor: [f32; 4],
    pub(crate) base_color_texture: usize,
    pub(crate) sampler: SamplerDesc,
    pub(crate) lightmap: Option<MapLightmap>,
}

#[derive(Debug)]
pub(crate) struct MapInstance {
    pub(crate) mesh: usize,
    pub(crate) material: usize,
    pub(crate) transform: Transform,
}

#[derive(Default)]
struct SceneContents {
    instances: Vec<MapInstance>,
    solids: Vec<MapInstance>,
    sounds: Vec<MapSound>,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ImportError {
    #[error("Failed to import glTF data: {0}")]
    Gltf(#[from] gltf::Error),
    #[error("The glTF asset has no scene to import")]
    NoScene,
    #[error("Unsupported required glTF extension: {0}")]
    RequiredExtension(String),
    #[error("Primitive {primitive} in mesh {mesh} uses unsupported mode {mode:?}")]
    PrimitiveMode {
        mesh: usize,
        primitive: usize,
        mode: Mode,
    },
    #[error("Primitive {primitive} in mesh {mesh} uses unsupported COLOR_0 data")]
    VertexColors { mesh: usize, primitive: usize },
    #[error("Primitive {primitive} in mesh {mesh} uses unsupported morph targets")]
    MorphTargets { mesh: usize, primitive: usize },
    #[error("Primitive {primitive} in mesh {mesh} has no POSITION accessor")]
    MissingPositions { mesh: usize, primitive: usize },
    #[error("Primitive {primitive} in mesh {mesh} has no positions")]
    EmptyPositions { mesh: usize, primitive: usize },
    #[error("Primitive {primitive} in mesh {mesh} has too many vertices")]
    TooManyVertices { mesh: usize, primitive: usize },
    #[error("Primitive {primitive} in mesh {mesh} has non-finite positions")]
    NonFinitePositions { mesh: usize, primitive: usize },
    #[error("Textured primitive {primitive} in mesh {mesh} has no TEXCOORD_0 accessor")]
    MissingTexCoords { mesh: usize, primitive: usize },
    #[error("Lightmapped primitive {primitive} in mesh {mesh} has no TEXCOORD_1 accessor")]
    MissingLightmapTexCoords { mesh: usize, primitive: usize },
    #[error(
        "Primitive {primitive} in mesh {mesh} has {actual} texture coordinates for {expected} positions"
    )]
    TexCoordCount {
        mesh: usize,
        primitive: usize,
        actual: usize,
        expected: usize,
    },
    #[error("Primitive {primitive} in mesh {mesh} has non-finite texture coordinates")]
    NonFiniteTexCoords { mesh: usize, primitive: usize },
    #[error("Primitive {primitive} in mesh {mesh} has an unreadable index accessor")]
    UnreadableIndices { mesh: usize, primitive: usize },
    #[error("Primitive {primitive} in mesh {mesh} has invalid triangle index count {count}")]
    InvalidIndexCount {
        mesh: usize,
        primitive: usize,
        count: usize,
    },
    #[error(
        "Primitive {primitive} in mesh {mesh} has index {index} outside {vertex_count} vertices"
    )]
    IndexOutOfBounds {
        mesh: usize,
        primitive: usize,
        index: u32,
        vertex_count: u32,
    },
    #[error("Material {material} uses unsupported alpha mode {mode:?}")]
    AlphaMode {
        material: usize,
        mode: gltf::material::AlphaMode,
    },
    #[error("Material {material} has an invalid base-color factor")]
    BaseColorFactor { material: usize },
    #[error("Material {material} has invalid lightmap metadata: {reason}")]
    InvalidLightmap { material: usize, reason: String },
    #[error("Material {material} uses TEXCOORD_{set}; only set zero is supported")]
    TexCoordSet { material: usize, set: u32 },
    #[error("Texture {texture} has an unsupported sampler mode: {reason}")]
    SamplerMode { texture: usize, reason: String },
    #[error("Texture {texture} uses unsupported image format {format:?}")]
    ImageFormat { texture: usize, format: ImageFormat },
    #[error("Texture {texture} has invalid image data")]
    ImageData { texture: usize },
    #[error("Node {node} uses unsupported skinning")]
    SkinnedNode { node: usize },
    #[error("Node {node} has invalid sound properties: {reason}")]
    NodeSound { node: usize, reason: String },
    #[error("Node {node} has a non-finite transform")]
    NodeTransform { node: usize },
}

pub(crate) type Result<T> = std::result::Result<T, ImportError>;

#[derive(Clone, Copy)]
struct PrimitiveBinding {
    mesh: usize,
    material: usize,
}

pub(crate) fn load(path: &Path) -> Result<MapData> {
    let (document, buffers, images) = gltf::import(path)?;
    import_document(&document, &buffers, &images)
}

fn default_material() -> MapMaterial {
    MapMaterial {
        base_color_factor: [1.0; 4],
        base_color_texture: 0,
        sampler: SamplerDesc::default(),
        lightmap: None,
    }
}

fn white_texture() -> TextureData {
    TextureData {
        width: 1,
        height: 1,
        format: TextureFormat::Rgba8Srgb,
        pixels: vec![255; 4],
        generate_mipmaps: false,
    }
}

fn lightmap_metadata(document: &Document) -> Result<Vec<Option<LightmapMetadata>>> {
    document
        .materials()
        .enumerate()
        .map(|(index, material)| {
            let invalid = |reason: &str| ImportError::InvalidLightmap {
                material: index,
                reason: reason.to_owned(),
            };
            let Some(extras) = material.extras() else {
                return Ok(None);
            };
            let value: serde_json::Value =
                serde_json::from_str(extras.get()).map_err(|error| invalid(&error.to_string()))?;
            let Some(value) = value.get("lightmap") else {
                return Ok(None);
            };
            let properties: LightmapProperties = serde_json::from_value(value.to_owned())
                .map_err(|error| invalid(&error.to_string()))?;
            if properties.version != 1 {
                return Err(invalid("unsupported version; expected 1"));
            }
            if properties.encoding != "srgb8-scaled-linear" {
                return Err(invalid(
                    "unsupported encoding; expected srgb8-scaled-linear",
                ));
            }
            if properties.tex_coord != 1 {
                return Err(invalid("texCoord must be 1"));
            }
            if !properties.scale.is_finite() || properties.scale <= 0.0 {
                return Err(invalid("scale must be finite and positive"));
            }
            if properties.texture >= document.textures().len() {
                return Err(invalid(&format!(
                    "texture index {} is out of bounds",
                    properties.texture
                )));
            }
            Ok(Some(LightmapMetadata {
                texture: properties.texture,
                scale: properties.scale,
            }))
        })
        .collect()
}

fn import_document(
    document: &Document,
    buffers: &[buffer::Data],
    images: &[ImageData],
) -> Result<MapData> {
    if let Some(extension) = document.extensions_required().next() {
        return Err(ImportError::RequiredExtension(extension.to_owned()));
    }

    let lightmaps = lightmap_metadata(document)?;
    let mut used_textures = base_color_texture_usage(document);
    for lightmap in lightmaps.iter().flatten() {
        used_textures[lightmap.texture] = true;
    }
    let (textures, samplers, texture_indices) = import_textures(document, images, &used_textures)?;
    let materials = import_materials(document, &samplers, &texture_indices, &lightmaps)?;
    let (meshes, bindings) = import_meshes(document, buffers, &materials)?;
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next())
        .ok_or(ImportError::NoScene)?;
    let mut contents = SceneContents::default();
    let conversion = yup_to_zup();
    for node in scene.nodes() {
        visit_node(node, &conversion, &bindings, &mut contents)?;
    }
    let SceneContents {
        mut instances,
        solids,
        sounds,
    } = contents;
    // Maps without simplified collision shapes collide with what is visible.
    let solid = if solids.is_empty() {
        &instances
    } else {
        &solids
    };
    let collision = solid
        .iter()
        .flat_map(|instance| world_triangles(&meshes[instance.mesh], &instance.transform))
        .collect();
    let meshes = keep_visible(meshes, &mut instances);

    Ok(MapData {
        meshes,
        textures,
        materials,
        instances,
        sounds,
        collision,
    })
}

fn base_color_texture_usage(document: &Document) -> Vec<bool> {
    let mut used = vec![false; document.textures().len()];
    for material in document.materials() {
        if let Some(info) = material.pbr_metallic_roughness().base_color_texture() {
            used[info.texture().index()] = true;
        }
    }
    used
}

fn import_textures(
    document: &Document,
    images: &[ImageData],
    used: &[bool],
) -> Result<(Vec<TextureData>, Vec<SamplerDesc>, Vec<usize>)> {
    let mut textures = vec![white_texture()];
    let mut samplers = vec![SamplerDesc::default()];
    let mut indices = vec![0; document.textures().len()];
    for texture in document.textures() {
        if !used[texture.index()] {
            continue;
        }
        let index = texture.index();
        let imported_index = textures.len();
        let image = &images[texture.source().index()];
        let sampler = import_sampler(&texture.sampler(), index)?;
        textures.push(convert_image(
            image,
            index,
            sampler.mipmap_filter.is_some(),
        )?);
        samplers.push(sampler);
        indices[index] = imported_index;
    }
    Ok((textures, samplers, indices))
}

fn convert_image(image: &ImageData, texture: usize, generate_mipmaps: bool) -> Result<TextureData> {
    let image = match image.format {
        ImageFormat::R8 => ImageBuffer::from_raw(image.width, image.height, image.pixels.clone())
            .map(DynamicImage::ImageLuma8),
        ImageFormat::R8G8 => ImageBuffer::from_raw(image.width, image.height, image.pixels.clone())
            .map(DynamicImage::ImageLumaA8),
        ImageFormat::R8G8B8 => {
            ImageBuffer::from_raw(image.width, image.height, image.pixels.clone())
                .map(DynamicImage::ImageRgb8)
        }
        ImageFormat::R8G8B8A8 => {
            ImageBuffer::from_raw(image.width, image.height, image.pixels.clone())
                .map(DynamicImage::ImageRgba8)
        }
        format => return Err(ImportError::ImageFormat { texture, format }),
    }
    .ok_or(ImportError::ImageData { texture })?;

    let mut pixels = image.to_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel[3] = 255;
    }
    Ok(TextureData {
        width: image.width(),
        height: image.height(),
        format: TextureFormat::Rgba8Srgb,
        pixels: pixels.into_raw(),
        generate_mipmaps,
    })
}

fn import_sampler(sampler: &Sampler<'_>, texture: usize) -> Result<SamplerDesc> {
    let (min_filter, mipmap_filter) = match sampler.min_filter() {
        None | Some(MinFilter::Linear) => (Filter::Linear, None),
        Some(MinFilter::Nearest) => (Filter::Nearest, None),
        Some(MinFilter::NearestMipmapNearest) => (Filter::Nearest, Some(Filter::Nearest)),
        Some(MinFilter::LinearMipmapNearest) => (Filter::Linear, Some(Filter::Nearest)),
        Some(MinFilter::NearestMipmapLinear) => (Filter::Nearest, Some(Filter::Linear)),
        Some(MinFilter::LinearMipmapLinear) => (Filter::Linear, Some(Filter::Linear)),
    };
    let mag_filter = match sampler.mag_filter() {
        None | Some(MagFilter::Linear) => Filter::Linear,
        Some(MagFilter::Nearest) => Filter::Nearest,
    };
    if sampler.wrap_s() != sampler.wrap_t() {
        return Err(ImportError::SamplerMode {
            texture,
            reason: "wrap S and wrap T differ".to_owned(),
        });
    }
    let address_mode = match sampler.wrap_s() {
        WrappingMode::Repeat => AddressMode::Repeat,
        WrappingMode::ClampToEdge => AddressMode::ClampToEdge,
        WrappingMode::MirroredRepeat => {
            return Err(ImportError::SamplerMode {
                texture,
                reason: "mirrored repeat is not supported".to_owned(),
            });
        }
    };
    let max_mip_level = sampler_max_mip_level(sampler, texture)?;
    Ok(SamplerDesc {
        min_filter,
        mag_filter,
        address_mode,
        anisotropy: true,
        mipmap_filter,
        max_mip_level,
    })
}

fn sampler_max_mip_level(sampler: &Sampler<'_>, texture: usize) -> Result<Option<u32>> {
    let Some(extras) = sampler.extras() else {
        return Ok(None);
    };
    let value: serde_json::Value =
        serde_json::from_str(extras.get()).map_err(|error| ImportError::SamplerMode {
            texture,
            reason: format!("invalid sampler extras: {error}"),
        })?;
    let Some(value) = value.get("maxMipLevel") else {
        return Ok(None);
    };
    let invalid = || ImportError::SamplerMode {
        texture,
        reason: "maxMipLevel must be a non-negative 32-bit integer".to_owned(),
    };
    let level = match value.as_u64() {
        Some(level) => level,
        None => return Err(invalid()),
    };
    let level = match u32::try_from(level) {
        Ok(level) => level,
        Err(_) => return Err(invalid()),
    };
    Ok(Some(level))
}

fn lightmap_sampler(sampler: SamplerDesc, texture: usize) -> Result<SamplerDesc> {
    if sampler.min_filter != Filter::Linear
        || sampler.mag_filter != Filter::Linear
        || sampler.address_mode != AddressMode::ClampToEdge
        || sampler.mipmap_filter != Some(Filter::Linear)
        || sampler.max_mip_level != Some(1)
    {
        return Err(ImportError::SamplerMode {
            texture,
            reason: "lightmaps require clamped linear trilinear sampling with maxMipLevel 1"
                .to_owned(),
        });
    }
    Ok(SamplerDesc {
        anisotropy: false,
        ..sampler
    })
}

fn import_lightmap(
    metadata: LightmapMetadata,
    samplers: &[SamplerDesc],
    texture_indices: &[usize],
) -> Result<MapLightmap> {
    let texture = texture_indices[metadata.texture];
    Ok(MapLightmap {
        texture,
        sampler: lightmap_sampler(samplers[texture], metadata.texture)?,
        scale: metadata.scale,
    })
}

fn import_materials(
    document: &Document,
    samplers: &[SamplerDesc],
    texture_indices: &[usize],
    lightmaps: &[Option<LightmapMetadata>],
) -> Result<Vec<MapMaterial>> {
    let mut materials = vec![default_material()];
    for (index, material) in document.materials().enumerate() {
        if material.alpha_mode() != gltf::material::AlphaMode::Opaque {
            return Err(ImportError::AlphaMode {
                material: index,
                mode: material.alpha_mode(),
            });
        }
        let pbr = material.pbr_metallic_roughness();
        let mut base_color_factor = pbr.base_color_factor();
        if base_color_factor
            .iter()
            .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
        {
            return Err(ImportError::BaseColorFactor { material: index });
        }
        base_color_factor[3] = 1.0;

        let (base_color_texture, sampler) = match pbr.base_color_texture() {
            Some(info) => {
                if info.tex_coord() != 0 {
                    return Err(ImportError::TexCoordSet {
                        material: index,
                        set: info.tex_coord(),
                    });
                }
                let texture = texture_indices[info.texture().index()];
                (texture, samplers[texture])
            }
            None => (0, SamplerDesc::default()),
        };
        let lightmap = lightmaps[index]
            .map(|metadata| import_lightmap(metadata, samplers, texture_indices))
            .transpose()?;
        materials.push(MapMaterial {
            base_color_factor,
            base_color_texture,
            sampler,
            lightmap,
        });
    }
    Ok(materials)
}

fn import_meshes(
    document: &Document,
    buffers: &[buffer::Data],
    materials: &[MapMaterial],
) -> Result<(Vec<MeshData>, Vec<Vec<PrimitiveBinding>>)> {
    let mut meshes = Vec::new();
    let mut all_bindings = Vec::new();
    for mesh in document.meshes() {
        let mut bindings = Vec::new();
        for (primitive_index, primitive) in mesh.primitives().enumerate() {
            let material = primitive.material().index().map_or(0, |index| index + 1);
            let textured = materials[material].base_color_texture != 0;
            let lightmapped = materials[material].lightmap.is_some();
            let data = import_primitive(
                &primitive,
                buffers,
                mesh.index(),
                primitive_index,
                textured,
                lightmapped,
            )?;
            let imported_mesh = meshes.len();
            meshes.push(data);
            bindings.push(PrimitiveBinding {
                mesh: imported_mesh,
                material,
            });
        }
        all_bindings.push(bindings);
    }
    Ok((meshes, all_bindings))
}

fn validate_tex_coords(
    coordinates: &[[f32; 2]],
    expected: usize,
    mesh: usize,
    primitive: usize,
) -> Result<()> {
    if coordinates.len() != expected {
        return Err(ImportError::TexCoordCount {
            mesh,
            primitive,
            actual: coordinates.len(),
            expected,
        });
    }
    if coordinates.iter().flatten().any(|value| !value.is_finite()) {
        return Err(ImportError::NonFiniteTexCoords { mesh, primitive });
    }
    Ok(())
}

fn import_primitive(
    primitive: &Primitive<'_>,
    buffers: &[buffer::Data],
    mesh: usize,
    primitive_index: usize,
    textured: bool,
    lightmapped: bool,
) -> Result<MeshData> {
    if primitive.mode() != Mode::Triangles {
        return Err(ImportError::PrimitiveMode {
            mesh,
            primitive: primitive_index,
            mode: primitive.mode(),
        });
    }
    if primitive.get(&Semantic::Colors(0)).is_some() {
        return Err(ImportError::VertexColors {
            mesh,
            primitive: primitive_index,
        });
    }
    if primitive.morph_targets().next().is_some() {
        return Err(ImportError::MorphTargets {
            mesh,
            primitive: primitive_index,
        });
    }
    let reader =
        primitive.reader(|buffer| buffers.get(buffer.index()).map(|data| data.0.as_slice()));
    let positions: Vec<[f32; 3]> = reader
        .read_positions()
        .ok_or(ImportError::MissingPositions {
            mesh,
            primitive: primitive_index,
        })?
        .collect();
    if positions.is_empty() {
        return Err(ImportError::EmptyPositions {
            mesh,
            primitive: primitive_index,
        });
    }
    if positions.iter().flatten().any(|value| !value.is_finite()) {
        return Err(ImportError::NonFinitePositions {
            mesh,
            primitive: primitive_index,
        });
    }
    let vertex_count =
        u32::try_from(positions.len()).map_err(|_| ImportError::TooManyVertices {
            mesh,
            primitive: primitive_index,
        })?;

    let tex_coords: Vec<[f32; 2]> = match reader.read_tex_coords(0) {
        Some(reader) => reader.into_f32().collect(),
        None if textured => {
            return Err(ImportError::MissingTexCoords {
                mesh,
                primitive: primitive_index,
            });
        }
        None => vec![[0.0; 2]; positions.len()],
    };
    validate_tex_coords(&tex_coords, positions.len(), mesh, primitive_index)?;
    let lightmap_tex_coords = if lightmapped {
        let coordinates: Vec<[f32; 2]> = reader
            .read_tex_coords(1)
            .ok_or(ImportError::MissingLightmapTexCoords {
                mesh,
                primitive: primitive_index,
            })?
            .into_f32()
            .collect();
        validate_tex_coords(&coordinates, positions.len(), mesh, primitive_index)?;
        Some(coordinates)
    } else {
        None
    };

    let indices: Vec<u32> = match reader.read_indices() {
        Some(reader) => reader.into_u32().collect(),
        None if primitive.indices().is_some() => {
            return Err(ImportError::UnreadableIndices {
                mesh,
                primitive: primitive_index,
            });
        }
        None => (0..vertex_count).collect(),
    };
    if indices.is_empty() || !indices.len().is_multiple_of(3) {
        return Err(ImportError::InvalidIndexCount {
            mesh,
            primitive: primitive_index,
            count: indices.len(),
        });
    }
    if let Some(&index) = indices.iter().find(|&&index| index >= vertex_count) {
        return Err(ImportError::IndexOutOfBounds {
            mesh,
            primitive: primitive_index,
            index,
            vertex_count,
        });
    }

    let vertices = positions
        .into_iter()
        .zip(tex_coords)
        .map(|(position, tex_coord)| Vertex {
            position,
            color: [1.0; 3],
            tex_coord,
        })
        .collect();
    Ok(MeshData {
        vertices,
        lightmap_tex_coords,
        indices,
    })
}

fn node_sound(node: &Node<'_>, world: &Mat4) -> Result<Option<MapSound>> {
    let invalid = |reason: &str| ImportError::NodeSound {
        node: node.index(),
        reason: reason.to_owned(),
    };
    let Some(extras) = node.extras() else {
        return Ok(None);
    };
    let value: serde_json::Value =
        serde_json::from_str(extras.get()).map_err(|error| invalid(&error.to_string()))?;
    if value.get("sound").is_none() {
        return Ok(None);
    }
    let properties: SoundProperties =
        serde_json::from_value(value).map_err(|error| invalid(&error.to_string()))?;
    let Some(name) = properties.sound else {
        return Ok(None);
    };
    // The name becomes a file name, so it must not be able to leave the sound directory.
    let allowed = |character: char| character.is_ascii_alphanumeric() || "_-".contains(character);
    if name.is_empty() || !name.chars().all(allowed) {
        return Err(invalid(
            "the name can only use letters, digits, `_`, and `-`",
        ));
    }
    let range = properties.sound_range.map(|[near, far]| (near, far));
    if range.is_some_and(|(near, far)| !(near >= 0.0 && far > near && far.is_finite())) {
        return Err(invalid("the range must be two increasing distances"));
    }
    Ok(Some(MapSound {
        name,
        position: [world[(0, 3)], world[(1, 3)], world[(2, 3)]],
        range,
    }))
}

/// Nodes with the custom property `collision: true` are solid but invisible.
fn is_collision_shape(node: &Node<'_>) -> bool {
    node.extras().as_ref().is_some_and(|extras| {
        serde_json::from_str::<serde_json::Value>(extras.get())
            .is_ok_and(|value| value["collision"] == true)
    })
}

fn world_triangles<'a>(
    mesh: &'a MeshData,
    transform: &'a Transform,
) -> impl Iterator<Item = Triangle> + 'a {
    let model = Mat4::from_fn(|row, column| transform.model[column][row]);
    mesh.indices.as_chunks::<3>().0.iter().map(move |corners| {
        std::array::from_fn(|corner| {
            let [x, y, z] = mesh.vertices[corners[corner] as usize].position;
            (model * vec3(x, y, z).push(1.0)).xyz()
        })
    })
}

/// Drops meshes that no instance draws, so that they take no graphics memory.
fn keep_visible(meshes: Vec<MeshData>, instances: &mut [MapInstance]) -> Vec<MeshData> {
    let mut used = vec![false; meshes.len()];
    for instance in instances.iter() {
        used[instance.mesh] = true;
    }
    let mut next = 0;
    let indices: Vec<usize> = used
        .iter()
        .map(|used| {
            next += usize::from(*used);
            next.saturating_sub(1)
        })
        .collect();
    for instance in instances {
        instance.mesh = indices[instance.mesh];
    }
    meshes
        .into_iter()
        .zip(used)
        .filter_map(|(mesh, used)| used.then_some(mesh))
        .collect()
}

fn yup_to_zup() -> Mat4 {
    Mat4::new(
        1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    )
}

fn transform_from_matrix(matrix: &Mat4) -> Transform {
    Transform {
        model: std::array::from_fn(|column| std::array::from_fn(|row| matrix[(row, column)])),
    }
}

fn visit_node(
    node: Node<'_>,
    parent: &Mat4,
    bindings: &[Vec<PrimitiveBinding>],
    contents: &mut SceneContents,
) -> Result<()> {
    if node.skin().is_some() {
        return Err(ImportError::SkinnedNode { node: node.index() });
    }
    let local = node.transform().matrix();
    let local = Mat4::from_fn(|row, column| local[column][row]);
    let world = parent * local;
    if world.iter().any(|value| !value.is_finite()) {
        return Err(ImportError::NodeTransform { node: node.index() });
    }
    let transform = transform_from_matrix(&world);

    if let Some(mesh) = node.mesh() {
        let list = if is_collision_shape(&node) {
            &mut contents.solids
        } else {
            &mut contents.instances
        };
        for binding in &bindings[mesh.index()] {
            list.push(MapInstance {
                mesh: binding.mesh,
                material: binding.material,
                transform,
            });
        }
    }
    contents.sounds.extend(node_sound(&node, &world)?);
    for child in node.children() {
        visit_node(child, &world, bindings, contents)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
