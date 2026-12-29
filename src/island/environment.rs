//! Island vegetation (trees, bushes and rocks modelled in Blender, CC0) scattered over
//! the donor terrain with `assets/models/trees.glb` and the Poly Haven foliage textures.

use bevy::{
    gltf::{Gltf, GltfMesh},
    prelude::*,
};
use noise::{NoiseFn, Perlin};

use crate::island::smoothstep;
use crate::island::terrain::{HALF, Heightmap, hash2};
#[cfg(target_arch = "wasm32")]
use crate::island::terrain_material::{
    bevy_image_to_rgba, build_texture_from_rgba, cutout_texture_from_rgba, load_cpu_image,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::island::terrain_material::{card_texture, texture};
use crate::island::water::WaterSim;
use crate::island::{CITY_ELEV, is_built_up};

pub struct IslandEnvPlugin;

impl Plugin for IslandEnvPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_vegetation)
            .add_systems(Update, spawn_vegetation);
    }
}

/// Any vegetation or rock instance; cleared where roads are built.
#[derive(Component)]
pub struct Tree;

const PBR_SETS: [&str; 4] = [
    "trees/fir_tree_01:bark",
    "trees/pine_tree_01:bark",
    "trees/tree_small_02:branch",
    "aerial_rocks_02:",
];
const CARD_NAMES: [&str; 3] = ["spruce", "pine", "broadleaf"];

/// Models made in Blender by tools/blender/trees_generate.py.
#[derive(Resource)]
struct VegetationAssets {
    gltf: Handle<Gltf>,
    spawned: bool,
    #[cfg(target_arch = "wasm32")]
    pbr_handles: Vec<[Handle<Image>; 3]>,
    #[cfg(target_arch = "wasm32")]
    card_handles: Vec<Handle<Image>>,
}

fn load_vegetation(mut commands: Commands, asset_server: Res<AssetServer>) {
    #[cfg(target_arch = "wasm32")]
    let pbr_handles: Vec<[Handle<Image>; 3]> = PBR_SETS
        .iter()
        .map(|entry| {
            let (set, part) = entry.split_once(':').unwrap();
            let path = |m: &str| {
                if part.is_empty() {
                    format!("textures/{set}/{m}.jpg")
                } else {
                    format!("textures/{set}/{part}_{m}.jpg")
                }
            };
            [
                load_cpu_image(&asset_server, path("diff")),
                load_cpu_image(&asset_server, path("nor_gl")),
                load_cpu_image(&asset_server, path("arm")),
            ]
        })
        .collect();
    #[cfg(target_arch = "wasm32")]
    let card_handles: Vec<Handle<Image>> = CARD_NAMES
        .iter()
        .map(|c| load_cpu_image(&asset_server, format!("textures/trees/cards/{c}.png")))
        .collect();

    commands.insert_resource(VegetationAssets {
        gltf: asset_server.load("models/trees.glb"),
        spawned: false,
        #[cfg(target_arch = "wasm32")]
        pbr_handles,
        #[cfg(target_arch = "wasm32")]
        card_handles,
    });
}

/// One plant: its meshes (bark and leaves, or a single rock) with their materials.
type Model = Vec<(Handle<Mesh>, Handle<StandardMaterial>)>;

/// Bark, foliage and rock materials from the CC0 Poly Haven textures (see textures/CREDITS.md).
struct VegetationMaterials {
    spruce_bark: Handle<StandardMaterial>,
    spruce_leaves: Handle<StandardMaterial>,
    pine_bark: Handle<StandardMaterial>,
    pine_leaves: Handle<StandardMaterial>,
    oak_bark: Handle<StandardMaterial>,
    oak_leaves: Handle<StandardMaterial>,
    birch_bark: Handle<StandardMaterial>,
    birch_leaves: Handle<StandardMaterial>,
    rock: Handle<StandardMaterial>,
}

/// Alpha cutoff of the foliage cards; their mips are built for the same value.
const LEAF_CUTOFF: f32 = 0.5;

impl VegetationMaterials {
    #[cfg(not(target_arch = "wasm32"))]
    fn load(images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>) -> Self {
        let started = crate::util::Instant::now();
        let (pbr, card_images) = std::thread::scope(|s| {
            let pbr: Vec<_> = PBR_SETS
                .iter()
                .map(|entry| {
                    s.spawn(move || {
                        let (set, part) = entry.split_once(':').unwrap();
                        let map = |m: &str| {
                            if part.is_empty() {
                                m.to_string()
                            } else {
                                format!("{part}_{m}")
                            }
                        };
                        [
                            texture(set, &map("diff"), 1024, true),
                            texture(set, &map("nor_gl"), 512, false),
                            texture(set, &map("arm"), 512, false),
                        ]
                    })
                })
                .collect();
            let cards: Vec<_> = CARD_NAMES
                .iter()
                .map(|c| s.spawn(move || card_texture(c, LEAF_CUTOFF)))
                .collect();
            (
                pbr.into_iter()
                    .map(|h| h.join().unwrap())
                    .collect::<Vec<_>>(),
                cards
                    .into_iter()
                    .map(|h| h.join().unwrap())
                    .collect::<Vec<_>>(),
            )
        });
        Self::from_images(images, materials, pbr, card_images, started)
    }

    #[cfg(target_arch = "wasm32")]
    fn load_wasm(
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
        pbr_rgba: Vec<[image::RgbaImage; 3]>,
        card_rgba: Vec<image::RgbaImage>,
    ) -> Self {
        let started = crate::util::Instant::now();
        let pbr: Vec<[Image; 3]> = pbr_rgba
            .into_iter()
            .map(|[d, n, a]| {
                [
                    build_texture_from_rgba(&[d], 512, true, false),
                    build_texture_from_rgba(&[n], 256, false, false),
                    build_texture_from_rgba(&[a], 256, false, false),
                ]
            })
            .collect();
        let card_images: Vec<Image> = card_rgba
            .into_iter()
            .map(|img| cutout_texture_from_rgba(img, LEAF_CUTOFF))
            .collect();
        Self::from_images(images, materials, pbr, card_images, started)
    }

    fn from_images(
        images: &mut Assets<Image>,
        materials: &mut Assets<StandardMaterial>,
        pbr: Vec<[Image; 3]>,
        card_images: Vec<Image>,
        started: crate::util::Instant,
    ) -> Self {
        let pbr: Vec<[Handle<Image>; 3]> = pbr
            .into_iter()
            .map(|maps| maps.map(|i| images.add(i)))
            .collect();
        let cards: Vec<Handle<Image>> = card_images.into_iter().map(|i| images.add(i)).collect();

        let mut surface = |maps: &[Handle<Image>; 3], tint: Color| {
            materials.add(StandardMaterial {
                base_color: tint,
                base_color_texture: Some(maps[0].clone()),
                normal_map_texture: Some(maps[1].clone()),
                metallic_roughness_texture: Some(maps[2].clone()),
                occlusion_texture: Some(maps[2].clone()),
                perceptual_roughness: 1.0,
                metallic: 1.0,
                ..default()
            })
        };
        let spruce_bark = surface(&pbr[0], Color::WHITE);
        let pine_bark = surface(&pbr[1], Color::WHITE);
        let oak_bark = surface(&pbr[2], Color::WHITE);
        // No birch bark in the library: lighten the broadleaf bark towards birch white.
        let birch_bark = surface(&pbr[2], Color::linear_rgb(2.6, 2.6, 2.5));
        let rock = surface(&pbr[3], Color::WHITE);

        // Foliage cards: alpha-tested, drawn from both sides but lit with the normals from
        // Blender, which point away from the crown (no back-face flipping), so the canopy
        // shades as one volume; some light passes through the leaves.
        let mut leaves = |card: &Handle<Image>, tint: Color| {
            materials.add(StandardMaterial {
                base_color: tint,
                base_color_texture: Some(card.clone()),
                alpha_mode: AlphaMode::Mask(LEAF_CUTOFF),
                cull_mode: None,
                double_sided: false,
                perceptual_roughness: 0.75,
                reflectance: 0.3,
                diffuse_transmission: 0.3,
                ..default()
            })
        };
        let spruce_leaves = leaves(&cards[0], Color::WHITE);
        let pine_leaves = leaves(&cards[1], Color::WHITE);
        let oak_leaves = leaves(&cards[2], Color::WHITE);
        let birch_leaves = leaves(&cards[2], Color::linear_rgb(1.15, 1.25, 0.85));
        info!("vegetation textures: {} ms", started.elapsed().as_millis());
        Self {
            spruce_bark,
            spruce_leaves,
            pine_bark,
            pine_leaves,
            oak_bark,
            oak_leaves,
            birch_bark,
            birch_leaves,
            rock,
        }
    }
}

/// Scatters the vegetation once the glTF file has loaded.
#[allow(clippy::too_many_arguments)]
fn spawn_vegetation(
    mut commands: Commands,
    mut assets: ResMut<VegetationAssets>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    heightmap: Res<Heightmap>,
    water: Res<WaterSim>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if assets.spawned {
        return;
    }
    let Some(gltf) = gltfs.get(&assets.gltf) else {
        return;
    };
    let mesh = |name: &str| -> Option<Handle<Mesh>> {
        let handle = gltf.named_meshes.get(name)?;
        Some(gltf_meshes.get(handle)?.primitives.first()?.mesh.clone())
    };
    let names = [
        "Spruce_A_Bark",
        "Spruce_A_Leaves",
        "Spruce_B_Bark",
        "Spruce_B_Leaves",
        "Pine_A_Bark",
        "Pine_A_Leaves",
        "Pine_B_Bark",
        "Pine_B_Leaves",
        "Oak_A_Bark",
        "Oak_A_Leaves",
        "Oak_B_Bark",
        "Oak_B_Leaves",
        "Birch_A_Bark",
        "Birch_A_Leaves",
        "Bush_A_Bark",
        "Bush_A_Leaves",
        "Rock_A",
        "Rock_B",
    ];
    let mut found = Vec::new();
    for name in names {
        match mesh(name) {
            Some(m) => found.push(m),
            None => {
                error!("trees.glb has no mesh {name}; re-run tools/blender/trees_generate.py");
                assets.spawned = true;
                return;
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    let (pbr_rgba, card_rgba) = {
        let all_ready = assets
            .pbr_handles
            .iter()
            .flat_map(|arr| arr.iter())
            .chain(assets.card_handles.iter())
            .all(|h| images.contains(h));
        if !all_ready {
            return;
        }
        let pbr: Option<Vec<[image::RgbaImage; 3]>> = assets
            .pbr_handles
            .iter()
            .map(|[d, n, a]| {
                Some([
                    images.get(d).and_then(bevy_image_to_rgba)?,
                    images.get(n).and_then(bevy_image_to_rgba)?,
                    images.get(a).and_then(bevy_image_to_rgba)?,
                ])
            })
            .collect();
        let cards: Option<Vec<image::RgbaImage>> = assets
            .card_handles
            .iter()
            .map(|h| images.get(h).and_then(bevy_image_to_rgba))
            .collect();
        match (pbr, cards) {
            (Some(p), Some(c)) => (p, c),
            _ => return,
        }
    };
    assets.spawned = true;
    #[cfg(target_arch = "wasm32")]
    {
        assets.pbr_handles.clear();
        assets.card_handles.clear();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let m = VegetationMaterials::load(&mut images, &mut materials);
    #[cfg(target_arch = "wasm32")]
    let m = VegetationMaterials::load_wasm(&mut images, &mut materials, pbr_rgba, card_rgba);
    let tree =
        |i: usize, bark: &Handle<StandardMaterial>, leaves: &Handle<StandardMaterial>| -> Model {
            vec![
                (found[i].clone(), bark.clone()),
                (found[i + 1].clone(), leaves.clone()),
            ]
        };
    let spruce_a = tree(0, &m.spruce_bark, &m.spruce_leaves);
    let spruce_b = tree(2, &m.spruce_bark, &m.spruce_leaves);
    let pine_a = tree(4, &m.pine_bark, &m.pine_leaves);
    let pine_b = tree(6, &m.pine_bark, &m.pine_leaves);
    let oak_a = tree(8, &m.oak_bark, &m.oak_leaves);
    let oak_b = tree(10, &m.oak_bark, &m.oak_leaves);
    let birch = tree(12, &m.birch_bark, &m.birch_leaves);
    let bush = tree(14, &m.oak_bark, &m.oak_leaves);
    let rock_a: Model = vec![(found[16].clone(), m.rock.clone())];
    let rock_b: Model = vec![(found[17].clone(), m.rock.clone())];

    let forest = Perlin::new(42);
    let mut spawn = |model: &Model, p: Vec2, y: f32, yaw: f32, scale: Vec3| {
        commands
            .spawn((
                Tree,
                Transform::from_xyz(p.x, y - CITY_ELEV, p.y)
                    .with_rotation(Quat::from_rotation_y(yaw))
                    .with_scale(scale),
                Visibility::default(),
            ))
            .with_children(|parent| {
                for (mesh, material) in model {
                    parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
                }
            });
    };

    // Jittered grid scatter, density driven by a forest noise mask.
    let spacing = 9.5;
    let n = (HALF * 2.0 / spacing) as u32;
    let mut count = 0;
    for gz in 0..n {
        for gx in 0..n {
            let jx = hash2(gx, gz * 3 + 1);
            let jz = hash2(gx * 7 + 3, gz);
            let p = Vec2::new(
                -HALF + (gx as f32 + jx) * spacing,
                -HALF + (gz as f32 + jz) * spacing,
            );
            if !Heightmap::in_bounds(p, 8.0) || is_built_up(p) {
                continue;
            }
            let h = heightmap.height_at(p);
            if h < 1.2 {
                continue;
            }
            // Keep a strip of open bank along the river and the sea.
            if [
                Vec2::ZERO,
                Vec2::X * 7.0,
                -Vec2::X * 7.0,
                Vec2::Y * 7.0,
                -Vec2::Y * 7.0,
            ]
            .iter()
            .any(|o| water.depth_at(p + *o) > 0.05)
            {
                continue;
            }
            let dx =
                heightmap.height_at(p + Vec2::X * 2.0) - heightmap.height_at(p - Vec2::X * 2.0);
            let dz =
                heightmap.height_at(p + Vec2::Y * 2.0) - heightmap.height_at(p - Vec2::Y * 2.0);
            let slope = (dx * dx + dz * dz).sqrt() / 4.0;
            let yaw = hash2(gx + 3, gz + 5) * std::f32::consts::TAU;
            let pick = hash2(gx + 101, gz + 37);
            let size = hash2(gx + 7, gz + 77);

            // Bare rock: steep faces and high mountains get boulders instead of trees.
            if slope > 0.55 || h > 52.0 {
                if hash2(gx * 5 + 2, gz * 3 + 9) < 0.12 {
                    let rock = if pick < 0.5 { &rock_a } else { &rock_b };
                    let s = 0.8 + size * 1.4;
                    spawn(
                        rock,
                        p,
                        h - 0.3 * s,
                        yaw,
                        Vec3::new(s, s * (0.7 + pick * 0.5), s),
                    );
                    count += 1;
                }
                continue;
            }

            let mask = forest.get([p.x as f64 * 0.006, p.y as f64 * 0.006]) as f32;
            let density = smoothstep(0.05, 0.45, mask) * 0.9 + 0.025;
            let roll = hash2(gx * 13 + 5, gz * 17 + 11);
            if roll > density {
                // Open meadow: an occasional bush or stone, more of them at forest edges.
                let edge = smoothstep(-0.15, 0.1, mask) * 0.12 + 0.02;
                if roll - density < edge {
                    if pick < 0.8 {
                        let s = 0.7 + size * 0.8;
                        spawn(&bush, p, h - 0.1, yaw, Vec3::splat(s));
                    } else {
                        let s = 0.5 + size * 0.7;
                        spawn(&rock_a, p, h - 0.25 * s, yaw, Vec3::splat(s));
                    }
                    count += 1;
                }
                continue;
            }

            // Spruce takes over with altitude; the valley has oak, birch and pine.
            let high = smoothstep(8.0, 26.0, h - CITY_ELEV);
            let model = if pick < 0.2 + high * 0.75 {
                if size < 0.5 { &spruce_a } else { &spruce_b }
            } else {
                let q = hash2(gx + 59, gz + 23);
                if q < 0.4 {
                    if size < 0.5 { &oak_a } else { &oak_b }
                } else if q < 0.7 {
                    &birch
                } else if size < 0.5 {
                    &pine_a
                } else {
                    &pine_b
                }
            };
            let s = 0.75 + size * 0.5;
            spawn(model, p, h - 0.2, yaw, Vec3::splat(s));
            count += 1;
        }
    }
    info!("vegetation: {count} instances");
}
