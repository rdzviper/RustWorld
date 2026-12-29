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
use super::{ActiveModal, ShiftState};

pub const MOBILE_MAX_WIDTH: f32 = 820.0;
pub const MOBILE_MAX_HEIGHT: f32 = 520.0;

pub const JOYSTICK_MAX_RADIUS: f32 = 64.0;
pub const JOYSTICK_DEADZONE: f32 = 10.0;
pub const JOYSTICK_SHOW_THRESHOLD: f32 = 6.0;
pub const JOYSTICK_SPRINT_RATIO: f32 = 0.75;

const RING_SIZE: f32 = JOYSTICK_MAX_RADIUS * 2.0;
const KNOB_SIZE: f32 = 52.0;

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
    /// Однокадровый импульс экранной кнопки действия (аналог `E`).
    pub action_pressed: bool,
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
            action_pressed: false,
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

    fn reset_joystick(&mut self) {
        self.active_touch = None;
        self.move_dir = Vec2::ZERO;
        self.walk_scale = 0.0;
        self.sprinting = false;
        self.joystick_visible = false;
    }
}

/// Определяет `(is_mobile, is_portrait)` по логическому размеру окна и наличию тача.
pub fn detect_mobile_mode(width: f32, height: f32, touch_seen: bool) -> (bool, bool) {
    let is_mobile = touch_seen || width < MOBILE_MAX_WIDTH || height < MOBILE_MAX_HEIGHT;
    let is_portrait = height >= width;
    (is_mobile, is_portrait)
}

/// Чистая математика плавающего джойстика: возвращает
/// `(new_origin, move_dir, sprinting, walk_scale, ring_visible)`.
pub fn eval_joystick(origin: Vec2, current: Vec2) -> (Vec2, Vec2, bool, f32, bool) {
    let mut delta = current - origin;
    let mut new_origin = origin;
    let len = delta.length();
    if len > JOYSTICK_MAX_RADIUS {
        let dir = delta / len;
        new_origin = current - dir * JOYSTICK_MAX_RADIUS;
        delta = dir * JOYSTICK_MAX_RADIUS;
    }
    let clamped_len = delta.length();
    let visible = clamped_len >= JOYSTICK_SHOW_THRESHOLD;
    if clamped_len <= JOYSTICK_DEADZONE {
        return (new_origin, Vec2::ZERO, false, 0.0, visible);
    }
    let dir = delta / clamped_len;
    let ratio = (clamped_len / JOYSTICK_MAX_RADIUS).clamp(0.0, 1.0);
    let sprinting = ratio >= JOYSTICK_SPRINT_RATIO;
    let walk_scale = if sprinting {
        1.0
    } else {
        let span = (JOYSTICK_MAX_RADIUS * JOYSTICK_SPRINT_RATIO - JOYSTICK_DEADZONE).max(1.0);
        let t = ((clamped_len - JOYSTICK_DEADZONE) / span).clamp(0.0, 1.0);
        0.55 + 0.45 * t
    };
    (new_origin, dir, sprinting, walk_scale, visible)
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
    touches: Res<Touches>,
    state: Res<State<GameState>>,
    shift: Res<ShiftState>,
    dubrovka: Res<DubrovkaMission>,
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
        if let Some(id) = mobile.active_touch {
            if let Some(t) = touches.get_pressed(id) {
                mobile.current = t.position();
                let (new_origin, dir, sprinting, walk_scale, vis) =
                    eval_joystick(mobile.origin, mobile.current);
                mobile.origin = new_origin;
                mobile.move_dir = dir;
                mobile.sprinting = sprinting;
                mobile.walk_scale = walk_scale;
                mobile.joystick_visible = vis;
            } else {
                mobile.reset_joystick();
            }
        }

        // 2. Захват нового пальца, если он не попал по кнопке UI или верхней полосе HUD.
        if mobile.active_touch.is_none() {
            let any_btn_pressed = pressed_btns.iter().any(|p| p.is_some());
            if !any_btn_pressed {
                let top_safe = if mobile.is_portrait { 142.0 } else { 58.0 };
                let action_visible = mobile.is_mobile
                    && shift.modal == ActiveModal::None
                    && (shift.near_shop || shift.near_order || dubrovka.near_pavilion.is_some());
                let vp = mobile.viewport;

                for t in touches.iter_just_pressed() {
                    let pos = t.position();
                    if pos.y < top_safe {
                        continue;
                    }
                    if action_visible && pos.x > vp.x - 180.0 && pos.y > vp.y - 105.0 {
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
            let delta = (mobile.current - mobile.origin).clamp_length_max(JOYSTICK_MAX_RADIUS);
            let knob_pos = mobile.origin + delta;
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joystick_deadzone_and_walk_vs_sprint_thresholds() {
        let origin = Vec2::new(200.0, 400.0);
        // Внутри мёртвой зоны (8 px) — нет движения, кольцо уже видно.
        let (_, dir, sprint, scale, vis) = eval_joystick(origin, origin + Vec2::new(0.0, -8.0));
        assert_eq!(dir, Vec2::ZERO);
        assert!(!sprint);
        assert_eq!(scale, 0.0);
        assert!(vis);

        // Умеренное отклонение (28 px, ~44%) — плавная ходьба без бега.
        let (_, dir, sprint, scale, vis) = eval_joystick(origin, origin + Vec2::new(0.0, -28.0));
        assert!((dir - Vec2::new(0.0, -1.0)).length() < 1e-4);
        assert!(!sprint);
        assert!(scale > 0.55 && scale < 1.0);
        assert!(vis);

        // Сильное отклонение (52 px, >75%) — бег.
        let (_, dir, sprint, scale, _) = eval_joystick(origin, origin + Vec2::new(52.0, 0.0));
        assert!((dir - Vec2::new(1.0, 0.0)).length() < 1e-4);
        assert!(sprint);
        assert!((scale - 1.0).abs() < 1e-4);
    }

    #[test]
    fn joystick_floating_anchor_follows_far_drag() {
        let origin = Vec2::new(100.0, 100.0);
        let far = Vec2::new(220.0, 100.0); // 120 px > 64 px
        let (new_origin, dir, sprint, _, _) = eval_joystick(origin, far);
        assert!((new_origin.x - (220.0 - JOYSTICK_MAX_RADIUS)).abs() < 1e-3);
        assert!((far - new_origin).length() <= JOYSTICK_MAX_RADIUS + 1e-3);
        assert!((dir - Vec2::X).length() < 1e-4);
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
