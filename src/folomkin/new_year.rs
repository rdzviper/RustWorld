//! Временный новогодний ивент: снежный покров, 3D-снежинки и периодический салют.
//!
//! Чтобы выключить ивент для всех, поменяй `NEW_YEAR_EVENT_ENABLED` на `false` и запушь.
//! Для локальной/браузерной проверки без пересборки работает URL-параметр `?ny=0` / `?ny=1`.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::NotShadowCaster;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::city::materials::emissive_rgb;
use crate::city::mesh_builder::MeshBuilder;
use crate::env::lighting::DayCycle;
use crate::island::terrain_material::TerrainMaterial;
use crate::island::{CITY_X, CITY_Z};
use crate::state::GameState;
use crate::util::color::{hex, vertex};
use crate::util::rng::Rng;

use super::storage;

/// Главный ключ временного новогоднего ивента (`false` полностью отключает снег, снежинки и салют).
pub const NEW_YEAR_EVENT_ENABLED: bool = true;

const SNOW_COUNT_DESKTOP: usize = 220;
const SNOW_COUNT_MOBILE: usize = 110;
const SNOW_HALF_XZ: f32 = 18.0;
const SNOW_HEIGHT: f32 = 18.0;

const MAX_ROCKETS: usize = 5;
const SPARKS_PER_ROCKET: usize = 28;
const FIREWORK_PALETTE: [u32; 6] = [
    0xFFD84D, // золото
    0xFF385C, // рубин
    0x2EEBFF, // бирюза
    0x4CFF7A, // изумруд
    0xD45CFF, // сирень
    0xFF7838, // коралл
];

#[derive(Resource, Clone, Copy, Debug)]
pub struct NewYearEvent {
    pub enabled: bool,
}

impl NewYearEvent {
    pub fn from_env_or_url() -> Self {
        let param = storage::query_param("ny");
        Self {
            enabled: resolve_enabled(NEW_YEAR_EVENT_ENABLED, param.as_deref()),
        }
    }
}

pub fn resolve_enabled(default_enabled: bool, override_val: Option<&str>) -> bool {
    match override_val.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("0" | "false" | "off" | "no") => false,
        Some("1" | "true" | "on" | "yes") => true,
        _ => default_enabled,
    }
}

pub fn is_enabled(event: Res<NewYearEvent>) -> bool {
    event.enabled
}

// ---------------------------------------------------------------------------
// Зимний перекрас острова и городских мешей
// ---------------------------------------------------------------------------

#[inline]
fn is_green(c: [f32; 4]) -> bool {
    c[1] > 0.03 && c[1] > c[0] * 1.35 && c[1] > c[2] * 1.35
}

/// Включает зимний снег в шейдере острова и перекрашивает зелёные газоны / верхушки деревьев.
pub fn apply_winter_world(
    mut terrain_mats: ResMut<Assets<TerrainMaterial>>,
    terrain_q: Query<&MeshMaterial3d<TerrainMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mesh_q: Query<(&Name, &Mesh3d)>,
) {
    for mat_handle in &terrain_q {
        if let Some(mut mat) = terrain_mats.get_mut(&mat_handle.0)
            && mat.extension.winter_params.x < 0.5
        {
            mat.extension.winter_params.x = 1.0;
        }
    }

    let snow_lawn_a = vertex(hex(0xDCE6F0));
    let snow_lawn_b = vertex(hex(0xEDF4FA));
    let snow_cap = vertex(hex(0xE8F0F8));

    for (name, mesh_handle) in &mesh_q {
        let n = name.as_str();
        let is_lawn = n == "LawnParterres";
        let is_foliage = n.starts_with("Trees_") || n == "PropsMatte";
        if !is_lawn && !is_foliage {
            continue;
        }
        let Some(mut mesh) = meshes.get_mut(&mesh_handle.0) else {
            continue;
        };
        let normals_y: Option<Vec<f32>> = if is_foliage {
            match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
                Some(VertexAttributeValues::Float32x3(ns)) => {
                    Some(ns.iter().map(|v| v[1]).collect())
                }
                _ => None,
            }
        } else {
            None
        };
        let Some(VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        else {
            continue;
        };

        if is_lawn {
            for c in colors.iter_mut() {
                if is_green(*c) {
                    *c = if c[1] < 0.36 { snow_lawn_a } else { snow_lawn_b };
                }
            }
        } else {
            for (i, c) in colors.iter_mut().enumerate() {
                if !is_green(*c) {
                    continue;
                }
                let ny = normals_y
                    .as_ref()
                    .and_then(|v| v.get(i).copied())
                    .unwrap_or(0.5);
                let up = ((ny - 0.15) / 0.65).clamp(0.0, 1.0);
                // Верхушки крон и кустов покрываются снегом, нижние грани остаются морозно-зелёными.
                let t = 0.16 + 0.78 * up;
                c[0] += (snow_cap[0] - c[0]) * t;
                c[1] += (snow_cap[1] - c[1]) * t;
                c[2] += (snow_cap[2] - c[2]) * t;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 3D-снежинки (картинка 6-лучевой снежинки) и салют
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct Snowflake {
    /// X/Z смещение вокруг камеры, Y в `[0, SNOW_HEIGHT)` над нижней границей объёма.
    pub offset: Vec3,
    pub fall_speed: f32,
    pub sway_phase: f32,
    pub sway_freq: f32,
    pub sway_amp: f32,
    pub spin_speed: f32,
    pub scale: f32,
}

#[derive(Component)]
pub struct FireworkRocket(pub usize);

#[derive(Component)]
pub struct FireworkSpark {
    pub slot: usize,
    pub index: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RocketPhase {
    Idle,
    Rising,
    Burst,
}

struct RocketSlot {
    phase: RocketPhase,
    age: f32,
    duration: f32,
    launch_pos: Vec3,
    burst_pos: Vec3,
    color: Color,
    spark_scale: f32,
    spark_dirs: [Vec3; SPARKS_PER_ROCKET],
    spark_speeds: [f32; SPARKS_PER_ROCKET],
}

impl Default for RocketSlot {
    fn default() -> Self {
        Self {
            phase: RocketPhase::Idle,
            age: 0.0,
            duration: 1.0,
            launch_pos: Vec3::ZERO,
            burst_pos: Vec3::ZERO,
            color: Color::WHITE,
            spark_scale: 1.0,
            spark_dirs: [Vec3::Y; SPARKS_PER_ROCKET],
            spark_speeds: [14.0; SPARKS_PER_ROCKET],
        }
    }
}

#[derive(Resource)]
pub struct FireworkState {
    rng: Rng,
    salvo_timer: f32,
    queued_in_salvo: u8,
    stagger_timer: f32,
    slots: [RocketSlot; MAX_ROCKETS],
    slot_materials: Vec<Handle<StandardMaterial>>,
}

impl Default for FireworkState {
    fn default() -> Self {
        Self {
            rng: Rng::new(0x2026_1231_CAFE_BABE),
            // Первый залп запускаем почти сразу после входа, чтобы ивент был виден мгновенно.
            salvo_timer: 2.0,
            queued_in_salvo: 0,
            stagger_timer: 0.0,
            slots: std::array::from_fn(|_| RocketSlot::default()),
            slot_materials: Vec::new(),
        }
    }
}

fn is_mobile_viewport() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(w) = web_sys::window() {
            let css_w = w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1200.0);
            let css_h = w.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(800.0);
            return css_w < 900.0 || css_h < 560.0;
        }
    }
    false
}

#[inline]
fn dist_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// Генерирует RGBA-текстуру 64×64 резной 6-лучевой снежинки (0 КБ внешних ассетов).
fn generate_snowflake_rgba(size: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    let sector_angle = TAU / 6.0;
    let half_sector = sector_angle * 0.5;
    let branch_dir = Vec2::new(0.5, 0.866_025_4); // 60° от основного луча

    for py in 0..size {
        for px in 0..size {
            let x = ((px as f32 + 0.5) / size as f32) * 2.0 - 1.0;
            let y = ((py as f32 + 0.5) / size as f32) * 2.0 - 1.0;
            let r = (x * x + y * y).sqrt();
            let ang = y.atan2(x);
            let local_ang = (ang.rem_euclid(sector_angle) - half_sector).abs();
            let p = Vec2::new(r * local_ang.cos(), r * local_ang.sin());

            // Главный луч, 3 пары веточек и шестигранный центр.
            let d_stem = dist_to_segment(p, Vec2::ZERO, Vec2::new(0.88, 0.0)) - 0.050;
            let d_b1 = dist_to_segment(
                p,
                Vec2::new(0.30, 0.0),
                Vec2::new(0.30, 0.0) + branch_dir * 0.18,
            ) - 0.038;
            let d_b2 = dist_to_segment(
                p,
                Vec2::new(0.52, 0.0),
                Vec2::new(0.52, 0.0) + branch_dir * 0.28,
            ) - 0.038;
            let d_b3 = dist_to_segment(
                p,
                Vec2::new(0.72, 0.0),
                Vec2::new(0.72, 0.0) + branch_dir * 0.16,
            ) - 0.034;
            let d_core = (p.x - 0.13).max(r - 0.15);

            let d = d_stem.min(d_b1).min(d_b2).min(d_b3).min(d_core);
            // Мягкий антиалиасинг ~1.5 пикселя по краю кристалла.
            let aa = 0.045;
            let alpha = ((aa - d) / (2.0 * aa)).clamp(0.0, 1.0);
            let a_u8 = (alpha * 255.0).round() as u8;
            if a_u8 > 0 {
                // Чуть голубоватый оттенок ближе к центру кристалла.
                let sheen = (1.0 - r).clamp(0.0, 1.0);
                let red = (238.0 + 17.0 * sheen).min(255.0) as u8;
                let green = (246.0 + 9.0 * sheen).min(255.0) as u8;
                data.extend_from_slice(&[red, green, 255, a_u8]);
            } else {
                data.extend_from_slice(&[240, 248, 255, 0]);
            }
        }
    }
    data
}

fn generate_snowflake_image(size: u32) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        generate_snowflake_rgba(size),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

/// Квад в плоскости XY с нормалью `+Z` (для billboard-ориентации к камере).
fn build_snowflake_quad(half_size: f32) -> Mesh {
    let mut b = MeshBuilder::new();
    let s = half_size;
    b.add_quad_uv(
        Vec3::new(-s, -s, 0.0),
        Vec3::new(s, -s, 0.0),
        Vec3::new(s, s, 0.0),
        Vec3::new(-s, s, 0.0),
        Color::WHITE,
        [
            Vec2::new(0.0, 1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(0.0, 0.0),
        ],
    );
    b.build()
}

fn build_crystal_mesh(radius: f32, half_height: f32) -> Mesh {
    let mut b = MeshBuilder::new();
    b.add_octahedron(Vec3::ZERO, radius, half_height, Color::WHITE);
    b.build()
}

/// Предсоздание пула снежинок и ракет/искр салюта на старте.
pub fn spawn_snow_and_fireworks(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fw: ResMut<FireworkState>,
) {
    // ---- Снежинки (billboard-спрайты с резной текстурой 64×64) --------------
    let flake_count = if is_mobile_viewport() {
        SNOW_COUNT_MOBILE
    } else {
        SNOW_COUNT_DESKTOP
    };
    let flake_tex = images.add(generate_snowflake_image(64));
    let flake_mesh = meshes.add(build_snowflake_quad(0.085));
    // AlphaMode::Mask полностью отсекает прозрачный фон квада (никаких «квадратов»),
    // а слабое emissive ниже порога Bloom сохраняет видимость ночью без засвета.
    let flake_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.98, 1.0),
        base_color_texture: Some(flake_tex),
        emissive: LinearRgba::rgb(42.0, 50.0, 62.0),
        alpha_mode: AlphaMode::Mask(0.35),
        cull_mode: None,
        double_sided: false,
        perceptual_roughness: 0.65,
        diffuse_transmission: 0.5,
        ..default()
    });
    let mut rng = Rng::new(0x5A0F_1A4E_2026);
    for idx in 0..flake_count {
        let offset = Vec3::new(
            rng.range(-SNOW_HALF_XZ, SNOW_HALF_XZ),
            rng.range(0.0, SNOW_HEIGHT),
            rng.range(-SNOW_HALF_XZ, SNOW_HALF_XZ),
        );
        let scale = rng.range(0.7, 1.45);
        commands.spawn((
            Name::new(format!("Snowflake_{idx}")),
            Snowflake {
                offset,
                fall_speed: rng.range(1.4, 2.5),
                sway_phase: rng.range(0.0, TAU),
                sway_freq: rng.range(0.8, 1.7),
                sway_amp: rng.range(0.35, 0.95),
                spin_speed: rng.range(-1.8, 1.8),
                scale,
            },
            NotShadowCaster,
            Mesh3d(flake_mesh.clone()),
            MeshMaterial3d(flake_mat.clone()),
            Transform::from_translation(Vec3::new(CITY_X, 4.0, CITY_Z) + offset)
                .with_scale(Vec3::splat(scale)),
        ));
    }

    // ---- Салют --------------------------------------------------------------
    let spark_mesh = meshes.add(build_crystal_mesh(0.36, 0.44));
    fw.slot_materials.clear();
    for slot in 0..MAX_ROCKETS {
        let mat = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            emissive: LinearRgba::BLACK,
            perceptual_roughness: 0.2,
            ..default()
        });
        fw.slot_materials.push(mat.clone());

        commands.spawn((
            Name::new(format!("FireworkRocket_{slot}")),
            FireworkRocket(slot),
            NotShadowCaster,
            Mesh3d(spark_mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::IDENTITY,
            Visibility::Hidden,
        ));

        for index in 0..SPARKS_PER_ROCKET {
            commands.spawn((
                Name::new(format!("FireworkSpark_{slot}_{index}")),
                FireworkSpark { slot, index },
                NotShadowCaster,
                Mesh3d(spark_mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::IDENTITY,
                Visibility::Hidden,
            ));
        }
    }
}

#[inline]
fn wrap_offset(v: f32, half: f32) -> f32 {
    let span = half * 2.0;
    (v + half).rem_euclid(span) - half
}

#[inline]
fn step_snowflake_y(offset_y: f32, fall_speed: f32, dt: f32) -> f32 {
    (offset_y - fall_speed * dt).rem_euclid(SNOW_HEIGHT)
}

#[inline]
fn snow_floor_y(cam_y: f32) -> f32 {
    (cam_y - 8.0).max(0.2)
}

/// Движение billboard-снежинок строго вниз в тороидальном объёме вокруг камеры.
pub fn update_snowflakes(
    time: Res<Time>,
    cam_q: Query<&Transform, (With<Camera3d>, Without<Snowflake>)>,
    mut flakes_q: Query<(&mut Snowflake, &mut Transform), Without<Camera3d>>,
) {
    let Ok(cam_tf) = cam_q.single() else {
        return;
    };
    let dt = time.delta_secs().min(0.1);
    let elapsed = time.elapsed_secs();
    let cam_pos = cam_tf.translation;
    let cam_rot = cam_tf.rotation;
    let floor_y = snow_floor_y(cam_pos.y);

    for (mut flake, mut tf) in &mut flakes_q {
        flake.offset.y = step_snowflake_y(flake.offset.y, flake.fall_speed, dt);
        let phase = elapsed * flake.sway_freq + flake.sway_phase;
        flake.offset.x = wrap_offset(
            flake.offset.x + (0.50 + phase.sin() * flake.sway_amp) * dt,
            SNOW_HALF_XZ,
        );
        flake.offset.z = wrap_offset(
            flake.offset.z + (0.22 + phase.cos() * flake.sway_amp * 0.7) * dt,
            SNOW_HALF_XZ,
        );

        tf.translation = Vec3::new(
            cam_pos.x + flake.offset.x,
            floor_y + flake.offset.y,
            cam_pos.z + flake.offset.z,
        );
        // Поворачиваем картинку снежинки лицом к камере + мягкое кружение вокруг оси взгляда.
        let roll = elapsed * flake.spin_speed + flake.sway_phase;
        tf.rotation = cam_rot * Quat::from_rotation_z(roll);
        tf.scale = Vec3::splat(flake.scale);
    }
}

#[inline]
pub fn is_festive_night(hour: f32) -> bool {
    let h = hour.rem_euclid(24.0);
    !(5.0..19.0).contains(&h)
}

fn launch_rocket(slot: &mut RocketSlot, rng: &mut Rng, cam_tf: &Transform, in_menu: bool) {
    let (launch_pos, burst_pos, spark_scale) = if in_menu {
        let x = CITY_X + rng.range(-85.0, 85.0);
        let z = CITY_Z + rng.range(-75.0, 75.0);
        let burst_y = rng.range(55.0, 92.0);
        (Vec3::new(x, 12.0, z), Vec3::new(x, burst_y, z), 1.65)
    } else {
        let fwd_raw = cam_tf.forward();
        let fwd_xz = Vec3::new(fwd_raw.x, 0.0, fwd_raw.z).normalize_or_zero();
        let base_yaw = if fwd_xz.length_squared() > 0.01 {
            fwd_xz.z.atan2(fwd_xz.x)
        } else {
            0.0
        };
        let yaw = base_yaw + rng.range(-0.82, 0.82);
        let dist = rng.range(55.0, 105.0);
        let x = cam_tf.translation.x + yaw.cos() * dist;
        let z = cam_tf.translation.z + yaw.sin() * dist;
        let burst_y = rng.range(36.0, 58.0);
        (Vec3::new(x, 14.0, z), Vec3::new(x, burst_y, z), 1.0)
    };

    slot.phase = RocketPhase::Rising;
    slot.age = 0.0;
    slot.duration = rng.range(1.0, 1.35);
    slot.launch_pos = launch_pos;
    slot.burst_pos = burst_pos;
    slot.color = hex(*rng.pick(&FIREWORK_PALETTE));
    slot.spark_scale = spark_scale;

    let golden_angle = 2.399_963_1_f32;
    let ring_mode = rng.chance(0.28);
    let n = SPARKS_PER_ROCKET as f32;
    for i in 0..SPARKS_PER_ROCKET {
        let dir = if ring_mode {
            let a = (i as f32 / n) * TAU + rng.range(-0.08, 0.08);
            Vec3::new(a.cos(), rng.range(-0.22, 0.22), a.sin()).normalize_or_zero()
        } else {
            let y = 1.0 - (2.0 * (i as f32 + 0.5)) / n;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let theta = golden_angle * i as f32;
            Vec3::new(
                theta.cos() * r + rng.range(-0.12, 0.12),
                y + rng.range(-0.12, 0.12),
                theta.sin() * r + rng.range(-0.12, 0.12),
            )
            .normalize_or_zero()
        };
        slot.spark_dirs[i] = dir;
        slot.spark_speeds[i] = rng.range(13.0, 21.0) * spark_scale.sqrt();
    }
}

/// Планировщик и анимация периодических залпов 3D-салюта.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_fireworks(
    time: Res<Time>,
    state: Res<State<GameState>>,
    cycle: Res<DayCycle>,
    mut fw: ResMut<FireworkState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    cam_q: Query<&Transform, (With<Camera3d>, Without<FireworkRocket>, Without<FireworkSpark>)>,
    mut rockets_q: Query<
        (&FireworkRocket, &mut Transform, &mut Visibility),
        (Without<Camera3d>, Without<FireworkSpark>),
    >,
    mut sparks_q: Query<
        (&FireworkSpark, &mut Transform, &mut Visibility),
        (Without<Camera3d>, Without<FireworkRocket>),
    >,
) {
    let Ok(cam_tf) = cam_q.single() else {
        return;
    };
    let fw = &mut *fw;
    let dt = time.delta_secs().min(0.1);
    let elapsed = time.elapsed_secs();
    let in_menu = *state.get() == GameState::Menu;
    let night = is_festive_night(cycle.hour);

    // ---- Планировщик залпов -------------------------------------------------
    fw.salvo_timer -= dt;
    if fw.salvo_timer <= 0.0 && fw.queued_in_salvo == 0 {
        if night {
            fw.queued_in_salvo = fw.rng.range_i32(2, 4) as u8;
            fw.salvo_timer = fw.rng.range(3.5, 6.5);
        } else {
            fw.queued_in_salvo = fw.rng.range_i32(1, 2) as u8;
            fw.salvo_timer = fw.rng.range(7.0, 11.0);
        }
        fw.stagger_timer = 0.0;
    }

    if fw.queued_in_salvo > 0 {
        fw.stagger_timer -= dt;
        if fw.stagger_timer <= 0.0 {
            let idle_idx = fw
                .slots
                .iter()
                .position(|s| s.phase == RocketPhase::Idle);
            if let Some(idx) = idle_idx {
                launch_rocket(&mut fw.slots[idx], &mut fw.rng, cam_tf, in_menu);
                fw.queued_in_salvo -= 1;
                fw.stagger_timer = fw.rng.range(0.28, 0.55);
            }
        }
    }

    // ---- Шаг симуляции и обновление эмиссивных материалов -------------------
    let base_gain = if night { 18_000.0 } else { 32_000.0 };
    for idx in 0..MAX_ROCKETS {
        let slot = &mut fw.slots[idx];
        match slot.phase {
            RocketPhase::Idle => continue,
            RocketPhase::Rising => {
                slot.age += dt;
                if slot.age >= slot.duration {
                    slot.phase = RocketPhase::Burst;
                    slot.age = 0.0;
                    slot.duration = 2.15;
                }
            }
            RocketPhase::Burst => {
                slot.age += dt;
                if slot.age >= slot.duration {
                    slot.phase = RocketPhase::Idle;
                    slot.age = 0.0;
                }
            }
        }

        if let Some(handle) = fw.slot_materials.get(idx)
            && let Some(mut mat) = materials.get_mut(handle)
        {
            match slot.phase {
                RocketPhase::Idle => {
                    mat.emissive = LinearRgba::BLACK;
                }
                RocketPhase::Rising => {
                    mat.base_color = Color::srgb(1.0, 0.94, 0.78);
                    mat.emissive = emissive_rgb(hex(0xFFE6A3), base_gain * 0.85);
                }
                RocketPhase::Burst => {
                    let u = (slot.age / slot.duration).clamp(0.0, 1.0);
                    let fade = (1.0 - u).powi(2);
                    mat.base_color = slot.color;
                    mat.emissive = emissive_rgb(slot.color, base_gain * (0.15 + 1.15 * fade));
                }
            }
        }
    }

    // ---- Позиции ракет ------------------------------------------------------
    for (rocket, mut tf, mut vis) in &mut rockets_q {
        let slot = &fw.slots[rocket.0];
        if slot.phase == RocketPhase::Rising {
            let u = (slot.age / slot.duration).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - u).powi(2);
            tf.translation = slot.launch_pos.lerp(slot.burst_pos, ease);
            tf.scale = Vec3::new(0.45, 2.2, 0.45) * slot.spark_scale;
            if *vis != Visibility::Visible {
                *vis = Visibility::Visible;
            }
        } else if *vis != Visibility::Hidden {
            *vis = Visibility::Hidden;
        }
    }

    // ---- Позиции искр -------------------------------------------------------
    for (spark, mut tf, mut vis) in &mut sparks_q {
        let slot = &fw.slots[spark.slot];
        if slot.phase == RocketPhase::Burst {
            let t = slot.age;
            let u = (t / slot.duration).clamp(0.0, 1.0);
            let drag_k = 1.45_f32;
            let travel = (1.0 - (-drag_k * t).exp()) / drag_k;
            let dir = slot.spark_dirs[spark.index];
            let speed = slot.spark_speeds[spark.index];
            let pos = slot.burst_pos
                + dir * (speed * travel)
                + Vec3::Y * (-4.8 * t * t);
            let twinkle = 0.78 + 0.22 * (elapsed * 18.0 + spark.index as f32 * 1.7).sin();
            let size = (1.0 - u * 0.88).max(0.05) * slot.spark_scale * twinkle;
            tf.translation = pos;
            tf.scale = Vec3::splat(size);
            if *vis != Visibility::Visible {
                *vis = Visibility::Visible;
            }
        } else if *vis != Visibility::Hidden {
            *vis = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_enabled_respects_default_and_overrides() {
        assert!(resolve_enabled(true, None));
        assert!(!resolve_enabled(false, None));
        assert!(!resolve_enabled(true, Some("0")));
        assert!(!resolve_enabled(true, Some("FALSE")));
        assert!(!resolve_enabled(true, Some(" off ")));
        assert!(resolve_enabled(false, Some("1")));
        assert!(resolve_enabled(false, Some("true")));
        assert!(resolve_enabled(true, Some("unknown")));
    }

    #[test]
    fn green_filter_catches_foliage_and_skips_stone_wood_bronze() {
        assert!(is_green(vertex(hex(0x5F9A3C))));
        assert!(is_green(vertex(hex(0x6EAB48))));
        assert!(is_green(vertex(hex(0x2F6D2B))));
        assert!(is_green(vertex(hex(0x2F6B2E))));
        assert!(!is_green(vertex(hex(0xD9D2C2))));
        assert!(!is_green(vertex(hex(0x6B4A32))));
        assert!(!is_green(vertex(hex(0x4A5A4E))));
        assert!(!is_green(vertex(hex(0xD9382E))));
    }

    #[test]
    fn festive_night_matches_19_to_05_window() {
        assert!(is_festive_night(22.0));
        assert!(is_festive_night(0.0));
        assert!(is_festive_night(4.99));
        assert!(!is_festive_night(5.0));
        assert!(!is_festive_night(12.0));
        assert!(!is_festive_night(18.99));
        assert!(is_festive_night(19.0));
    }

    #[test]
    fn snowflake_always_falls_downward_and_wraps_to_top() {
        let floor = snow_floor_y(2.2);
        assert!((floor - 0.2).abs() < 1e-4);
        let y0 = 5.0;
        let y1 = step_snowflake_y(y0, 2.0, 0.1);
        assert!(y1 < y0, "snowflake must move downward");
        let wrapped = step_snowflake_y(0.05, 2.0, 0.1);
        assert!(wrapped > SNOW_HEIGHT - 1.0, "bottom wrap must return to top");
    }

    #[test]
    fn snowflake_texture_has_opaque_center_and_transparent_corners() {
        let size = 64usize;
        let rgba = generate_snowflake_rgba(size as u32);
        let alpha_at = |x: usize, y: usize| rgba[(y * size + x) * 4 + 3];
        assert_eq!(alpha_at(0, 0), 0, "corner must be fully transparent");
        assert_eq!(alpha_at(size - 1, size - 1), 0, "corner must be transparent");
        assert!(alpha_at(size / 2, size / 2) > 220, "center must be opaque");
    }
}
