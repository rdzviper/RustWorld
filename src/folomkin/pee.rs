//! Механика мочевого пузыря и «отлить» по кнопке (`F` на ПК / экранная кнопка на телефоне).
//!
//! Изолированный модуль форка (`MANIFEST.md`):
//! - Пул из 14 3D-капель золотой струи по параболе (без runtime-аллокаций мешей).
//! - Пул из 5 растущих луж на асфальте с плавным испарением через 25 секунд.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::player::{Player, PlayerMovement};
use crate::state::GameState;

use super::mobile::MobileInput;
use super::{ActiveModal, ShiftState};

pub const MIN_PEE_BLADDER: f32 = 10.0;
pub const PEE_DRAIN_PER_SEC: f32 = 38.0;
const STREAM_DROPS: usize = 14;
const MAX_PUDDLES: usize = 5;
const PUDDLE_LIFETIME: f32 = 25.0;

#[derive(Component)]
pub struct PeeDrop(pub usize);

#[derive(Component)]
pub struct PeePuddle {
    pub slot: usize,
    pub age: f32,
    pub radius: f32,
    pub active: bool,
}

#[derive(Resource, Default)]
pub struct PeeVfxState {
    pub stream_phase: f32,
    pub active_puddle: Option<usize>,
    pub next_slot: usize,
}

/// Предсоздание пула капель и луж на старте (ноль runtime-аллокаций).
pub fn spawn_pee_vfx(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let drop_mesh = meshes.add(Sphere::new(0.032));
    let drop_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.98, 0.84, 0.12, 0.92),
        emissive: LinearRgba::rgb(0.45, 0.36, 0.04),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.2,
        ..default()
    });

    for idx in 0..STREAM_DROPS {
        commands.spawn((
            Name::new(format!("PeeDrop_{idx}")),
            PeeDrop(idx),
            NotShadowCaster,
            Mesh3d(drop_mesh.clone()),
            MeshMaterial3d(drop_mat.clone()),
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
    }

    let puddle_mesh = meshes.add(Cylinder::new(0.55, 0.014));
    let puddle_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.88, 0.72, 0.10, 0.62),
        emissive: LinearRgba::rgb(0.14, 0.11, 0.01),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.12,
        reflectance: 0.8,
        ..default()
    });

    for slot in 0..MAX_PUDDLES {
        commands.spawn((
            Name::new(format!("PeePuddle_{slot}")),
            PeePuddle {
                slot,
                age: 0.0,
                radius: 0.15,
                active: false,
            },
            NotShadowCaster,
            Mesh3d(puddle_mesh.clone()),
            MeshMaterial3d(puddle_mat.clone()),
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
    }
}

/// Обработка клавиши `F` / мобильной кнопки, слив пузыря и анимация 3D-струи и луж.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_pee(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    mut shift: ResMut<ShiftState>,
    mut mobile: ResMut<MobileInput>,
    mut vfx: ResMut<PeeVfxState>,
    player_q: Query<(&Transform, &PlayerMovement), With<Player>>,
    mut drops_q: Query<
        (&PeeDrop, &mut Transform, &mut Visibility),
        (Without<Player>, Without<PeePuddle>),
    >,
    mut puddles_q: Query<
        (&mut PeePuddle, &mut Transform, &mut Visibility),
        (Without<Player>, Without<PeeDrop>),
    >,
) {
    let dt = time.delta_secs().min(0.1);
    let playing = *state.get() == GameState::Playing;

    if !playing || shift.modal != ActiveModal::None {
        shift.peeing = false;
        vfx.active_puddle = None;
        for (_, _, mut vis) in &mut drops_q {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
        }
        return;
    }

    let Ok((player_tf, movement)) = player_q.single() else {
        return;
    };

    // Направление взгляда курьера (hero.glb смотрит вдоль локального +Z).
    let fwd_raw = player_tf.rotation * Vec3::Z;
    let fwd = Vec3::new(fwd_raw.x, 0.0, fwd_raw.z).normalize_or_zero();
    let fwd = if fwd.length_squared() > 0.01 {
        fwd
    } else {
        Vec3::Z
    };

    let trigger = keys.just_pressed(KeyCode::KeyF) || mobile.consume_pee();
    if trigger {
        if shift.peeing {
            shift.peeing = false;
            vfx.active_puddle = None;
        } else if shift.bladder < MIN_PEE_BLADDER {
            shift.toast("Пока не хочется — выпей кружку цикория в «Пятёрочке»!");
        } else {
            shift.peeing = true;
            let slot = vfx.next_slot % MAX_PUDDLES;
            vfx.next_slot = vfx.next_slot.wrapping_add(1);
            vfx.active_puddle = Some(slot);
            let puddle_pos = player_tf.translation + fwd * 1.15 + Vec3::Y * 0.025;
            for (mut pud, mut tf, mut vis) in &mut puddles_q {
                if pud.slot == slot {
                    pud.active = true;
                    pud.age = 0.0;
                    pud.radius = 0.20;
                    tf.translation = puddle_pos;
                    tf.scale = Vec3::new(pud.radius, 1.0, pud.radius);
                    *vis = Visibility::Visible;
                    break;
                }
            }
            shift.toast("Отливаешь… (двинься или жми F, чтобы прервать)");
        }
    }

    // Движение сразу прерывает процесс.
    if shift.peeing && movement.speed > 0.25 {
        shift.peeing = false;
        vfx.active_puddle = None;
    }

    if shift.peeing {
        shift.bladder = (shift.bladder - PEE_DRAIN_PER_SEC * dt).max(0.0);
        vfx.stream_phase = (vfx.stream_phase + dt * 16.0) % STREAM_DROPS as f32;

        let pressure = (shift.bladder / 100.0).clamp(0.18, 1.0);
        let reach = 0.80 + 0.55 * pressure;
        let start = player_tf.translation + Vec3::Y * 0.88 + fwd * 0.18;
        let ground_y = player_tf.translation.y + 0.025;

        for (drop, mut tf, mut vis) in &mut drops_q {
            let u = ((drop.0 as f32 + vfx.stream_phase) / STREAM_DROPS as f32).fract();
            let horiz = u * reach;
            let y = (start.y + 0.20 * u - 1.08 * u * u).max(ground_y);
            tf.translation = Vec3::new(start.x + fwd.x * horiz, y, start.z + fwd.z * horiz);
            let s = 0.75 + 0.45 * (1.0 - (u - 0.5).abs());
            tf.scale = Vec3::splat(s);
            if *vis != Visibility::Visible {
                *vis = Visibility::Visible;
            }
        }

        if let Some(active_slot) = vfx.active_puddle {
            let landing = Vec3::new(start.x + fwd.x * reach, ground_y, start.z + fwd.z * reach);
            for (mut pud, mut tf, _) in &mut puddles_q {
                if pud.slot == active_slot && pud.active {
                    pud.age = 0.0;
                    pud.radius = (pud.radius + 0.36 * dt).min(1.15);
                    tf.translation = tf.translation.lerp(landing, (dt * 4.0).min(1.0));
                    break;
                }
            }
        }

        if shift.bladder <= 0.0 {
            shift.peeing = false;
            vfx.active_puddle = None;
            shift.toast("Фух, отпустило! Бегать снова легко");
        }
    } else {
        for (_, _, mut vis) in &mut drops_q {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
        }
    }

    // Старение и плавное испарение всех активных луж.
    for (mut pud, mut tf, mut vis) in &mut puddles_q {
        if !pud.active {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
            continue;
        }
        let is_fed = shift.peeing && vfx.active_puddle == Some(pud.slot);
        if !is_fed {
            pud.age += dt;
        }
        if pud.age >= PUDDLE_LIFETIME {
            pud.active = false;
            *vis = Visibility::Hidden;
        } else {
            let evap = ((PUDDLE_LIFETIME - pud.age) / 4.0).clamp(0.0, 1.0);
            let r = (pud.radius * evap).max(0.02);
            tf.scale = Vec3::new(r, 1.0, r);
            if *vis != Visibility::Visible {
                *vis = Visibility::Visible;
            }
        }
    }
}
