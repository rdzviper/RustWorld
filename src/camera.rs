//! Camera: orbit (обзор города) и third-person (за игроком).
//!
//! Режимы переключаются клавишей V:
//!   * Orbit — классическая орбитальная камера вокруг точки фокуса
//!   * ThirdPerson — камера следует за главным героем
//!
//! Orbit-управление:
//!   * RMB drag — орбита (yaw / pitch)
//!   * mouse wheel — зум
//!   * Q / E — поворот вокруг фокуса
//!   * Space — автооблёт
//!   * R — сброс
//!
//! Third-person управление:
//!   * WASD — движение героя (относительно камеры)
//!   * мышь (свободное движение) — вращение камеры вокруг героя
//!   * колесо — расстояние до камеры
//!   * Shift — бег

use bevy::{
    camera::Exposure,
    core_pipeline::tonemapping::Tonemapping,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    light::AtmosphereEnvironmentMapLight,
    pbr::AtmosphereSettings,
    post_process::bloom::Bloom,
    prelude::*,
};
#[cfg(not(target_arch = "wasm32"))]
use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
};

use crate::config::*;
use crate::dev::DevOptions;
use crate::island::{CITY_X, CITY_Z};
use crate::player::{Player, PlayerMovement};
use crate::state::GameState;

/// Режим камеры.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CameraMode {
    /// Орбитальный обзор города (по умолчанию в меню).
    #[default]
    Orbit,
    /// Камера от третьего лица за главным героем.
    ThirdPerson,
}

/// Орбитальный rig (используется в режиме Orbit).
#[derive(Resource, Clone, Debug)]
pub struct CameraRig {
    pub focus: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub auto_orbit: bool,
    /// When true the camera ignores user input (used by CLI screenshots).
    pub locked: bool,
    pub fov_deg: f32,
}

impl Default for CameraRig {
    fn default() -> Self {
        Self {
            focus: Vec3::new(CITY_X, 4.0, CITY_Z + 10.0),
            yaw: 3.55,
            pitch: 0.48,
            distance: 330.0,
            auto_orbit: false,
            locked: false,
            fov_deg: 55.0,
        }
    }
}

impl CameraRig {
    pub fn eye(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let offset =
            Vec3::new(cp * self.yaw.sin(), self.pitch.sin(), cp * self.yaw.cos()) * self.distance;
        self.focus + offset
    }
}

/// Third-person камера: следует за спиной курьера с мягким демпфированием,
/// автовыравниванием при движении, смещением за плечо и динамическим FOV на беге.
#[derive(Resource, Clone, Debug)]
pub struct ThirdPersonRig {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub height: f32,
    pub shoulder_offset: f32,
    pub fov_deg: f32,
    current_fov: f32,
    clipped_distance: f32,
    smoothed_focus: Option<Vec3>,
    manual_cooldown: f32,
}

impl Default for ThirdPersonRig {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.22,
            distance: 4.2,
            height: 1.38,
            shoulder_offset: 0.35,
            fov_deg: 60.0,
            current_fov: 60.0,
            clipped_distance: 4.2,
            smoothed_focus: None,
            manual_cooldown: 0.0,
        }
    }
}

impl ThirdPersonRig {
    /// Сбрасывает сглаживание, чтобы при входе в режим камера сразу встала за спину.
    pub fn snap_next_frame(&mut self) {
        self.smoothed_focus = None;
        self.clipped_distance = self.distance;
        self.manual_cooldown = 0.0;
    }
}

/// Кратчайшая угловая разница в `[-PI, PI)`.
fn angle_diff(from: f32, to: f32) -> f32 {
    (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// Угол `yaw` камеры строго за спиной персонажа, смотрящего по `facing_yaw` (модель смотрит в `+Z`).
fn behind_yaw(facing_yaw: f32) -> f32 {
    facing_yaw + std::f32::consts::PI
}

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraMode>()
            .init_resource::<ThirdPersonRig>()
            .add_systems(Startup, setup_camera.in_set(SetupSet::Camera))
            .add_systems(Update, (camera_input, apply_camera).chain());
    }
}

fn setup_camera(mut commands: Commands, opts: Res<DevOptions>, state: Res<State<GameState>>) {
    let mut rig = CameraRig::default();
    if let Some(look) = opts.look {
        rig.focus = look;
    }
    if let Some(cam) = opts.cam {
        let offset = cam - rig.focus;
        let dist = offset.length().max(1.0);
        rig.distance = dist;
        rig.yaw = offset.x.atan2(offset.z);
        rig.pitch = (offset.y / dist).clamp(-1.45, 1.45).asin();
        rig.locked = true;
        rig.auto_orbit = false;
    } else if opts.look.is_some() {
        rig.locked = true;
    }
    if let Some(fov) = opts.fov {
        rig.fov_deg = fov.clamp(15.0, 110.0);
    }
    if opts.time.is_some() || opts.cam.is_some() {
        // Freeze the auto-orbit for reproducible captures unless asked otherwise.
        rig.auto_orbit = false;
    }
    if opts.auto_orbit && !rig.locked {
        rig.auto_orbit = true;
    }
    // The initial OnEnter(Menu) transition happens before Startup, so the
    // "attract mode" orbit for a menu start is enabled here.
    if *state.get() == GameState::Menu && !rig.locked {
        rig.auto_orbit = true;
    }
    let eye = rig.eye();
    let tf = Transform::from_translation(eye).looking_at(rig.focus, Vec3::Y);
    let fov = rig.fov_deg.to_radians();

    let mut cam = commands.spawn((
        Name::new("MainCamera"),
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb(0.02, 0.03, 0.05)),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov,
            near: CAMERA_NEAR,
            far: 20_000.0,
            ..default()
        }),
        // Physical atmosphere, sunlight in lux and filmic tone mapping (same look as
        // the donor project): real sky gradient, aerial haze, sun disk and IBL.
        AtmosphereSettings::default(),
        AtmosphereEnvironmentMapLight::default(),
        Exposure::SUNLIGHT,
        Tonemapping::AgX,
        Bloom::NATURAL,
        Msaa::Off,
        tf,
    ));
    // SSAO (storage textures + depth/normal prepass) и TAA (motion vectors + history)
    // ломают WebGPU-рендер в Safari, Firefox и мобильном Adreno 660 — оставляем только на native.
    #[cfg(not(target_arch = "wasm32"))]
    cam.insert((
        ScreenSpaceAmbientOcclusion {
            radius: 1.6,
            quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Medium,
            ..default()
        },
        TemporalAntiAliasing::default(),
    ));
    #[cfg(target_arch = "wasm32")]
    let _ = &mut cam;

    commands.insert_resource(rig);
}

#[allow(clippy::too_many_arguments)]
fn camera_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    state: Res<State<GameState>>,
    mobile: Option<Res<crate::folomkin::mobile::MobileInput>>,
    mut mode: ResMut<CameraMode>,
    mut rig: ResMut<CameraRig>,
    mut tp: ResMut<ThirdPersonRig>,
) {
    if rig.locked {
        return;
    }
    let dt = time.delta_secs().min(0.1);

    if *state.get() != GameState::Playing {
        // В меню только автооблёт.
        if rig.auto_orbit {
            rig.yaw += 0.055 * dt;
        }
        return;
    }

    // Переключение режима камеры: V.
    if keys.just_pressed(KeyCode::KeyV) {
        *mode = match *mode {
            CameraMode::Orbit => {
                tp.snap_next_frame();
                CameraMode::ThirdPerson
            }
            CameraMode::ThirdPerson => CameraMode::Orbit,
        };
        info!("camera: switched to {:?}", *mode);
    }

    match *mode {
        CameraMode::Orbit => {
            // Right mouse drag orbits around the focus.
            if buttons.pressed(MouseButton::Right) {
                let d = motion.delta;
                rig.yaw -= d.x * 0.0032;
                rig.pitch = (rig.pitch - d.y * 0.0032).clamp(0.05, 1.5);
            }

            // Wheel zoom.
            if scroll.delta.y.abs() > 0.001 {
                rig.distance = (rig.distance * (1.0 - scroll.delta.y * 0.0013)).clamp(10.0, 1100.0);
            }

            // Rotation with Q / E.
            let rot_speed = 1.1;
            if keys.pressed(KeyCode::KeyQ) {
                rig.yaw += rot_speed * dt;
            }
            if keys.pressed(KeyCode::KeyE) {
                rig.yaw -= rot_speed * dt;
            }

            if keys.just_pressed(KeyCode::KeyR) {
                let preserve_lock = rig.locked;
                *rig = CameraRig::default();
                rig.locked = preserve_lock;
            }

            if keys.just_pressed(KeyCode::Space) {
                rig.auto_orbit = !rig.auto_orbit;
            }

            if rig.auto_orbit {
                rig.yaw += 0.055 * dt;
            }
        }
        CameraMode::ThirdPerson => {
            tp.manual_cooldown = (tp.manual_cooldown - dt).max(0.0);

            // Вращение камеры вокруг курьера с зажатой ПКМ (или ЛКМ на десктопе).
            let allow_lmb = !mobile.as_deref().is_some_and(|m| m.suppress_mouse_camera());
            if buttons.pressed(MouseButton::Right)
                || (allow_lmb && buttons.pressed(MouseButton::Left))
            {
                let d = motion.delta;
                if d != Vec2::ZERO {
                    tp.yaw -= d.x * 0.0045;
                    tp.pitch = (tp.pitch + d.y * 0.0045).clamp(-0.18, 1.15);
                    tp.manual_cooldown = 1.2;
                }
            }

            // Поворот камеры клавишами Q / E (удобно на тачпаде).
            let rot_speed = 1.8;
            if keys.pressed(KeyCode::KeyQ) {
                tp.yaw += rot_speed * dt;
                tp.manual_cooldown = 1.2;
            }
            if keys.pressed(KeyCode::KeyE) {
                tp.yaw -= rot_speed * dt;
                tp.manual_cooldown = 1.2;
            }

            // R — быстро вернуть камеру ровно за спину.
            if keys.just_pressed(KeyCode::KeyR) {
                tp.pitch = 0.22;
                tp.distance = 4.2;
                tp.manual_cooldown = 0.0;
            }

            // Колесо — дистанция до курьера.
            if scroll.delta.y.abs() > 0.001 {
                tp.distance = (tp.distance * (1.0 - scroll.delta.y * 0.0013)).clamp(2.2, 12.0);
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn apply_camera(
    time: Res<Time>,
    mode: Res<CameraMode>,
    rig: Res<CameraRig>,
    mut tp: ResMut<ThirdPersonRig>,
    mobile: Option<Res<crate::folomkin::mobile::MobileInput>>,
    colliders: Option<Res<crate::folomkin::collisions::WorldColliders>>,
    player_q: Query<(&Transform, &PlayerMovement), (With<Player>, Without<Camera3d>)>,
    mut cam_q: Query<(&mut Transform, &mut Projection), (With<Camera3d>, Without<Player>)>,
) {
    let Ok((mut tf, mut proj)) = cam_q.single_mut() else {
        return;
    };
    let dt = time.delta_secs().min(0.1);

    match *mode {
        CameraMode::Orbit => {
            let eye = rig.eye();
            *tf = Transform::from_translation(eye).looking_at(rig.focus, Vec3::Y);
            if let Projection::Perspective(p) = &mut *proj {
                let want = rig.fov_deg.to_radians();
                if (p.fov - want).abs() > 1e-4 {
                    p.fov = want;
                }
            }
        }
        CameraMode::ThirdPerson => {
            if let Ok((player_tf, movement)) = player_q.single() {
                let player_pos = player_tf.translation;
                let fwd = player_tf.rotation * Vec3::Z;
                let facing_yaw = fwd.x.atan2(fwd.z);

                let focus = match tp.smoothed_focus {
                    None => {
                        tp.yaw = behind_yaw(facing_yaw);
                        tp.smoothed_focus = Some(player_pos);
                        player_pos
                    }
                    Some(prev) => {
                        // Плавное автовыравнивание за спину при движении вперёд/вбок
                        // (не крутит камеру при шаге назад к камере и после ручного обзора).
                        let cam_fwd = Vec3::new(-tp.yaw.sin(), 0.0, -tp.yaw.cos());
                        let is_mobile = mobile.as_deref().is_some_and(|m| m.is_mobile);
                        if movement.speed > 0.1
                            && tp.manual_cooldown <= 0.0
                            && fwd.dot(cam_fwd) > -0.35
                        {
                            let rate = if is_mobile { 1.45 } else { 2.8 };
                            let align = 1.0 - (-rate * dt).exp();
                            tp.yaw += angle_diff(tp.yaw, behind_yaw(facing_yaw)) * align;
                        }
                        let next = prev.lerp(player_pos, 1.0 - (-10.0 * dt).exp());
                        tp.smoothed_focus = Some(next);
                        next
                    }
                };

                // Вектор вправо и вперёд камеры в горизонтальной плоскости (в портрете центрируем курьера).
                let right = Vec3::new(tp.yaw.cos(), 0.0, -tp.yaw.sin());
                let cam_fwd = Vec3::new(-tp.yaw.sin(), 0.0, -tp.yaw.cos());
                let shoulder = if mobile
                    .as_deref()
                    .is_some_and(|m| m.is_mobile && m.is_portrait)
                {
                    0.0
                } else {
                    tp.shoulder_offset
                };
                let pivot = focus + Vec3::Y * tp.height + right * shoulder;

                let cp = tp.pitch.cos();
                let dir_unit = Vec3::new(cp * tp.yaw.sin(), tp.pitch.sin(), cp * tp.yaw.cos());
                let desired_eye = pivot + dir_unit * tp.distance;
                let target_dist = if let Some(col) = colliders.as_deref() {
                    let frac = col.clip_camera_ray(
                        Vec2::new(focus.x, focus.z),
                        Vec2::new(desired_eye.x, desired_eye.z),
                    );
                    tp.distance * frac
                } else {
                    tp.distance
                };
                // Пружина: быстро притягиваем при стене, плавно отпускаем на просторе.
                let k = if target_dist < tp.clipped_distance {
                    24.0
                } else {
                    7.0
                };
                tp.clipped_distance +=
                    (target_dist - tp.clipped_distance) * (1.0 - (-k * dt).exp());

                let mut eye = pivot + dir_unit * tp.clipped_distance;
                // Камера не проваливается под землю при низком угле обзора.
                eye.y = eye.y.max(focus.y + 0.45);

                // Точка взгляда чуть впереди курьера, чтобы дорога и город были хорошо видны.
                let look_at = pivot + cam_fwd * 1.2;
                *tf = Transform::from_translation(eye).looking_at(look_at, Vec3::Y);

                // Динамический FOV: +6° при беге (Shift) для ощущения скорости.
                let target_fov = if movement.speed > 4.0 {
                    tp.fov_deg + 6.0
                } else {
                    tp.fov_deg
                };
                tp.current_fov += (target_fov - tp.current_fov) * (1.0 - (-6.0 * dt).exp());
                if let Projection::Perspective(p) = &mut *proj {
                    let want = tp.current_fov.to_radians();
                    if (p.fov - want).abs() > 1e-4 {
                        p.fov = want;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn angle_diff_wraps_shortest_path() {
        assert!((angle_diff(0.0, 0.25) - 0.25).abs() < 1e-5);
        assert!((angle_diff(PI - 0.1, -PI + 0.1) - 0.2).abs() < 1e-5);
        assert!((angle_diff(-PI + 0.1, PI - 0.1) + 0.2).abs() < 1e-5);
    }

    #[test]
    fn behind_yaw_points_opposite_facing() {
        // Модель смотрит в -Z (facing_yaw = PI) → камера за спиной в +Z (yaw = 2*PI ≡ 0).
        let yaw = behind_yaw(PI);
        assert!(yaw.sin().abs() < 1e-5);
        assert!((yaw.cos() - 1.0).abs() < 1e-5);
    }
}
