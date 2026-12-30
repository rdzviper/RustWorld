//! Главный герой — пеший курьер, которым управляет игрок.
//!
//! Модель: `assets/models/hero.glb` (1.75 м, 22 кости, встроенный терморюкзак и текстурный атлас).
//! Анимации: `idle`, `walk`, `sprint`.

use std::time::Duration;

use bevy::gltf::Gltf;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;

use crate::config::SetupSet;
use crate::island::{CITY_X, CITY_Z};
use crate::state::GameState;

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

/// Entity of the player's AnimationPlayer, cached after first discovery
/// to avoid iterating descendants every frame in `player_animation`.
#[derive(Resource)]
struct PlayerAnimPlayer(Entity);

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
                .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
        ))
        .observe(setup_player_scene);

    info!(
        "player: spawned courier at ({}, {}, {})",
        CITY_X,
        0.0,
        CITY_Z + 20.0
    );
}

fn setup_player_scene(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    animations: Res<PlayerAnimations>,
    children_q: Query<&Children>,
    mut players: Query<(Entity, &mut AnimationPlayer), Without<Player>>,
) {
    // AnimationPlayer добавляется Bevy к корню анимации внутри сцены.
    // Ищем его только среди потомков сущности игрока (чтобы не трогать
    // AnimationPlayer других анимированных сцен, например уток).
    for child in children_q.iter_descendants(ready.entity) {
        let Ok((entity, mut player)) = players.get_mut(child) else {
            continue;
        };

        let mut transitions = AnimationTransitions::new();
        transitions
            .play(&mut player, animations.idle, Duration::ZERO)
            .repeat();

        commands
            .entity(entity)
            .insert(AnimationGraphHandle(animations.graph_handle.clone()))
            .insert(transitions);

        // Cache the AnimationPlayer entity to avoid descendant iteration
        // every frame in `player_animation`.
        commands.insert_resource(PlayerAnimPlayer(entity));

        info!(
            "player: animation graph attached to entity {:?}, playing idle",
            entity
        );
        break; // у игрока ровно один AnimationPlayer
    }
}

/// Движение игрока: WASD относительно камеры.
#[allow(clippy::too_many_arguments)]
fn player_movement(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    state: Res<State<GameState>>,
    shift: Option<Res<crate::folomkin::ShiftState>>,
    mobile: Option<Res<crate::folomkin::mobile::MobileInput>>,
    colliders: Option<Res<crate::folomkin::collisions::WorldColliders>>,
    water: Option<Res<crate::island::water::WaterSim>>,
    mut player_q: Query<(&mut Transform, &mut PlayerMovement), With<Player>>,
    camera_q: Query<&Transform, (With<Camera3d>, Without<Player>)>,
) {
    if *state.get() != GameState::Playing {
        return;
    }

    let Ok((mut transform, mut movement)) = player_q.single_mut() else {
        return;
    };

    if shift.as_deref().is_some_and(|s| s.movement_locked()) {
        movement.speed = 0.0;
        return;
    }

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

    let mut running = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let mut speed_scale = 1.0f32;
    let mut from_touch = false;
    if dir == Vec2::ZERO
        && let Some(m) = mobile.as_deref()
        && m.move_dir != Vec2::ZERO
    {
        dir = m.move_dir;
        running = m.sprinting;
        speed_scale = m.walk_scale.clamp(0.25, 1.0);
        from_touch = true;
    }

    let base_speed = match shift.as_deref() {
        Some(s) => s.move_speed(running) * if running { 1.0 } else { speed_scale },
        None => {
            if running {
                6.0
            } else {
                2.5 * speed_scale
            }
        }
    };

    let prev_xz = Vec2::new(transform.translation.x, transform.translation.z);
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

            // Плавный поворот модели по направлению движения (на телефоне мягче, без дёрганий).
            if move_dir.length_squared() > 0.001 {
                let yaw = move_dir.x.atan2(move_dir.z);
                let target_rot = Quat::from_rotation_y(yaw);
                let turn_rate = if from_touch { 6.0 } else { 12.0 };
                let turn_alpha = 1.0 - (-turn_rate * time.delta_secs().min(0.1)).exp();
                transform.rotation = transform.rotation.slerp(target_rot, turn_alpha);
            }
        }
    } else {
        movement.speed = 0.0;
    }

    // Ограничение в пределах острова + разрешение 2D-коллизий со зданиями/водой/мостами.
    let clamped = Vec2::new(
        transform.translation.x.clamp(-430.0, 430.0),
        transform.translation.z.clamp(-400.0, 440.0),
    );
    if let Some(col) = colliders.as_deref() {
        let (resolved, ground_y) = col.resolve_player(prev_xz, clamped, water.as_deref());
        transform.translation.x = resolved.x;
        transform.translation.z = resolved.y;
        transform.translation.y = ground_y;
    } else {
        transform.translation.x = clamped.x;
        transform.translation.z = clamped.y;
        transform.translation.y = 0.0;
    }
}

/// Переключение анимаций: idle / walk / jog в зависимости от скорости.
/// Uses the cached AnimationPlayer entity (PlayerAnimPlayer resource) to avoid
/// iterating descendants every frame.
fn player_animation(
    player_q: Query<&PlayerMovement, With<Player>>,
    anim_player: Option<Res<PlayerAnimPlayer>>,
    mut anim_q: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
    animations: Option<Res<PlayerAnimations>>,
) {
    let (Some(animations), Some(anim_player)) = (animations, anim_player) else {
        return;
    };
    let Ok(movement) = player_q.single() else {
        return;
    };
    let Ok((mut player, mut transitions)) = anim_q.get_mut(anim_player.0) else {
        return;
    };

    let target = if movement.speed < 0.1 {
        animations.idle
    } else if movement.speed < 5.0 {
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
}
