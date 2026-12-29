//! Главный герой — пеший курьер, которым управляет игрок.
//!
//! Модель: `assets/models/hero.glb` (Kenney Mini Characters `character-male-c`, CC0 1.0,
//! текстура вшита в GLB) + процедурный терморюкзак, привязанный к кости `torso`.
//! Анимации: `idle`, `walk`, `sprint`.

use std::time::Duration;

use bevy::gltf::Gltf;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;

use crate::config::SetupSet;
use crate::island::{CITY_X, CITY_Z};
use crate::state::GameState;

/// Масштаб модели Kenney Mini Characters (~0.79 м → ~1.78 м в мировых единицах).
const PLAYER_SCALE: f32 = 2.25;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_player.in_set(SetupSet::Environment))
            .add_systems(
                Update,
                (
                    spawn_player_when_ready.run_if(not(resource_exists::<PlayerAnimations>)),
                    player_movement,
                    player_animation,
                ),
            );
    }
}

/// Маркер главного героя.
#[derive(Component)]
pub struct Player;

/// Загружаемый GLTF героя.
#[derive(Resource)]
struct PlayerGltf(Handle<Gltf>);

/// Индексы анимаций и handle графа анимаций.
#[derive(Resource)]
struct PlayerAnimations {
    idle: AnimationNodeIndex,
    walk: AnimationNodeIndex,
    jog: AnimationNodeIndex,
    graph_handle: Handle<AnimationGraph>,
}

/// Текущее состояние движения игрока.
#[derive(Component, Default)]
pub struct PlayerMovement {
    pub speed: f32,
}

fn setup_player(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(PlayerGltf(asset_server.load("models/hero.glb")));
    info!("player: loading hero.glb");
}

fn spawn_player_when_ready(
    mut commands: Commands,
    gltf_handle: Res<PlayerGltf>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if !asset_server.is_loaded_with_dependencies(&gltf_handle.0) {
        return;
    }

    let gltf = gltfs.get(&gltf_handle.0).expect("loaded gltf should exist");

    // Анимации Kenney Mini Characters: idle, walk, sprint.
    let idle_clip = gltf.named_animations.get("idle").cloned();
    let walk_clip = gltf.named_animations.get("walk").cloned();
    let jog_clip = gltf.named_animations.get("sprint").cloned();

    let clips = match (idle_clip, walk_clip, jog_clip) {
        (Some(i), Some(w), Some(j)) => vec![i, w, j],
        _ => {
            error!(
                "player: missing animations in hero.glb; found: {:?}",
                gltf.named_animations.keys().collect::<Vec<_>>()
            );
            return;
        }
    };

    let (graph, node_indices) = AnimationGraph::from_clips(clips);
    let graph_handle = graphs.add(graph);

    commands.insert_resource(PlayerAnimations {
        idle: node_indices[0],
        walk: node_indices[1],
        jog: node_indices[2],
        graph_handle,
    });

    let scene = gltf
        .default_scene
        .clone()
        .expect("hero.glb should have a default scene");

    // Спавним курьера лицом на север (-Z) — прямо в сторону моста и главной площади.
    commands
        .spawn((
            Name::new("Player"),
            Player,
            PlayerMovement::default(),
            WorldAssetRoot(scene),
            Transform::from_xyz(CITY_X, 0.0, CITY_Z + 20.0)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::PI))
                .with_scale(Vec3::splat(PLAYER_SCALE)),
        ))
        .observe(setup_player_scene);

    info!(
        "player: spawned courier at ({}, {}, {})",
        CITY_X,
        0.0,
        CITY_Z + 20.0
    );
}

#[allow(clippy::too_many_arguments)]
fn setup_player_scene(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    animations: Res<PlayerAnimations>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    children_q: Query<&Children>,
    names_q: Query<&Name>,
    mut players: Query<(Entity, &mut AnimationPlayer)>,
) {
    let mut torso_entity = None;
    for child in children_q.iter_descendants(ready.entity) {
        if let Ok((entity, mut player)) = players.get_mut(child) {
            let mut transitions = AnimationTransitions::new();
            transitions
                .play(&mut player, animations.idle, Duration::ZERO)
                .repeat();
            commands
                .entity(entity)
                .insert(AnimationGraphHandle(animations.graph_handle.clone()))
                .insert(transitions);
        }
        if let Ok(name) = names_q.get(child)
            && name.as_str() == "torso"
        {
            torso_entity = Some(child);
        }
    }

    // Терморюкзак пешего курьера, привязанный к кости `torso` (качается в такт шагам).
    // shortcut: процедурный бокс вместо отдельного GLB-меша рюкзака; заменить при появлении готовой модели курьера.
    let pack_parent = torso_entity.unwrap_or(ready.entity);
    let pack_yellow = materials.add(StandardMaterial {
        base_color: Color::srgb(0.98, 0.78, 0.12),
        perceptual_roughness: 0.55,
        ..default()
    });
    let pack_blue = materials.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.65, 0.95),
        perceptual_roughness: 0.5,
        ..default()
    });
    let strap_dark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.12, 0.14, 0.18),
        perceptual_roughness: 0.85,
        ..default()
    });
    let reflect_white = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.98, 1.0),
        emissive: LinearRgba::rgb(0.35, 0.4, 0.45),
        perceptual_roughness: 0.3,
        ..default()
    });

    commands.entity(pack_parent).with_children(|torso| {
        // Основной термокороб за спиной (-Z — спина модели).
        torso.spawn((
            Name::new("CourierPackBody"),
            Mesh3d(meshes.add(Cuboid::new(0.26, 0.28, 0.20))),
            MeshMaterial3d(pack_yellow),
            Transform::from_xyz(0.0, 0.13, -0.19),
        ));
        // Голубая крышка в цветах Folomkin Life.
        torso.spawn((
            Name::new("CourierPackLid"),
            Mesh3d(meshes.add(Cuboid::new(0.275, 0.045, 0.215))),
            MeshMaterial3d(pack_blue),
            Transform::from_xyz(0.0, 0.275, -0.19),
        ));
        // Светоотражающая полоса на задней стенке.
        torso.spawn((
            Name::new("CourierPackReflector"),
            Mesh3d(meshes.add(Cuboid::new(0.22, 0.04, 0.012))),
            MeshMaterial3d(reflect_white),
            Transform::from_xyz(0.0, 0.12, -0.292),
        ));
        // Плечевые лямки.
        for sx in [-0.085f32, 0.085] {
            torso.spawn((
                Name::new("CourierPackStrap"),
                Mesh3d(meshes.add(Cuboid::new(0.032, 0.19, 0.16))),
                MeshMaterial3d(strap_dark.clone()),
                Transform::from_xyz(sx, 0.15, -0.06),
            ));
        }
    });
}

/// Движение игрока: WASD относительно камеры.
fn player_movement(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut player_q: Query<(&mut Transform, &mut PlayerMovement), With<Player>>,
    camera_q: Query<&Transform, (With<Camera3d>, Without<Player>)>,
) {
    if *state.get() != GameState::Playing {
        return;
    }

    let Ok((mut transform, mut movement)) = player_q.single_mut() else {
        return;
    };

    // Направление движения от WASD.
    let mut dir = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        dir.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        dir.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        dir.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        dir.x += 1.0;
    }

    let running = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let base_speed = if running { 6.0 } else { 2.5 }; // м/с: jog / walk

    if dir != Vec2::ZERO {
        dir = dir.normalize();
        // Направление относительно камеры (проекция на землю).
        if let Ok(cam_tf) = camera_q.single() {
            let cam_forward = cam_tf.forward();
            let fwd = Vec3::new(cam_forward.x, 0.0, cam_forward.z).normalize_or_zero();
            let right = fwd.cross(Vec3::Y).normalize_or_zero();
            let move_dir = (fwd * -dir.y + right * dir.x).normalize_or_zero();

            transform.translation += move_dir * base_speed * time.delta_secs();
            movement.speed = base_speed;

            // Плавный поворот модели по направлению движения.
            if move_dir.length_squared() > 0.001 {
                let yaw = move_dir.x.atan2(move_dir.z);
                let target_rot = Quat::from_rotation_y(yaw);
                let turn_alpha = 1.0 - (-12.0 * time.delta_secs().min(0.1)).exp();
                transform.rotation = transform.rotation.slerp(target_rot, turn_alpha);
            }
        }
    } else {
        movement.speed = 0.0;
    }

    // Ограничение вbounds острова.
    transform.translation.x = transform.translation.x.clamp(-430.0, 430.0);
    transform.translation.z = transform.translation.z.clamp(-400.0, 440.0);
    // Держим на уровне земли (плато города y=0).
    transform.translation.y = 0.0;
}

/// Переключение анимаций: idle / walk / jog в зависимости от скорости.
fn player_animation(
    player_q: Query<(Entity, &PlayerMovement), With<Player>>,
    mut anim_q: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
    children_q: Query<&Children>,
    animations: Option<Res<PlayerAnimations>>,
) {
    let Some(animations) = animations else {
        return;
    };

    for (player_entity, movement) in player_q.iter() {
        // Ищем AnimationPlayer среди потомков (Bevy добавляет его к корню анимации).
        for child in children_q.iter_descendants(player_entity) {
            let Ok((mut player, mut transitions)) = anim_q.get_mut(child) else {
                continue;
            };

            let target = if movement.speed < 0.1 {
                animations.idle
            } else if movement.speed < 4.0 {
                animations.walk
            } else {
                animations.jog
            };

            // Переключаем только если отличается от текущей.
            let current = player.playing_animations().next().map(|(idx, _)| *idx);
            if current != Some(target) {
                transitions
                    .play(&mut player, target, Duration::from_millis(200))
                    .repeat();
            }
            break; // Нашли AnimationPlayer — достаточно.
        }
    }
}
