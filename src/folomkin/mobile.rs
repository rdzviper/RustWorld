//! Мобильный режим, адаптация системных панелей `ui.rs` и плавающий виртуальный джойстик
//! (управление одним пальцем: лёгкое отклонение — шаг, ≥75% — бег).
//!
//! Изолированный модуль форка (`MANIFEST.md`). На десктопе (ширина ≥ 820, высота ≥ 520,
//! без сенсорного ввода) полностью неактивен и не меняет классический UI.

use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;
use bevy::window::PrimaryWindow;

use crate::state::GameState;
use crate::ui::{ClockPanel, ClockText, FpsPanel, HintsPanel, PhaseText, SpeedText};

use super::dubrovka::DubrovkaMission;
use super::teamlead::TeamleadMission;
use super::{ActiveModal, ShiftState};

pub const MOBILE_MAX_WIDTH: f32 = 820.0;
pub const MOBILE_MAX_HEIGHT: f32 = 520.0;

pub const JOYSTICK_MAX_RADIUS: f32 = 105.0;
pub const JOYSTICK_ANCHOR_SLIDE: f32 = 135.0;
pub const JOYSTICK_DEADZONE: f32 = 16.0;
pub const JOYSTICK_SHOW_THRESHOLD: f32 = 10.0;
pub const JOYSTICK_SPRINT_RATIO: f32 = 0.82;

const VISUAL_RADIUS: f32 = 68.0;
const RING_SIZE: f32 = VISUAL_RADIUS * 2.0;
const KNOB_SIZE: f32 = 50.0;

#[derive(Resource, Debug)]
pub struct MobileInput {
    pub is_mobile: bool,
    pub is_portrait: bool,
    pub touch_seen: bool,
    pub viewport: Vec2,
    pub active_touch: Option<u64>,
    pub origin: Vec2,
    pub current: Vec2,
    pub move_dir: Vec2,
    pub walk_scale: f32,
    pub sprinting: bool,
    pub joystick_visible: bool,
    smoothed_stick: Vec2,
    /// Однокадровый импульс экранной кнопки действия (аналог `E`).
    pub action_pressed: bool,
    /// Однокадровый импульс мобильной кнопки «Отлить» (аналог `F`).
    pub pee_pressed: bool,
    last_logged_mode: Option<(bool, bool)>,
}

impl Default for MobileInput {
    fn default() -> Self {
        Self {
            is_mobile: false,
            is_portrait: false,
            touch_seen: false,
            viewport: Vec2::new(1600.0, 900.0),
            active_touch: None,
            origin: Vec2::ZERO,
            current: Vec2::ZERO,
            move_dir: Vec2::ZERO,
            walk_scale: 0.0,
            sprinting: false,
            joystick_visible: false,
            smoothed_stick: Vec2::ZERO,
            action_pressed: false,
            pee_pressed: false,
            last_logged_mode: None,
        }
    }
}

impl MobileInput {
    /// Подавляет вращение камеры от синтетических ЛКМ-событий при сенсорном вводе.
    pub fn suppress_mouse_camera(&self) -> bool {
        self.touch_seen || self.active_touch.is_some()
    }

    pub fn consume_action(&mut self) -> bool {
        if self.action_pressed {
            self.action_pressed = false;
            true
        } else {
            false
        }
    }

    pub fn consume_pee(&mut self) -> bool {
        if self.pee_pressed {
            self.pee_pressed = false;
            true
        } else {
            false
        }
    }

    fn reset_joystick(&mut self) {
        self.active_touch = None;
        self.move_dir = Vec2::ZERO;
        self.walk_scale = 0.0;
        self.sprinting = false;
        self.joystick_visible = false;
        self.smoothed_stick = Vec2::ZERO;
    }
}

/// Определяет `(is_mobile, is_portrait)` по логическому размеру окна и наличию тача.
pub fn detect_mobile_mode(width: f32, height: f32, touch_seen: bool) -> (bool, bool) {
    let is_mobile = touch_seen || width < MOBILE_MAX_WIDTH || height < MOBILE_MAX_HEIGHT;
    let is_portrait = height >= width;
    (is_mobile, is_portrait)
}

/// Чистая математика плавающего джойстика: возвращает
/// `(new_origin, raw_stick_in_unit_circle, sprinting, walk_scale, ring_visible)`.
pub fn eval_joystick(origin: Vec2, current: Vec2) -> (Vec2, Vec2, bool, f32, bool) {
    let mut delta = current - origin;
    let mut new_origin = origin;
    let len = delta.length();
    // Подтягиваем центр только при сильном уводе пальца, чтобы мелкое дрожание не сбивало якорь.
    if len > JOYSTICK_ANCHOR_SLIDE {
        let dir = delta / len;
        new_origin = current - dir * JOYSTICK_ANCHOR_SLIDE;
        delta = dir * JOYSTICK_ANCHOR_SLIDE;
    }
    let eff_len = delta.length().min(JOYSTICK_MAX_RADIUS);
    let visible = delta.length() >= JOYSTICK_SHOW_THRESHOLD;
    if eff_len <= JOYSTICK_DEADZONE {
        return (new_origin, Vec2::ZERO, false, 0.0, visible);
    }
    let dir = delta.normalize_or_zero();
    let ratio = (eff_len / JOYSTICK_MAX_RADIUS).clamp(0.0, 1.0);
    let sprinting = ratio >= JOYSTICK_SPRINT_RATIO;
    let walk_scale = if sprinting {
        1.0
    } else {
        let span = (JOYSTICK_MAX_RADIUS * JOYSTICK_SPRINT_RATIO - JOYSTICK_DEADZONE).max(1.0);
        let t = ((eff_len - JOYSTICK_DEADZONE) / span).clamp(0.0, 1.0);
        // Мягкая квадратичная кривая: лёгкий сдвиг — аккуратный шаг, без рывков.
        0.30 + 0.70 * t * t
    };
    (new_origin, dir * ratio, sprinting, walk_scale, visible)
}

#[derive(Component)]
pub struct JoystickRing;

#[derive(Component)]
pub struct JoystickKnob;

#[derive(Component)]
pub struct JoystickSprintTag;

/// Спавн визуализации плавающего джойстика (кольцо, ручка и бейдж `БЕГ`).
pub fn spawn_joystick_ui(mut commands: Commands, assets: Res<AssetServer>) {
    let font_bold = assets.load("fonts/DejaVuSans-Bold.ttf");

    commands
        .spawn((
            Name::new("MobileJoystickRing"),
            JoystickRing,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                left: px(0.0),
                top: px(0.0),
                width: px(RING_SIZE),
                height: px(RING_SIZE),
                border: UiRect::all(px(3.0)),
                border_radius: BorderRadius::all(px(999.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexStart,
                ..default()
            },
            BackgroundColor(Color::srgba(0.10, 0.16, 0.26, 0.24)),
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.55)),
        ))
        .with_children(|ring| {
            ring.spawn((
                JoystickSprintTag,
                Visibility::Hidden,
                Node {
                    margin: UiRect::top(px(-24.0)),
                    padding: UiRect::axes(px(8.0), px(2.0)),
                    border_radius: BorderRadius::all(px(8.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.95, 0.46, 0.08, 0.92)),
            ))
            .with_children(|b| {
                b.spawn((
                    Text::new("БЕГ"),
                    TextFont {
                        font: font_bold.into(),
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });
        });

    commands.spawn((
        Name::new("MobileJoystickKnob"),
        JoystickKnob,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            left: px(0.0),
            top: px(0.0),
            width: px(KNOB_SIZE),
            height: px(KNOB_SIZE),
            border: UiRect::all(px(2.5)),
            border_radius: BorderRadius::all(px(999.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.48)),
        BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.85)),
    ));
}

/// Обновляет детекцию мобильного режима/ориентации и состояние плавающего джойстика.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_mobile_input(
    time: Res<Time>,
    touches: Res<Touches>,
    state: Res<State<GameState>>,
    shift: Res<ShiftState>,
    dubrovka: Res<DubrovkaMission>,
    teamlead: Res<TeamleadMission>,
    mut mobile: ResMut<MobileInput>,
    windows: Query<&Window, With<PrimaryWindow>>,
    pressed_btns: Query<Option<&Pressed>, With<Button>>,
    mut ring_q: Query<
        (&mut Node, &mut Visibility, &mut BackgroundColor, &mut BorderColor),
        (With<JoystickRing>, Without<JoystickKnob>, Without<JoystickSprintTag>),
    >,
    mut knob_q: Query<
        (&mut Node, &mut Visibility, &mut BackgroundColor, &mut BorderColor),
        (With<JoystickKnob>, Without<JoystickRing>, Without<JoystickSprintTag>),
    >,
    mut sprint_tag_q: Query<
        &mut Visibility,
        (With<JoystickSprintTag>, Without<JoystickRing>, Without<JoystickKnob>),
    >,
) {
    if touches.iter().next().is_some() || touches.iter_just_pressed().next().is_some() {
        mobile.touch_seen = true;
    }

    if let Ok(win) = windows.single() {
        let w = win.width().max(1.0);
        let h = win.height().max(1.0);
        mobile.viewport = Vec2::new(w, h);
        let (is_mobile, is_portrait) = detect_mobile_mode(w, h, mobile.touch_seen);
        mobile.is_mobile = is_mobile;
        mobile.is_portrait = is_portrait;
        if mobile.last_logged_mode != Some((is_mobile, is_portrait)) {
            mobile.last_logged_mode = Some((is_mobile, is_portrait));
            let label = if !is_mobile {
                "desktop"
            } else if is_portrait {
                "mobile-portrait"
            } else {
                "mobile-landscape"
            };
            info!("folomkin/mobile: mode -> {label} ({w:.0}x{h:.0})");
        }
    }

    let can_drive = *state.get() == GameState::Playing && !shift.movement_locked();
    if !can_drive {
        mobile.reset_joystick();
    } else {
        // 1. Обновление активного пальца или его отпускание.
        let dt = time.delta_secs().min(0.1);
        if let Some(id) = mobile.active_touch {
            if let Some(t) = touches.get_pressed(id) {
                mobile.current = t.position();
                let (new_origin, raw_stick, sprinting, walk_scale, vis) =
                    eval_joystick(mobile.origin, mobile.current);
                mobile.origin = new_origin;
                // Экспоненциальное сглаживание вектора убирает дрожание пальца и резкие рывки.
                let smooth_alpha = 1.0 - (-9.0 * dt).exp();
                mobile.smoothed_stick = mobile.smoothed_stick.lerp(raw_stick, smooth_alpha);
                if raw_stick == Vec2::ZERO || mobile.smoothed_stick.length() < 0.06 {
                    mobile.move_dir = Vec2::ZERO;
                    mobile.walk_scale = 0.0;
                    mobile.sprinting = false;
                } else {
                    mobile.move_dir = mobile.smoothed_stick.normalize_or_zero();
                    mobile.walk_scale = walk_scale;
                    mobile.sprinting = sprinting;
                }
                mobile.joystick_visible = vis;
            } else {
                mobile.reset_joystick();
            }
        }

        // 2. Захват нового пальца, если он не попал по кнопке UI или верхней полосе HUD.
        if mobile.active_touch.is_none() {
            let any_btn_pressed = pressed_btns.iter().any(|p| p.is_some());
            if !any_btn_pressed {
                let top_safe = if mobile.is_portrait { 162.0 } else { 58.0 };
                let action_visible = mobile.is_mobile
                    && shift.modal == ActiveModal::None
                    && (shift.near_shop
                        || shift.near_order
                        || dubrovka.near_pavilion.is_some()
                        || teamlead.near_home);
                let vp = mobile.viewport;

                for t in touches.iter_just_pressed() {
                    let pos = t.position();
                    if pos.y < top_safe {
                        continue;
                    }
                    if action_visible && pos.x > vp.x - 180.0 && pos.y > vp.y - 105.0 {
                        continue;
                    }
                    // Не захватываем джойстик при тапе по мобильной кнопке «Отлить».
                    if mobile.is_mobile
                        && shift.modal == ActiveModal::None
                        && pos.x > vp.x - 145.0
                        && pos.y > vp.y - 160.0
                        && pos.y < vp.y - 80.0
                    {
                        continue;
                    }
                    mobile.active_touch = Some(t.id());
                    mobile.origin = pos;
                    mobile.current = pos;
                    mobile.move_dir = Vec2::ZERO;
                    mobile.walk_scale = 0.0;
                    mobile.sprinting = false;
                    mobile.joystick_visible = false;
                    break;
                }
            }
        }
    }

    // 3. Обновление визуализации джойстика.
    let show = can_drive && mobile.active_touch.is_some() && mobile.joystick_visible;
    let disp = if show { Display::Flex } else { Display::None };
    let vis = if show {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };

    let (ring_bg, ring_border, knob_bg, knob_border) = if mobile.sprinting {
        (
            Color::srgba(0.95, 0.45, 0.08, 0.28),
            Color::srgba(1.0, 0.68, 0.18, 0.95),
            Color::srgba(1.0, 0.62, 0.16, 0.85),
            Color::WHITE,
        )
    } else {
        (
            Color::srgba(0.10, 0.16, 0.26, 0.24),
            Color::srgba(1.0, 1.0, 1.0, 0.55),
            Color::srgba(1.0, 1.0, 1.0, 0.48),
            Color::srgba(1.0, 1.0, 1.0, 0.85),
        )
    };

    if let Ok((mut node, mut v, mut bg, mut border)) = ring_q.single_mut() {
        node.display = disp;
        *v = vis;
        if show {
            node.left = px(mobile.origin.x - RING_SIZE * 0.5);
            node.top = px(mobile.origin.y - RING_SIZE * 0.5);
            bg.0 = ring_bg;
            *border = BorderColor::all(ring_border);
        }
    }

    if let Ok((mut node, mut v, mut bg, mut border)) = knob_q.single_mut() {
        node.display = disp;
        *v = vis;
        if show {
            let raw_delta = mobile.current - mobile.origin;
            let frac = (raw_delta.length() / JOYSTICK_MAX_RADIUS).clamp(0.0, 1.0);
            let knob_pos = mobile.origin + raw_delta.normalize_or_zero() * (frac * VISUAL_RADIUS);
            node.left = px(knob_pos.x - KNOB_SIZE * 0.5);
            node.top = px(knob_pos.y - KNOB_SIZE * 0.5);
            bg.0 = knob_bg;
            *border = BorderColor::all(knob_border);
        }
    }

    if let Ok(mut v) = sprint_tag_q.single_mut() {
        *v = if show && mobile.sprinting {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

/// Адаптирует системные панели из `src/ui.rs` (`HintsPanel`, `ClockPanel`, `FpsPanel`)
/// под мобильный режим без раздувания диффа в `src/ui.rs`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn adapt_base_ui_for_mobile(
    mobile: Res<MobileInput>,
    mut hints_q: Query<
        &mut Node,
        (
            With<HintsPanel>,
            Without<ClockPanel>,
            Without<FpsPanel>,
            Without<PhaseText>,
            Without<SpeedText>,
        ),
    >,
    mut clock_panel_q: Query<
        &mut Node,
        (
            With<ClockPanel>,
            Without<HintsPanel>,
            Without<FpsPanel>,
            Without<PhaseText>,
            Without<SpeedText>,
        ),
    >,
    mut fps_panel_q: Query<
        (&mut Node, &mut TextFont),
        (
            With<FpsPanel>,
            Without<HintsPanel>,
            Without<ClockPanel>,
            Without<PhaseText>,
            Without<SpeedText>,
            Without<ClockText>,
        ),
    >,
    mut clock_text_q: Query<&mut TextFont, (With<ClockText>, Without<FpsPanel>)>,
    mut phase_q: Query<
        &mut Node,
        (
            With<PhaseText>,
            Without<HintsPanel>,
            Without<ClockPanel>,
            Without<FpsPanel>,
            Without<SpeedText>,
        ),
    >,
    mut speed_q: Query<
        &mut Node,
        (
            With<SpeedText>,
            Without<HintsPanel>,
            Without<ClockPanel>,
            Without<FpsPanel>,
            Without<PhaseText>,
        ),
    >,
) {
    let want_hints = if mobile.is_mobile {
        Display::None
    } else {
        Display::Flex
    };
    if let Ok(mut n) = hints_q.single_mut()
        && n.display != want_hints
    {
        n.display = want_hints;
    }

    let want_sub = if mobile.is_mobile {
        Display::None
    } else {
        Display::Flex
    };
    if let Ok(mut n) = phase_q.single_mut()
        && n.display != want_sub
    {
        n.display = want_sub;
    }
    if let Ok(mut n) = speed_q.single_mut()
        && n.display != want_sub
    {
        n.display = want_sub;
    }

    if let Ok(mut n) = clock_panel_q.single_mut() {
        if mobile.is_mobile {
            n.left = px(62.0);
            n.top = px(10.0);
            n.padding = UiRect::axes(px(12.0), px(7.0));
            n.border_radius = BorderRadius::all(px(12.0));
        } else {
            n.left = px(22.0);
            n.top = px(20.0);
            n.padding = UiRect::axes(px(20.0), px(12.0));
            n.border_radius = BorderRadius::all(px(16.0));
        }
    }

    if let Ok(mut font) = clock_text_q.single_mut() {
        font.font_size = FontSize::Px(if mobile.is_mobile { 18.0 } else { 42.0 });
    }

    if let Ok((mut n, mut font)) = fps_panel_q.single_mut() {
        if mobile.is_mobile && mobile.is_portrait {
            n.left = Val::Auto;
            n.right = px(10.0);
            n.top = px(10.0);
            n.padding = UiRect::axes(px(9.0), px(7.0));
            font.font_size = FontSize::Px(12.0);
        } else if mobile.is_mobile {
            n.left = px(10.0);
            n.right = Val::Auto;
            n.top = px(54.0);
            n.padding = UiRect::axes(px(8.0), px(4.0));
            font.font_size = FontSize::Px(11.5);
        } else {
            n.left = Val::Auto;
            n.right = px(22.0);
            n.top = px(20.0);
            n.padding = UiRect::axes(px(12.0), px(6.0));
            font.font_size = FontSize::Px(14.0);
        }
    }
}

/// Очищает однокадровые импульсы экранных кнопок в конце цепочки систем `FolomkinGamePlugin`.
pub fn clear_mobile_pulses(mut mobile: ResMut<MobileInput>) {
    mobile.action_pressed = false;
    mobile.pee_pressed = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joystick_deadzone_and_walk_vs_sprint_thresholds() {
        let origin = Vec2::new(200.0, 400.0);
        // Внутри мёртвой зоны (12 px) — нет движения, кольцо уже видно.
        let (_, stick, sprint, scale, vis) = eval_joystick(origin, origin + Vec2::new(0.0, -12.0));
        assert_eq!(stick, Vec2::ZERO);
        assert!(!sprint);
        assert_eq!(scale, 0.0);
        assert!(vis);

        // Умеренное отклонение (50 px, ~48%) — плавная ходьба без бега.
        let (_, stick, sprint, scale, vis) = eval_joystick(origin, origin + Vec2::new(0.0, -50.0));
        assert!((stick.normalize() - Vec2::new(0.0, -1.0)).length() < 1e-4);
        assert!(!sprint);
        assert!(scale >= 0.30 && scale < 1.0);
        assert!(vis);

        // Сильное отклонение (92 px, >82%) — бег.
        let (_, stick, sprint, scale, _) = eval_joystick(origin, origin + Vec2::new(92.0, 0.0));
        assert!((stick.normalize() - Vec2::new(1.0, 0.0)).length() < 1e-4);
        assert!(sprint);
        assert!((scale - 1.0).abs() < 1e-4);
    }

    #[test]
    fn joystick_floating_anchor_follows_far_drag() {
        let origin = Vec2::new(100.0, 100.0);
        let far = Vec2::new(300.0, 100.0); // 200 px > 135 px
        let (new_origin, stick, sprint, _, _) = eval_joystick(origin, far);
        assert!((new_origin.x - (300.0 - JOYSTICK_ANCHOR_SLIDE)).abs() < 1e-3);
        assert!((far - new_origin).length() <= JOYSTICK_ANCHOR_SLIDE + 1e-3);
        assert!((stick.normalize() - Vec2::X).length() < 1e-4);
        assert!(sprint);
    }

    #[test]
    fn detects_mobile_portrait_landscape_and_desktop() {
        assert_eq!(detect_mobile_mode(390.0, 844.0, false), (true, true));
        assert_eq!(detect_mobile_mode(844.0, 390.0, false), (true, false));
        assert_eq!(detect_mobile_mode(1600.0, 900.0, false), (false, false));
        assert_eq!(detect_mobile_mode(1280.0, 800.0, true), (true, false));
    }
}
