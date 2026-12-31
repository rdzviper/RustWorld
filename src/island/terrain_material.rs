//! Photographic terrain material: CC0 texture sets from Poly Haven blended in a shader.
//!
//! Layers (array index): 0 grass, 1 earth, 2 rock, 3 sand, 4 snow. Each layer has an albedo,
//! a normal map (OpenGL convention) and an AO/roughness/metal map, packed into three texture
//! arrays with a full mip chain built at startup (JPEGs carry no mips, and without them distant
//! ground shimmers).
//!
//! Blend weights: sand, earth and river bed come from vertex colors written by the terrain mesh
//! (see `terrain::build_chunk_mesh`); rock and snow are decided in the shader from slope and
//! altitude.

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor,
        TextureViewDimension,
    },
    shader::ShaderRef,
};
use image::imageops::FilterType;

#[cfg(not(target_arch = "wasm32"))]
use crate::island::terrain::assets_dir;

pub type TerrainMaterial = ExtendedMaterial<StandardMaterial, TerrainExtension>;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TerrainExtension {
    #[texture(100, dimension = "2d_array")]
    #[sampler(101)]
    pub albedo: Handle<Image>,
    #[texture(102, dimension = "2d_array")]
    #[sampler(103)]
    pub normal: Handle<Image>,
    #[texture(104, dimension = "2d_array")]
    #[sampler(105)]
    pub arm: Handle<Image>,
    /// `x = 1.0` enables full-island snow cover (New Year event); `0.0` = default summer.
    #[uniform(106)]
    pub winter_params: Vec4,
}

impl MaterialExtension for TerrainExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/terrain.wesl".into()
    }
}

/// Texture sets in layer order, folders under assets/textures/.
const LAYERS: [&str; 5] = [
    "leafy_grass",
    "dirt_floor",
    "aerial_rocks_02",
    "coast_sand_01",
    "snow_02",
];

/// Loads the layer textures and returns the terrain material.
#[cfg(not(target_arch = "wasm32"))]
pub fn create(
    images: &mut Assets<Image>,
    materials: &mut Assets<TerrainMaterial>,
) -> Handle<TerrainMaterial> {
    let started = crate::util::Instant::now();
    // All maps at 1K max (albedo was 2K, normal/arm were 1K):
    // 4x less data for albedo, faster loading, minimal visual
    // impact on the GTX 1060 target hardware.
    let (albedo, normal, arm) = std::thread::scope(|s| {
        let a = s.spawn(|| build_array("diff", 1024, true));
        let n = s.spawn(|| build_array("nor_gl", 512, false));
        let r = s.spawn(|| build_array("arm", 512, false));
        (a.join().unwrap(), n.join().unwrap(), r.join().unwrap())
    });
    info!("terrain textures: {} ms", started.elapsed().as_millis());
    materials.add(TerrainMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.9,
            reflectance: 0.35,
            ..default()
        },
        extension: TerrainExtension {
            albedo: images.add(albedo),
            normal: images.add(normal),
            arm: images.add(arm),
            winter_params: Vec4::ZERO,
        },
    })
}

#[cfg(target_arch = "wasm32")]
#[derive(Resource)]
pub struct PendingTerrainTextures {
    material: Handle<TerrainMaterial>,
    diff: Vec<Handle<Image>>,
    nor: Vec<Handle<Image>>,
    arm: Vec<Handle<Image>>,
}

#[cfg(target_arch = "wasm32")]
pub fn load_cpu_image(asset_server: &AssetServer, path: String) -> Handle<Image> {
    asset_server
        .load_builder()
        .with_settings(|s: &mut bevy::image::ImageLoaderSettings| {
            s.asset_usage = RenderAssetUsages::MAIN_WORLD;
        })
        .load(path)
}

#[cfg(target_arch = "wasm32")]
pub fn bevy_image_to_rgba(img: &Image) -> Option<image::RgbaImage> {
    let w = img.texture_descriptor.size.width;
    let h = img.texture_descriptor.size.height;
    let raw = img.data.as_ref()?;
    if raw.len() == (w as usize) * (h as usize) * 4 {
        image::RgbaImage::from_raw(w, h, raw.clone())
    } else {
        None
    }
}

#[cfg(target_arch = "wasm32")]
fn placeholder_array(pixel: [u8; 4], layers: u32, srgb: bool) -> Image {
    let mut data = Vec::with_capacity(layers as usize * 4);
    for _ in 0..layers {
        data.extend_from_slice(&pixel);
    }
    let format = if srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let mut image = Image::new_uninit(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: layers,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = 1;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..default()
    });
    image
}

#[cfg(target_arch = "wasm32")]
pub fn create_wasm(
    commands: &mut Commands,
    asset_server: &AssetServer,
    images: &mut Assets<Image>,
    materials: &mut Assets<TerrainMaterial>,
) -> Handle<TerrainMaterial> {
    let layers = LAYERS.len() as u32;
    let albedo = images.add(placeholder_array([74, 108, 56, 255], layers, true));
    let normal = images.add(placeholder_array([128, 128, 255, 255], layers, false));
    let arm = images.add(placeholder_array([255, 230, 0, 255], layers, false));
    let material = materials.add(TerrainMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.9,
            reflectance: 0.35,
            ..default()
        },
        extension: TerrainExtension {
            albedo,
            normal,
            arm,
            winter_params: Vec4::ZERO,
        },
    });
    let load_layer = |map: &str| {
        LAYERS
            .iter()
            .map(|layer| load_cpu_image(asset_server, format!("textures/{layer}/{map}.jpg")))
            .collect()
    };
    commands.insert_resource(PendingTerrainTextures {
        material: material.clone(),
        diff: load_layer("diff"),
        nor: load_layer("nor_gl"),
        arm: load_layer("arm"),
    });
    material
}

#[cfg(target_arch = "wasm32")]
pub fn finalize_terrain_wasm(
    mut commands: Commands,
    pending: Res<PendingTerrainTextures>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
) {
    let all_loaded = pending
        .diff
        .iter()
        .chain(&pending.nor)
        .chain(&pending.arm)
        .all(|h| images.contains(h));
    if !all_loaded {
        return;
    }
    let started = crate::util::Instant::now();
    let collect = |handles: &[Handle<Image>]| -> Option<Vec<image::RgbaImage>> {
        handles
            .iter()
            .map(|h| images.get(h).and_then(bevy_image_to_rgba))
            .collect()
    };
    let (Some(diff), Some(nor), Some(arm)) = (
        collect(&pending.diff),
        collect(&pending.nor),
        collect(&pending.arm),
    ) else {
        return;
    };
    let albedo = build_texture_from_rgba(&diff, 1024, true, true);
    let normal = build_texture_from_rgba(&nor, 512, false, true);
    let arm_img = build_texture_from_rgba(&arm, 512, false, true);
    let albedo_h = images.add(albedo);
    let normal_h = images.add(normal);
    let arm_h = images.add(arm_img);
    if let Some(mut mat) = materials.get_mut(&pending.material) {
        mat.extension.albedo = albedo_h;
        mat.extension.normal = normal_h;
        mat.extension.arm = arm_h;
    }
    info!(
        "terrain textures (wasm): {} ms",
        started.elapsed().as_millis()
    );
    commands.remove_resource::<PendingTerrainTextures>();
}

/// One texture array: every layer's `map` resized to `size`, with mips down to 1×1.
#[cfg(not(target_arch = "wasm32"))]
fn build_array(map: &str, size: u32, srgb: bool) -> Image {
    build_texture(&LAYERS, map, size, srgb, true)
}

/// A single repeating texture with mips, e.g. `texture("asphalt_02", "diff", 1024, true)`.
#[cfg(not(target_arch = "wasm32"))]
pub fn texture(set: &str, map: &str, size: u32, srgb: bool) -> Image {
    build_texture(&[set], map, size, srgb, false)
}

/// Texture from assets/textures/<set>/<map>.jpg for each set (one array layer per set),
/// resized to `size` with a full mip chain and a repeating anisotropic sampler.
#[cfg(not(target_arch = "wasm32"))]
fn build_texture(sets: &[&str], map: &str, size: u32, srgb: bool, array: bool) -> Image {
    let imgs: Vec<image::RgbaImage> = sets
        .iter()
        .map(|layer| {
            let path = assets_dir()
                .join("textures")
                .join(layer)
                .join(format!("{map}.jpg"));
            image::open(&path)
                .unwrap_or_else(|e| panic!("Cannot load {}: {e}", path.display()))
                .to_rgba8()
        })
        .collect();
    build_texture_from_rgba(&imgs, size, srgb, array)
}

/// Builds a repeating, mipped (optionally 2D-array) texture from decoded RGBA8 images.
pub fn build_texture_from_rgba(
    imgs: &[image::RgbaImage],
    size: u32,
    srgb: bool,
    array: bool,
) -> Image {
    let mips = size.ilog2() + 1;
    let mut data = Vec::new();
    // Layer-major order: layer 0 mip 0..n, then layer 1, ...
    for img in imgs {
        let mut level = if img.width() == size && img.height() == size {
            img.clone()
        } else {
            image::imageops::resize(img, size, size, FilterType::Triangle)
        };
        for mip in 0..mips {
            if mip > 0 {
                let s = (size >> mip).max(1);
                level = image::imageops::resize(&level, s, s, FilterType::Triangle);
            }
            data.extend_from_slice(level.as_raw());
        }
    }

    let format = if srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let mut image = Image::new_uninit(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: imgs.len() as u32,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = mips;
    if array {
        image.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..default()
        });
    }
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        #[cfg(not(target_arch = "wasm32"))]
        anisotropy_clamp: 16,
        #[cfg(target_arch = "wasm32")]
        anisotropy_clamp: 8,
        ..default()
    });
    image
}

/// A foliage card from assets/textures/trees/cards/<name>.png (baked by trees_generate.py),
/// for an alpha-masked material with cutoff `cutoff`.
///
/// Two things keep cards from going wrong in the distance:
/// - colour is bled into transparent pixels, so mips don't average leaves with black;
/// - every mip's alpha is rescaled to keep the same share of pixels above the cutoff as the
///   full-size card. Plain box-filtered alpha shrinks with each mip and far trees go bald.
#[cfg(not(target_arch = "wasm32"))]
pub fn card_texture(name: &str, cutoff: f32) -> Image {
    cutout_texture(&format!("textures/trees/cards/{name}.png"), cutoff)
}

/// An RGBA texture under assets/ for an alpha-masked material, prepared like the foliage
/// cards (see [`card_texture`]).
#[cfg(not(target_arch = "wasm32"))]
pub fn cutout_texture(rel_path: &str, cutoff: f32) -> Image {
    let path = assets_dir().join(rel_path);
    let img = image::open(&path)
        .unwrap_or_else(|e| panic!("Cannot load {}: {e}", path.display()))
        .to_rgba8();
    cutout_texture_from_rgba(img, cutoff)
}

/// Prepares an already-decoded RGBA8 foliage card texture with colour bleeding and
/// coverage-preserving alpha mipmaps.
pub fn cutout_texture_from_rgba(mut img: image::RgbaImage, cutoff: f32) -> Image {
    bleed_colour(&mut img);
    let (w, h) = img.dimensions();
    let coverage = alpha_coverage(&img, 1.0, cutoff);
    let mips = w.max(h).ilog2() + 1;
    let mut data = img.as_raw().clone();
    let mut level = img;
    for mip in 1..mips {
        let (mw, mh) = ((w >> mip).max(1), (h >> mip).max(1));
        level = image::imageops::resize(&level, mw, mh, FilterType::Triangle);
        let mut out = level.clone();
        // Binary search for the alpha scale that restores the coverage.
        let (mut lo, mut hi) = (0.0f32, 4.0f32);
        for _ in 0..12 {
            let mid = (lo + hi) / 2.0;
            if alpha_coverage(&level, mid, cutoff) < coverage {
                lo = mid
            } else {
                hi = mid
            }
        }
        for p in out.pixels_mut() {
            p[3] = (p[3] as f32 * hi).min(255.0) as u8;
        }
        data.extend_from_slice(out.as_raw());
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = mips;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 4,
        ..default()
    });
    image
}

/// Share of pixels whose alpha, multiplied by `scale`, passes `cutoff`.
fn alpha_coverage(img: &image::RgbaImage, scale: f32, cutoff: f32) -> f32 {
    let limit = cutoff * 255.0;
    let passing = img.pixels().filter(|p| p[3] as f32 * scale > limit).count();
    passing as f32 / (img.width() * img.height()) as f32
}

/// Fills the colour of transparent pixels from their opaque neighbours (a few rings), and the
/// rest with the card's average colour.
fn bleed_colour(img: &mut image::RgbaImage) {
    let (w, h) = img.dimensions();
    let mut known: Vec<bool> = img.pixels().map(|p| p[3] > 8).collect();
    let (mut sum, mut n) = ([0u64; 3], 0u64);
    for (p, &k) in img.pixels().zip(&known) {
        if k {
            for c in 0..3 {
                sum[c] += p[c] as u64;
            }
            n += 1;
        }
    }
    let mean = sum.map(|s| (s / n.max(1)) as u8);
    for _ in 0..8 {
        let mut next = known.clone();
        let src = img.clone();
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                if known[i] {
                    continue;
                }
                let (mut acc, mut cnt) = ([0u32; 3], 0u32);
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    if known[(ny as u32 * w + nx as u32) as usize] {
                        let q = src.get_pixel(nx as u32, ny as u32);
                        for c in 0..3 {
                            acc[c] += q[c] as u32;
                        }
                        cnt += 1;
                    }
                }
                if cnt > 0 {
                    let p = img.get_pixel_mut(x, y);
                    for c in 0..3 {
                        if let Some(avg) = acc[c].checked_div(cnt) {
                            p[c] = avg as u8;
                        }
                    }
                    next[i] = true;
                }
            }
        }
        known = next;
    }
    for (p, &k) in img.pixels_mut().zip(&known) {
        if !k {
            p[0] = mean[0];
            p[1] = mean[1];
            p[2] = mean[2];
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_terrain_texture_sizes_within_budget() {
        // Perf-guard: terrain texture sizes must stay within budget for
        // the GTX 1060 6GB target. Check the source contains the reduced
        // sizes (albedo 1024, normal/arm 512).
        let source = include_str!("terrain_material.rs");
        assert!(
            source.contains("build_array(\"diff\", 1024"),
            "terrain albedo size increased beyond 1024 (VRAM regression)"
        );
        assert!(
            source.contains("build_array(\"nor_gl\", 512"),
            "terrain normal size increased beyond 512 (VRAM regression)"
        );
    }
}

#[cfg(test)]
mod preprocessing_tests {
    #[test]
    fn test_preprocessing_script_exists() {
        // Perf-guard: the texture preprocessing script should exist
        // for regenerating processed texture files.
        let script_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("scripts")
            .join("preprocess_textures.py");
        assert!(
            script_path.exists(),
            "preprocess_textures.py missing: {}",
            script_path.display()
        );
    }

    #[test]
    fn test_processed_dir_gitignored() {
        // Perf-guard: processed textures should be gitignored
        // (they are generated locally, not committed).
        let gitignore_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".gitignore");
        let content = std::fs::read_to_string(&gitignore_path).expect("read .gitignore");
        assert!(
            content.contains("textures_processed"),
            ".gitignore should ignore assets/textures_processed/"
        );
    }
}
