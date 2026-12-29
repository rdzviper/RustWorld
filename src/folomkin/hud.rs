//! HUD, навигатор, меню «Пятёрочки» и экран Game Over для «Folomkin Life».

use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::ui_widgets::{Activate, Button};

use crate::camera::ThirdPersonRig;
use crate::player::Player;
use crate::state::GameState;
use crate::ui::HudPrefs;

use super::orders::{ActiveOrder, OrderStage, OrderTier};
use super::shop::{SHOP_ENTRANCE, SNACKS, buy_snack};
use super::storage::DostavistaProfile;
use super::{ShiftState, restart_shift};

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
    GameplayHud,
    BuffBadge,
    PromptBox,
    ToastBox,
    ShopModal,
    GameOverModal,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum HudSlot {
    OrderLine,
    ShopLine,
    Rating,
    Rank,
    Money,
    SatietyText,
    BuffText,
    PromptText,
    ToastText,
    ShopBalance,
    GameOverStats,
}

#[derive(Component)]
pub struct SatietyFill;

#[derive(Component)]
struct SnackButton(usize);

const PANEL_BG: Color = Color::srgba(0.035, 0.055, 0.09, 0.72);
const TEXT_MAIN: Color = Color::srgb(0.98, 0.96, 0.90);
const TEXT_SOFT: Color = Color::srgb(0.80, 0.86, 0.93);
const GOLD: Color = Color::srgb(1.0, 0.84, 0.28);
const GREEN: Color = Color::srgb(0.32, 0.92, 0.48);
const RED: Color = Color::srgb(0.96, 0.28, 0.26);
const CYAN: Color = Color::srgb(0.35, 0.82, 1.0);

/// Стрелка направления на цель относительно взгляда камеры.
fn compass_arrow(cam_fwd_xz: Vec2, cam_right_xz: Vec2, to_target_xz: Vec2) -> &'static str {
    let len = to_target_xz.length();
    if len < 0.5 {
        return "•";
    }
    let dir = to_target_xz / len;
    let f = dir.dot(cam_fwd_xz);
    let r = dir.dot(cam_right_xz);
    let angle = r.atan2(f); // 0 = прямо, +PI/2 = справа, -PI/2 = слева
    let oct = ((angle + std::f32::consts::PI / 8.0).rem_euclid(std::f32::consts::TAU)
        / (std::f32::consts::TAU / 8.0)) as usize;
    match oct % 8 {
        0 => "↑",
        1 => "↗",
        2 => "→",
        3 => "↘",
        4 => "↓",
        5 => "↙",
        6 => "←",
        _ => "↖",
    }
}

fn fmt_timer(secs: f32) -> String {
    let s = secs.ceil().max(0.0) as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

pub fn setup_gameplay_hud(mut commands: Commands, assets: Res<AssetServer>) {
    let font_reg = assets.load("fonts/DejaVuSans.ttf");
    let font_bold = assets.load("fonts/DejaVuSans-Bold.ttf");

    // ---- 1. Верх-центр: навигатор заказа и «Пятёрочки» -----------------------
    commands
        .spawn((
            Name::new("FolomkinNavigator"),
            PanelKind::GameplayHud,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                top: px(16.0),
                left: percent(25.0),
                width: percent(50.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    padding: UiRect::axes(px(22.0), px(10.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(4.0),
                    border_radius: BorderRadius::all(px(14.0)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
            ))
            .with_children(|box_| {
                box_.spawn((
                    HudSlot::OrderLine,
                    Text::new("Поиск жирного заказика…"),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(17.0),
                        ..default()
                    },
                    TextColor(GOLD),
                    TextShadow::default(),
                ));
                box_.spawn((
                    HudSlot::ShopLine,
                    Text::new("Пятёрочка: —"),
                    TextFont {
                        font: font_reg.clone().into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(TEXT_SOFT),
                    TextShadow::default(),
                ));
            });
        });

    // ---- 2. Верх-справа: рейтинг Достависты, баланс, сытость -----------------
    commands
        .spawn((
            Name::new("FolomkinStatusPanel"),
            PanelKind::GameplayHud,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                right: px(22.0),
                top: px(60.0),
                width: px(265.0),
                padding: UiRect::axes(px(16.0), px(12.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(5.0),
                border_radius: BorderRadius::all(px(14.0)),
                ..default()
            },
            BackgroundColor(PANEL_BG),
        ))
        .with_children(|p| {
            p.spawn((
                HudSlot::Rating,
                Text::new("Достависта: 0"),
                TextFont {
                    font: font_bold.clone().into(),
                    font_size: FontSize::Px(17.0),
                    ..default()
                },
                TextColor(CYAN),
            ));
            p.spawn((
                HudSlot::Rank,
                Text::new("Новичок с Тройкой"),
                TextFont {
                    font: font_reg.clone().into(),
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(TEXT_SOFT),
            ));
            p.spawn((
                HudSlot::Money,
                Text::new("Баланс: 150 ₽"),
                TextFont {
                    font: font_bold.clone().into(),
                    font_size: FontSize::Px(19.0),
                    ..default()
                },
                TextColor(GOLD),
            ));
            p.spawn((
                HudSlot::SatietyText,
                Text::new("Сытость: 100%"),
                TextFont {
                    font: font_bold.clone().into(),
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(GREEN),
            ));
            // Полоска сытости
            p.spawn((
                Node {
                    width: percent(100.0),
                    height: px(12.0),
                    border_radius: BorderRadius::all(px(6.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14)),
            ))
            .with_children(|bar| {
                bar.spawn((
                    SatietyFill,
                    Node {
                        width: percent(100.0),
                        height: percent(100.0),
                        border_radius: BorderRadius::all(px(6.0)),
                        ..default()
                    },
                    BackgroundColor(GREEN),
                ));
            });
            // Бейдж баффа цикория
            p.spawn((
                PanelKind::BuffBadge,
                Visibility::Hidden,
                Node {
                    margin: UiRect::top(px(4.0)),
                    padding: UiRect::axes(px(10.0), px(4.0)),
                    border_radius: BorderRadius::all(px(8.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.18, 0.56, 0.90, 0.45)),
            ))
            .with_children(|b| {
                b.spawn((
                    HudSlot::BuffText,
                    Text::new("Цикорий: 0с"),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });
        });

    // ---- 3. Низ-центр: подсказка [E] и тост ----------------------------------
    commands
        .spawn((
            Name::new("FolomkinPrompt"),
            PanelKind::PromptBox,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(136.0),
                left: percent(25.0),
                width: percent(50.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    padding: UiRect::axes(px(20.0), px(9.0)),
                    border_radius: BorderRadius::all(px(12.0)),
                    border: UiRect::all(px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.10, 0.42, 0.18, 0.92)),
                BorderColor::all(Color::WHITE),
            ))
            .with_children(|b| {
                b.spawn((
                    HudSlot::PromptText,
                    Text::new("[E] Зайти в Пятёрочку"),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
            });
        });

    commands
        .spawn((
            Name::new("FolomkinToast"),
            PanelKind::ToastBox,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                bottom: px(88.0),
                left: percent(15.0),
                width: percent(70.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    padding: UiRect::axes(px(20.0), px(8.0)),
                    border_radius: BorderRadius::all(px(10.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.08, 0.14, 0.88)),
            ))
            .with_children(|b| {
                b.spawn((
                    HudSlot::ToastText,
                    Text::new(""),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(GOLD),
                ));
            });
        });

    // ---- 4. Модальное окно «Пятёрочка» ---------------------------------------
    commands
        .spawn((
            Name::new("PyaterochkaModal"),
            PanelKind::ShopModal,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                width: percent(100.0),
                height: percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.60)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: px(560.0),
                    padding: UiRect::axes(px(28.0), px(22.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(10.0),
                    border: UiRect::all(px(3.0)),
                    border_radius: BorderRadius::all(px(20.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.09, 0.13, 0.96)),
                BorderColor::all(Color::srgb(0.89, 0.14, 0.16)),
            ))
            .with_children(|card| {
                card.spawn((
                    Node {
                        padding: UiRect::axes(px(16.0), px(8.0)),
                        border_radius: BorderRadius::all(px(12.0)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.86, 0.12, 0.14)),
                ))
                .with_children(|hdr| {
                    hdr.spawn((
                        Text::new("5  ПЯТЁРОЧКА — Вкусняшки"),
                        TextFont {
                            font: font_bold.clone().into(),
                            font_size: FontSize::Px(22.0),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });

                card.spawn((
                    HudSlot::ShopBalance,
                    Text::new("Баланс: 150 ₽  •  Сытость: 100%"),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(GOLD),
                ));

                for (idx, item) in SNACKS.iter().enumerate() {
                    card.spawn((
                        Button,
                        SnackButton(idx),
                        Node {
                            padding: UiRect::axes(px(14.0), px(10.0)),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(2.0),
                            border_radius: BorderRadius::all(px(12.0)),
                            border: UiRect::all(px(1.5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.14, 0.19, 0.26, 0.92)),
                        BorderColor::all(Color::srgba(0.45, 0.80, 0.40, 0.55)),
                    ))
                    .observe(on_buy_snack_click)
                    .with_children(|btn| {
                        btn.spawn((
                            Text::new(format!(
                                "[{}] {} — {} ₽   ({})",
                                idx + 1,
                                item.name,
                                item.price,
                                item.effect
                            )),
                            TextFont {
                                font: font_bold.clone().into(),
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(TEXT_MAIN),
                        ));
                        btn.spawn((
                            Text::new(item.lore),
                            TextFont {
                                font: font_reg.clone().into(),
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(TEXT_SOFT),
                        ));
                    });
                }

                card.spawn((
                    Button,
                    Node {
                        margin: UiRect::top(px(6.0)),
                        padding: UiRect::axes(px(20.0), px(10.0)),
                        align_self: AlignSelf::Center,
                        border_radius: BorderRadius::all(px(10.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.24, 0.62, 0.22)),
                ))
                .observe(on_close_shop_click)
                .with_children(|b| {
                    b.spawn((
                        Text::new("Выйти из магазина (E / Esc)"),
                        TextFont {
                            font: font_bold.clone().into(),
                            font_size: FontSize::Px(15.0),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });
            });
        });

    // ---- 5. Модальное окно Game Over -----------------------------------------
    commands
        .spawn((
            Name::new("FolomkinGameOverModal"),
            PanelKind::GameOverModal,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: px(0.0),
                top: px(0.0),
                width: percent(100.0),
                height: percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.02, 0.04, 0.78)),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: px(560.0),
                    padding: UiRect::axes(px(34.0), px(28.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(12.0),
                    border: UiRect::all(px(3.0)),
                    border_radius: BorderRadius::all(px(22.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.08, 0.13, 0.96)),
                BorderColor::all(RED),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("Смена окончена!"),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(42.0),
                        ..default()
                    },
                    TextColor(RED),
                ));
                card.spawn((
                    Text::new("Сытость на нуле! Заказики не доставляются, в айти не вошлось…"),
                    TextFont {
                        font: font_reg.clone().into(),
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(TEXT_SOFT),
                ));
                card.spawn((
                    HudSlot::GameOverStats,
                    Text::new(""),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(TEXT_MAIN),
                ));
                card.spawn((
                    Button,
                    Node {
                        margin: UiRect::top(px(8.0)),
                        padding: UiRect::axes(px(32.0), px(13.0)),
                        border_radius: BorderRadius::all(px(14.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.20, 0.68, 0.96)),
                ))
                .observe(on_restart_click)
                .with_children(|b| {
                    b.spawn((
                        Text::new("Начать новую смену (Enter)"),
                        TextFont {
                            font: font_bold.into(),
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });
            });
        });
}

fn on_buy_snack_click(
    activate: On<Activate>,
    buttons: Query<&SnackButton>,
    mut shift: ResMut<ShiftState>,
    mut profile: ResMut<DostavistaProfile>,
) {
    if let Ok(btn) = buttons.get(activate.entity) {
        buy_snack(&mut shift, &mut profile, btn.0);
    }
}

fn on_close_shop_click(_activate: On<Activate>, mut shift: ResMut<ShiftState>) {
    shift.shop_open = false;
}

fn on_restart_click(
    _activate: On<Activate>,
    mut shift: ResMut<ShiftState>,
    mut orders: ResMut<ActiveOrder>,
    mut player_q: Query<&mut Transform, With<Player>>,
    mut tp: ResMut<ThirdPersonRig>,
) {
    restart_shift(&mut shift, &mut orders, &mut player_q, &mut tp);
}

pub fn handle_gameover_keys(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    mut shift: ResMut<ShiftState>,
    mut orders: ResMut<ActiveOrder>,
    mut player_q: Query<&mut Transform, With<Player>>,
    mut tp: ResMut<ThirdPersonRig>,
) {
    if *state.get() != GameState::Playing || !shift.game_over {
        return;
    }
    if keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::NumpadEnter)
        || keys.just_pressed(KeyCode::Space)
    {
        restart_shift(&mut shift, &mut orders, &mut player_q, &mut tp);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_gameplay_hud(
    time: Res<Time>,
    state: Res<State<GameState>>,
    prefs: Res<HudPrefs>,
    shift: Res<ShiftState>,
    profile: Res<DostavistaProfile>,
    orders: Res<ActiveOrder>,
    player_q: Query<&Transform, With<Player>>,
    cam_q: Query<&Transform, (With<Camera3d>, Without<Player>)>,
    mut panels_q: Query<(&PanelKind, &mut Visibility)>,
    mut slots_q: Query<(&HudSlot, &mut Text, &mut TextColor)>,
    mut bar_q: Query<(&mut Node, &mut BackgroundColor), With<SatietyFill>>,
) {
    let playing = *state.get() == GameState::Playing;
    let show_hud = playing && !prefs.hidden && !shift.game_over;

    for (kind, mut vis) in &mut panels_q {
        let want = match kind {
            PanelKind::GameplayHud => show_hud,
            PanelKind::BuffBadge => show_hud && shift.chicory_timer > 0.0,
            PanelKind::PromptBox => {
                show_hud && !shift.shop_open && (shift.near_shop || shift.near_order)
            }
            PanelKind::ToastBox => playing && shift.toast_timer > 0.0 && !shift.toast_text.is_empty(),
            PanelKind::ShopModal => playing && shift.shop_open && !shift.game_over,
            PanelKind::GameOverModal => playing && shift.game_over,
        };
        let v = if want {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *vis != v {
            *vis = v;
        }
    }

    if !playing {
        return;
    }

    let player_xz = player_q
        .single()
        .map(|tf| Vec2::new(tf.translation.x, tf.translation.z))
        .unwrap_or(Vec2::ZERO);
    let (cam_fwd, cam_right) = cam_q
        .single()
        .map(|tf| {
            let f = tf.forward();
            let f2 = Vec2::new(f.x, f.z).normalize_or_zero();
            let r = tf.right();
            let r2 = Vec2::new(r.x, r.z).normalize_or_zero();
            (f2, r2)
        })
        .unwrap_or((Vec2::NEG_Y, Vec2::X));

    let shop_delta = SHOP_ENTRANCE - player_xz;
    let shop_dist = shop_delta.length().round() as i32;
    let shop_arrow = compass_arrow(cam_fwd, cam_right, shop_delta);

    let sat_color = if shift.satiety < 25.0 {
        let pulse = (time.elapsed_secs() * 7.0).sin() > 0.0;
        if pulse { RED } else { Color::srgb(1.0, 0.55, 0.25) }
    } else if shift.satiety < 55.0 {
        GOLD
    } else {
        GREEN
    };

    if let Ok((mut node, mut bg)) = bar_q.single_mut() {
        node.width = percent(shift.satiety.clamp(0.0, 100.0));
        bg.0 = sat_color;
    }

    for (slot, mut text, mut color) in &mut slots_q {
        match slot {
            HudSlot::OrderLine => {
                if let Some(o) = &orders.current {
                    let delta = o.target_pos() - player_xz;
                    let dist = delta.length().round() as i32;
                    let arrow = compass_arrow(cam_fwd, cam_right, delta);
                    let action = match o.stage {
                        OrderStage::Pickup => "Забрать",
                        OrderStage::Deliver => "Доставить",
                    };
                    text.0 = format!(
                        "{arrow} {}: {action} ({}, {dist} м) · {} ₽ · {}",
                        o.tier.label(),
                        o.target_zone(),
                        o.reward_rub,
                        fmt_timer(o.time_left)
                    );
                    color.0 = match (o.stage, o.tier) {
                        (_, _) if o.time_left < 12.0 => RED,
                        (OrderStage::Deliver, _) => GREEN,
                        (OrderStage::Pickup, OrderTier::Fat) => Color::srgb(1.0, 0.68, 0.16),
                        _ => GOLD,
                    };
                } else {
                    text.0 = "Ждём новый жирный заказик…".to_string();
                    color.0 = TEXT_SOFT;
                }
            }
            HudSlot::ShopLine => {
                if shift.satiety < 25.0 {
                    text.0 = format!("{shop_arrow} СРОЧНО В ПЯТЁРОЧКУ ЗА ВКУСНЯШКАМИ: {shop_dist} м");
                    color.0 = RED;
                } else {
                    text.0 = format!("{shop_arrow} Пятёрочка: {shop_dist} м");
                    color.0 = TEXT_SOFT;
                }
            }
            HudSlot::Rating => {
                text.0 = format!(
                    "Достависта: {} (+{} за смену)",
                    profile.total_rating, shift.shift_rating
                );
            }
            HudSlot::Rank => {
                text.0 = format!("Ранг: {} · заказов: {}", profile.rank(), shift.shift_delivered);
            }
            HudSlot::Money => {
                text.0 = format!("Баланс: {} ₽", shift.money);
            }
            HudSlot::SatietyText => {
                text.0 = format!("Сытость: {:.0}%", shift.satiety);
                color.0 = sat_color;
            }
            HudSlot::BuffText => {
                text.0 = format!("Цикорий: {:.0} с (бег +15%, голод ×0.5)", shift.chicory_timer);
            }
            HudSlot::PromptText => {
                if shift.near_shop {
                    text.0 = "[E] Зайти в «Пятёрочку» за вкусняшками".to_string();
                } else if let Some(o) = &orders.current {
                    text.0 = match o.stage {
                        OrderStage::Pickup => format!("[E] Взять: {}", o.tier.label()),
                        OrderStage::Deliver => "[E] Сдать заказ клиенту".to_string(),
                    };
                }
            }
            HudSlot::ToastText => {
                text.0 = shift.toast_text.clone();
            }
            HudSlot::ShopBalance => {
                text.0 = format!(
                    "Баланс: {} ₽  •  Сытость: {:.0}%  (клавиши 1–4 или клик)",
                    shift.money, shift.satiety
                );
            }
            HudSlot::GameOverStats => {
                if shift.game_over {
                    let mut hist = String::new();
                    for (i, rec) in profile.history.iter().take(3).enumerate() {
                        hist.push_str(&format!(
                            "\n  #{}: +{} рейт. · {} зак. · {} ₽",
                            i + 1,
                            rec.rating,
                            rec.delivered,
                            rec.earned
                        ));
                    }
                    text.0 = format!(
                        "За смену: {} заказов · {} ₽ · +{} рейтинга\n\
                         Общий рейтинг Достависты: {} ({})\n\
                         Лучшая смена: +{} рейтинга\n\
                         Последние смены:{}",
                        shift.shift_delivered,
                        shift.shift_earned,
                        shift.shift_rating,
                        profile.total_rating,
                        profile.rank(),
                        profile.best_shift_rating,
                        if hist.is_empty() { " —" } else { &hist }
                    );
                }
            }
        }
    }
}
