//! HUD, навигатор, меню «Пятёрочки» и экран Game Over для «Folomkin Life».

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::ui_widgets::{Activate, Button};

use crate::camera::ThirdPersonRig;
use crate::env::lighting::DayCycle;
use crate::player::Player;
use crate::state::GameState;
use crate::ui::HudPrefs;

use super::dubrovka::{DubrovkaMission, DubrovkaPhase};
use super::mobile::MobileInput;
use super::orders::{ActiveOrder, OrderStage, OrderTier};
use super::rare_missions::{RARE_MISSION_THRESHOLD, RareMissionHub, RareMissionKind};
use super::shop::{SHOP_ENTRANCE, SNACKS, buy_snack};
use super::storage::{DostavistaProfile, is_typing_in_ui};
use super::teamlead::{TeamleadMission, TeamleadPhase};
use super::{ActiveModal, ShiftState, restart_shift, start_offered_rare_mission};

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
    GameplayHud,
    BuffBadge,
    DubrovkaBanner,
    PromptBox,
    ToastBox,
    ShopModal,
    GameOverModal,
    DubrovkaDialogModal,
    DubrovkaEndingModal,
    MobileMenuBtn,
    MobileActionBtn,
    MobilePeeBtn,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum AdaptiveLayout {
    NavigatorWrap,
    NavigatorCard,
    StatusPanel,
    BuffBadge,
    DubrovkaBanner,
    ToastWrap,
    ModalCard,
    ShopSnackBtn,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum HudSlot {
    OrderLine,
    ShopLine,
    Rating,
    Rank,
    Money,
    SatietyText,
    BladderText,
    BuffText,
    PromptText,
    ToastText,
    ShopBalance,
    GameOverStats,
    BannerTitle,
    BannerSubtitle,
    DialogSpeaker,
    DialogBody,
    DialogReaction,
    DialogPolitenessText,
    DialogAngerText,
    DialogChoiceText(usize),
    EndingTitle,
    EndingBody,
    EndingCredits,
    MobileActionText,
    MobilePeeText,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum BarFill {
    Satiety,
    Bladder,
    Politeness,
    RafikAnger,
}

#[derive(Component)]
struct SnackButton(usize);

#[derive(Component)]
pub struct DialogChoiceBtn(usize);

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
            AdaptiveLayout::NavigatorWrap,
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
                AdaptiveLayout::NavigatorCard,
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
            AdaptiveLayout::StatusPanel,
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
                    BarFill::Satiety,
                    Node {
                        width: percent(100.0),
                        height: percent(100.0),
                        border_radius: BorderRadius::all(px(6.0)),
                        ..default()
                    },
                    BackgroundColor(GREEN),
                ));
            });
            // Мочевой пузырь (клавиша F / кнопка «Отлить» на телефоне)
            p.spawn((
                HudSlot::BladderText,
                Text::new("Пузырь: 0% [F]"),
                TextFont {
                    font: font_bold.clone().into(),
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(GOLD),
            ));
            p.spawn((
                Node {
                    width: percent(100.0),
                    height: px(8.0),
                    border_radius: BorderRadius::all(px(4.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14)),
            ))
            .with_children(|bar| {
                bar.spawn((
                    BarFill::Bladder,
                    Node {
                        width: percent(0.0),
                        height: percent(100.0),
                        border_radius: BorderRadius::all(px(4.0)),
                        ..default()
                    },
                    BackgroundColor(GOLD),
                ));
            });
            // Бейдж баффа цикория
            p.spawn((
                PanelKind::BuffBadge,
                AdaptiveLayout::BuffBadge,
                Visibility::Hidden,
                Node {
                    display: Display::None,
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
            AdaptiveLayout::ToastWrap,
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
                AdaptiveLayout::ModalCard,
                Node {
                    width: percent(94.0),
                    max_width: px(560.0),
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
                        AdaptiveLayout::ShopSnackBtn,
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
                AdaptiveLayout::ModalCard,
                Node {
                    width: percent(94.0),
                    max_width: px(560.0),
                    padding: UiRect::axes(px(34.0), px(28.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(12.0),
                    border: UiRect::all(px(3.0)),
                    border_radius: BorderRadius::all(px(22.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.08, 0.13, 0.96)),
                BorderColor::all(CYAN),
            ))
            .with_children(|card| {
                card.spawn((
                    Text::new("Смена окончена"),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(38.0),
                        ..default()
                    },
                    TextColor(CYAN),
                ));
                card.spawn((
                    Text::new("Сытость на нуле — пора передохнуть. Итоги смены записаны в рейтинг!"),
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
                card.spawn(Node {
                    margin: UiRect::top(px(8.0)),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    column_gap: px(10.0),
                    row_gap: px(8.0),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(px(26.0), px(12.0)),
                            border_radius: BorderRadius::all(px(14.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.20, 0.68, 0.96)),
                    ))
                    .observe(on_restart_click)
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Новая смена (Enter)"),
                            TextFont {
                                font: font_bold.clone().into(),
                                font_size: FontSize::Px(17.0),
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
                    row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(px(22.0), px(12.0)),
                            border_radius: BorderRadius::all(px(14.0)),
                            border: UiRect::all(px(1.5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.14, 0.19, 0.28, 0.95)),
                        BorderColor::all(GOLD),
                    ))
                    .observe(on_return_menu_click)
                    .with_children(|b| {
                        b.spawn((
                            Text::new("В меню и рейтинг"),
                            TextFont {
                                font: font_bold.clone().into(),
                                font_size: FontSize::Px(16.0),
                                ..default()
                            },
                            TextColor(GOLD),
                        ));
                    });
                });
            });
        });

    // ---- 6. Баннер запуска редкой миссии «ТЦ Дубровка» (верх-лево, под часами)
    commands
        .spawn((
            Name::new("DubrovkaTriggerBanner"),
            PanelKind::DubrovkaBanner,
            AdaptiveLayout::DubrovkaBanner,
            Button,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: px(22.0),
                top: px(152.0),
                padding: UiRect::axes(px(16.0), px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: px(2.0),
                border: UiRect::all(px(2.0)),
                border_radius: BorderRadius::all(px(14.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.11, 0.22, 0.48, 0.92)),
            BorderColor::all(GOLD),
        ))
        .observe(on_start_rare_click)
        .with_children(|b| {
            b.spawn((
                HudSlot::BannerTitle,
                Text::new("★ [M] РЕДКАЯ МИССИЯ"),
                TextFont {
                    font: font_bold.clone().into(),
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(GOLD),
            ));
            b.spawn((
                HudSlot::BannerSubtitle,
                Text::new("Кликни или жми M"),
                TextFont {
                    font: font_reg.clone().into(),
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(TEXT_MAIN),
            ));
        });

    // ---- 7. Модальное окно диалога с Гюзель и Рафиком -----------------------
    commands
        .spawn((
            Name::new("DubrovkaDialogModal"),
            PanelKind::DubrovkaDialogModal,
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
            BackgroundColor(Color::srgba(0.02, 0.04, 0.08, 0.78)),
        ))
        .with_children(|root| {
            root.spawn((
                AdaptiveLayout::ModalCard,
                Node {
                    width: percent(94.0),
                    max_width: px(700.0),
                    padding: UiRect::axes(px(28.0), px(22.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(10.0),
                    border: UiRect::all(px(3.0)),
                    border_radius: BorderRadius::all(px(20.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.08, 0.14, 0.97)),
                BorderColor::all(GOLD),
            ))
            .with_children(|card| {
                // Шапка спикера
                card.spawn((
                    Node {
                        padding: UiRect::axes(px(16.0), px(8.0)),
                        border_radius: BorderRadius::all(px(12.0)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.12, 0.24, 0.50)),
                ))
                .with_children(|hdr| {
                    hdr.spawn((
                        HudSlot::DialogSpeaker,
                        Text::new("Гюзель (павильон ТЦ «Дубровка»)"),
                        TextFont {
                            font: font_bold.clone().into(),
                            font_size: FontSize::Px(19.0),
                            ..default()
                        },
                        TextColor(GOLD),
                    ));
                });

                // Две шкалы: Вежливость и Гнев Рафика
                card.spawn(Node {
                    width: percent(100.0),
                    flex_direction: FlexDirection::Row,
                    column_gap: px(16.0),
                    ..default()
                })
                .with_children(|row| {
                    // Левая колонка: Вежливость
                    row.spawn(Node {
                        width: percent(50.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(4.0),
                        ..default()
                    })
                    .with_children(|col| {
                        col.spawn((
                            HudSlot::DialogPolitenessText,
                            Text::new("Вежливость: 70%"),
                            TextFont {
                                font: font_bold.clone().into(),
                                font_size: FontSize::Px(13.0),
                                ..default()
                            },
                            TextColor(CYAN),
                        ));
                        col.spawn((
                            Node {
                                width: percent(100.0),
                                height: px(10.0),
                                border_radius: BorderRadius::all(px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14)),
                        ))
                        .with_children(|bar| {
                            bar.spawn((
                                BarFill::Politeness,
                                Node {
                                    width: percent(70.0),
                                    height: percent(100.0),
                                    border_radius: BorderRadius::all(px(5.0)),
                                    ..default()
                                },
                                BackgroundColor(CYAN),
                            ));
                        });
                    });

                    // Правая колонка: Гнев Рафика
                    row.spawn(Node {
                        width: percent(50.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(4.0),
                        ..default()
                    })
                    .with_children(|col| {
                        col.spawn((
                            HudSlot::DialogAngerText,
                            Text::new("Гнев Рафика: 65%"),
                            TextFont {
                                font: font_bold.clone().into(),
                                font_size: FontSize::Px(13.0),
                                ..default()
                            },
                            TextColor(RED),
                        ));
                        col.spawn((
                            Node {
                                width: percent(100.0),
                                height: px(10.0),
                                border_radius: BorderRadius::all(px(5.0)),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.14)),
                        ))
                        .with_children(|bar| {
                            bar.spawn((
                                BarFill::RafikAnger,
                                Node {
                                    width: percent(65.0),
                                    height: percent(100.0),
                                    border_radius: BorderRadius::all(px(5.0)),
                                    ..default()
                                },
                                BackgroundColor(RED),
                            ));
                        });
                    });
                });

                // Реплика NPC
                card.spawn((
                    Node {
                        padding: UiRect::axes(px(14.0), px(12.0)),
                        border_radius: BorderRadius::all(px(12.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.11, 0.15, 0.23, 0.88)),
                ))
                .with_children(|box_| {
                    box_.spawn((
                        HudSlot::DialogBody,
                        Text::new(""),
                        TextFont {
                            font: font_reg.clone().into(),
                            font_size: FontSize::Px(15.0),
                            ..default()
                        },
                        TextColor(TEXT_MAIN),
                    ));
                });

                // Реакция на прошлый выбор / подсказка
                card.spawn((
                    HudSlot::DialogReaction,
                    Text::new("Клавиши 1–4 или клик мышью по реплике"),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(GOLD),
                ));

                // 4 предсозданные кнопки вариантов ответа (лишние скрываются через Display::None)
                for idx in 0..4 {
                    card.spawn((
                        Button,
                        DialogChoiceBtn(idx),
                        Node {
                            padding: UiRect::axes(px(14.0), px(10.0)),
                            border_radius: BorderRadius::all(px(12.0)),
                            border: UiRect::all(px(1.5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.13, 0.19, 0.29, 0.94)),
                        BorderColor::all(Color::srgba(0.42, 0.72, 1.0, 0.50)),
                    ))
                    .observe(on_dialog_choice_click)
                    .with_children(|btn| {
                        btn.spawn((
                            HudSlot::DialogChoiceText(idx),
                            Text::new(""),
                            TextFont {
                                font: font_bold.clone().into(),
                                font_size: FontSize::Px(14.0),
                                ..default()
                            },
                            TextColor(TEXT_MAIN),
                        ));
                    });
                }
            });
        });

    // ---- 8. Финальный экран концовки «ТЦ Дубровка» + титры ------------------
    commands
        .spawn((
            Name::new("DubrovkaEndingModal"),
            PanelKind::DubrovkaEndingModal,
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
            BackgroundColor(Color::srgba(0.02, 0.03, 0.06, 0.84)),
        ))
        .with_children(|root| {
            root.spawn((
                AdaptiveLayout::ModalCard,
                Node {
                    width: percent(94.0),
                    max_width: px(660.0),
                    padding: UiRect::axes(px(32.0), px(24.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(12.0),
                    border: UiRect::all(px(3.0)),
                    border_radius: BorderRadius::all(px(22.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.08, 0.14, 0.97)),
                BorderColor::all(GOLD),
            ))
            .with_children(|card| {
                card.spawn((
                    HudSlot::EndingTitle,
                    Text::new("МИССИЯ ВЫПОЛНЕНА"),
                    TextFont {
                        font: font_bold.clone().into(),
                        font_size: FontSize::Px(28.0),
                        ..default()
                    },
                    TextColor(GOLD),
                ));
                card.spawn((
                    HudSlot::EndingBody,
                    Text::new(""),
                    TextFont {
                        font: font_reg.clone().into(),
                        font_size: FontSize::Px(14.5),
                        ..default()
                    },
                    TextColor(TEXT_MAIN),
                ));
                card.spawn((
                    Node {
                        margin: UiRect::top(px(4.0)),
                        padding: UiRect::axes(px(16.0), px(10.0)),
                        border_radius: BorderRadius::all(px(12.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.10, 0.14, 0.22, 0.85)),
                ))
                .with_children(|cred| {
                    cred.spawn((
                        HudSlot::EndingCredits,
                        Text::new(
                            "Смена записана в глобальный рейтинг · Следующая случайная редкая миссия через 400 очков рейтинга",
                        ),
                        TextFont {
                            font: font_reg.into(),
                            font_size: FontSize::Px(12.5),
                            ..default()
                        },
                        TextColor(TEXT_SOFT),
                    ));
                });
                card.spawn(Node {
                    margin: UiRect::top(px(6.0)),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    column_gap: px(10.0),
                    row_gap: px(8.0),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(px(26.0), px(12.0)),
                            border_radius: BorderRadius::all(px(14.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.20, 0.68, 0.96)),
                    ))
                    .observe(on_restart_click)
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Новая смена (Enter)"),
                            TextFont {
                                font: font_bold.clone().into(),
                                font_size: FontSize::Px(17.0),
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
                    row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(px(22.0), px(12.0)),
                            border_radius: BorderRadius::all(px(14.0)),
                            border: UiRect::all(px(1.5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.14, 0.19, 0.28, 0.95)),
                        BorderColor::all(GOLD),
                    ))
                    .observe(on_return_menu_click)
                    .with_children(|b| {
                        b.spawn((
                            Text::new("В меню и рейтинг"),
                            TextFont {
                                font: font_bold.clone().into(),
                                font_size: FontSize::Px(16.0),
                                ..default()
                            },
                            TextColor(GOLD),
                        ));
                    });
                });
            });
        });

    // ---- 9. Мобильные кнопки: [≡] Меню и контекстное действие [E] -----------
    commands
        .spawn((
            Name::new("MobileMenuButton"),
            PanelKind::MobileMenuBtn,
            Button,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: px(10.0),
                top: px(10.0),
                width: px(46.0),
                height: px(36.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(1.5)),
                border_radius: BorderRadius::all(px(12.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.05, 0.08, 0.14, 0.84)),
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.35)),
        ))
        .observe(on_mobile_menu_click)
        .with_children(|b| {
            b.spawn((
                Text::new("≡"),
                TextFont {
                    font: font_bold.clone().into(),
                    font_size: FontSize::Px(24.0),
                    ..default()
                },
                TextColor(TEXT_MAIN),
            ));
        });

    commands
        .spawn((
            Name::new("MobileActionButton"),
            PanelKind::MobileActionBtn,
            Button,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                right: px(16.0),
                bottom: px(24.0),
                min_width: px(132.0),
                height: px(56.0),
                padding: UiRect::axes(px(20.0), px(10.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(2.5)),
                border_radius: BorderRadius::all(px(18.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.11, 0.56, 0.24, 0.94)),
            BorderColor::all(Color::WHITE),
        ))
        .observe(on_mobile_action_click)
        .with_children(|b| {
            b.spawn((
                HudSlot::MobileActionText,
                Text::new("Действие"),
                TextFont {
                    font: font_bold.clone().into(),
                    font_size: FontSize::Px(17.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });

    commands
        .spawn((
            Name::new("MobilePeeButton"),
            PanelKind::MobilePeeBtn,
            Button,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                right: px(16.0),
                bottom: px(92.0),
                min_width: px(110.0),
                height: px(46.0),
                padding: UiRect::axes(px(16.0), px(8.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(2.0)),
                border_radius: BorderRadius::all(px(16.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.68, 0.50, 0.08, 0.90)),
            BorderColor::all(GOLD),
        ))
        .observe(on_mobile_pee_click)
        .with_children(|b| {
            b.spawn((
                HudSlot::MobilePeeText,
                Text::new("Отлить"),
                TextFont {
                    font: font_bold.into(),
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

fn on_mobile_menu_click(
    _activate: On<Activate>,
    mut shift: ResMut<ShiftState>,
    mut next: ResMut<NextState<GameState>>,
) {
    if shift.modal == ActiveModal::Shop {
        shift.modal = ActiveModal::None;
        shift.esc_cooldown = 2;
    } else if shift.modal == ActiveModal::None {
        next.set(GameState::Menu);
    }
}

fn on_mobile_action_click(_activate: On<Activate>, mut mobile: ResMut<MobileInput>) {
    mobile.action_pressed = true;
}

fn on_mobile_pee_click(_activate: On<Activate>, mut mobile: ResMut<MobileInput>) {
    mobile.pee_pressed = true;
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
    if shift.modal == ActiveModal::Shop {
        shift.modal = ActiveModal::None;
        shift.esc_cooldown = 2;
    }
}

#[allow(clippy::too_many_arguments)]
fn on_start_rare_click(
    _activate: On<Activate>,
    mut hub: ResMut<RareMissionHub>,
    mut shift: ResMut<ShiftState>,
    mut profile: ResMut<DostavistaProfile>,
    mut dubrovka: ResMut<DubrovkaMission>,
    mut teamlead: ResMut<TeamleadMission>,
) {
    start_offered_rare_mission(
        &mut hub,
        &mut shift,
        &mut profile,
        &mut dubrovka,
        &mut teamlead,
    );
}

#[allow(clippy::too_many_arguments)]
fn on_dialog_choice_click(
    activate: On<Activate>,
    buttons: Query<&DialogChoiceBtn>,
    hub: Res<RareMissionHub>,
    mut day_cycle: ResMut<DayCycle>,
    mut shift: ResMut<ShiftState>,
    mut profile: ResMut<DostavistaProfile>,
    mut dubrovka: ResMut<DubrovkaMission>,
    mut teamlead: ResMut<TeamleadMission>,
) {
    if let Ok(btn) = buttons.get(activate.entity) {
        match hub.active {
            Some(RareMissionKind::Dubrovka) => {
                dubrovka.choose_dialog(btn.0, &mut shift, &mut profile);
            }
            Some(RareMissionKind::Teamlead) => {
                teamlead.choose_dialog(btn.0, &mut shift, &mut profile, Some(&mut day_cycle));
            }
            None => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn on_restart_click(
    _activate: On<Activate>,
    mut shift: ResMut<ShiftState>,
    profile: Res<DostavistaProfile>,
    mut orders: ResMut<ActiveOrder>,
    mut hub: ResMut<RareMissionHub>,
    mut dubrovka: ResMut<DubrovkaMission>,
    mut teamlead: ResMut<TeamleadMission>,
    mut day_cycle: ResMut<DayCycle>,
    mut player_q: Query<&mut Transform, With<Player>>,
    mut tp: ResMut<ThirdPersonRig>,
) {
    if shift.is_terminal() {
        restart_shift(
            &mut shift,
            &profile,
            &mut orders,
            &mut hub,
            &mut dubrovka,
            &mut teamlead,
            &mut day_cycle,
            &mut player_q,
            &mut tp,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn on_return_menu_click(
    _activate: On<Activate>,
    mut shift: ResMut<ShiftState>,
    profile: Res<DostavistaProfile>,
    mut orders: ResMut<ActiveOrder>,
    mut hub: ResMut<RareMissionHub>,
    mut dubrovka: ResMut<DubrovkaMission>,
    mut teamlead: ResMut<TeamleadMission>,
    mut day_cycle: ResMut<DayCycle>,
    mut player_q: Query<&mut Transform, With<Player>>,
    mut tp: ResMut<ThirdPersonRig>,
    mut next: ResMut<NextState<GameState>>,
) {
    if shift.is_terminal() {
        restart_shift(
            &mut shift,
            &profile,
            &mut orders,
            &mut hub,
            &mut dubrovka,
            &mut teamlead,
            &mut day_cycle,
            &mut player_q,
            &mut tp,
        );
        next.set(GameState::Menu);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn handle_gameover_keys(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    mut shift: ResMut<ShiftState>,
    profile: Res<DostavistaProfile>,
    mut orders: ResMut<ActiveOrder>,
    mut hub: ResMut<RareMissionHub>,
    mut dubrovka: ResMut<DubrovkaMission>,
    mut teamlead: ResMut<TeamleadMission>,
    mut day_cycle: ResMut<DayCycle>,
    mut player_q: Query<&mut Transform, With<Player>>,
    mut tp: ResMut<ThirdPersonRig>,
) {
    if *state.get() != GameState::Playing || !shift.is_terminal() || is_typing_in_ui() {
        return;
    }
    if keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::NumpadEnter)
        || keys.just_pressed(KeyCode::Space)
    {
        restart_shift(
            &mut shift,
            &profile,
            &mut orders,
            &mut hub,
            &mut dubrovka,
            &mut teamlead,
            &mut day_cycle,
            &mut player_q,
            &mut tp,
        );
    }
}

/// Группировка ресурсов редких миссий в `SystemParam`, чтобы `update_gameplay_hud`
/// не упиралась в лимит 16 параметров систем Bevy.
#[derive(SystemParam)]
pub struct RareHudCtx<'w> {
    hub: Res<'w, RareMissionHub>,
    dubrovka: Res<'w, DubrovkaMission>,
    teamlead: Res<'w, TeamleadMission>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_gameplay_hud(
    time: Res<Time>,
    state: Res<State<GameState>>,
    prefs: Res<HudPrefs>,
    shift: Res<ShiftState>,
    profile: Res<DostavistaProfile>,
    orders: Res<ActiveOrder>,
    rare: RareHudCtx,
    mobile: Res<MobileInput>,
    player_q: Query<&Transform, With<Player>>,
    cam_q: Query<&Transform, (With<Camera3d>, Without<Player>)>,
    mut panels_q: Query<(&PanelKind, &mut Visibility)>,
    mut choice_btns_q: Query<
        (&DialogChoiceBtn, &mut Node, &mut Visibility),
        (
            Without<PanelKind>,
            Without<BarFill>,
            Without<AdaptiveLayout>,
            Without<HudSlot>,
        ),
    >,
    mut layout_q: Query<
        (&AdaptiveLayout, &mut Node),
        (Without<DialogChoiceBtn>, Without<BarFill>, Without<HudSlot>),
    >,
    mut slots_q: Query<
        (&HudSlot, &mut Text, &mut TextColor, &mut TextFont, &mut Node),
        (
            Without<DialogChoiceBtn>,
            Without<BarFill>,
            Without<AdaptiveLayout>,
        ),
    >,
    mut bar_q: Query<
        (&BarFill, &mut Node, &mut BackgroundColor),
        (
            Without<DialogChoiceBtn>,
            Without<AdaptiveLayout>,
            Without<HudSlot>,
        ),
    >,
) {
    let hub = &rare.hub;
    let dubrovka = &rare.dubrovka;
    let teamlead = &rare.teamlead;
    let playing = *state.get() == GameState::Playing;
    let show_hud = playing && !prefs.hidden && !shift.is_terminal();
    let is_mob = mobile.is_mobile;
    let is_port = mobile.is_portrait;
    let short_land = is_mob && !is_port;
    let has_action = shift.near_shop
        || shift.near_order
        || dubrovka.near_pavilion.is_some()
        || teamlead.near_home;

    for (kind, mut vis) in &mut panels_q {
        let want = match kind {
            PanelKind::GameplayHud => show_hud && shift.modal != ActiveModal::RareDialog,
            PanelKind::BuffBadge => {
                show_hud && shift.modal != ActiveModal::RareDialog && shift.chicory_timer > 0.0
            }
            PanelKind::DubrovkaBanner => {
                show_hud && shift.modal == ActiveModal::None && hub.offered.is_some()
            }
            PanelKind::PromptBox => {
                show_hud && !is_mob && shift.modal == ActiveModal::None && has_action
            }
            PanelKind::ToastBox => {
                playing
                    && !shift.is_terminal()
                    && shift.modal != ActiveModal::RareDialog
                    && shift.toast_timer > 0.0
                    && !shift.toast_text.is_empty()
            }
            PanelKind::ShopModal => playing && shift.modal == ActiveModal::Shop,
            PanelKind::GameOverModal => playing && shift.modal == ActiveModal::GameOver,
            PanelKind::DubrovkaDialogModal => playing && shift.modal == ActiveModal::RareDialog,
            PanelKind::DubrovkaEndingModal => playing && shift.modal == ActiveModal::RareEnding,
            PanelKind::MobileMenuBtn => {
                show_hud && is_mob && shift.modal == ActiveModal::None
            }
            PanelKind::MobileActionBtn => {
                show_hud && is_mob && shift.modal == ActiveModal::None && has_action
            }
            PanelKind::MobilePeeBtn => {
                show_hud && is_mob && shift.modal == ActiveModal::None
            }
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

    // Адаптивное размещение контейнеров HUD и модалок (десктоп / портрет / ландшафт).
    for (kind, mut node) in &mut layout_q {
        match kind {
            AdaptiveLayout::NavigatorWrap => {
                if is_mob && is_port {
                    node.top = px(if shift.chicory_timer > 0.0 {
                        138.0
                    } else {
                        112.0
                    });
                    node.left = percent(2.5);
                    node.width = percent(95.0);
                } else if short_land {
                    node.top = px(8.0);
                    node.left = percent(20.0);
                    node.width = percent(50.0);
                } else {
                    node.top = px(16.0);
                    node.left = percent(25.0);
                    node.width = percent(50.0);
                }
            }
            AdaptiveLayout::NavigatorCard => {
                if is_mob {
                    node.padding = UiRect::axes(px(12.0), px(6.0));
                    node.row_gap = px(2.0);
                } else {
                    node.padding = UiRect::axes(px(22.0), px(10.0));
                    node.row_gap = px(4.0);
                }
            }
            AdaptiveLayout::StatusPanel => {
                if is_mob && is_port {
                    node.left = percent(2.5);
                    node.right = Val::Auto;
                    node.top = px(52.0);
                    node.width = percent(95.0);
                    node.padding = UiRect::axes(px(12.0), px(6.0));
                    node.row_gap = px(3.0);
                } else if short_land {
                    node.left = Val::Auto;
                    node.right = px(10.0);
                    node.top = px(8.0);
                    node.width = px(220.0);
                    node.padding = UiRect::axes(px(10.0), px(6.0));
                    node.row_gap = px(3.0);
                } else {
                    node.left = Val::Auto;
                    node.right = px(22.0);
                    node.top = px(60.0);
                    node.width = px(265.0);
                    node.padding = UiRect::axes(px(16.0), px(12.0));
                    node.row_gap = px(5.0);
                }
            }
            AdaptiveLayout::BuffBadge => {
                let want = if shift.chicory_timer > 0.0 {
                    Display::Flex
                } else {
                    Display::None
                };
                if node.display != want {
                    node.display = want;
                }
            }
            AdaptiveLayout::DubrovkaBanner => {
                if is_mob && is_port {
                    node.left = px(10.0);
                    node.top = px(if shift.chicory_timer > 0.0 {
                        190.0
                    } else {
                        164.0
                    });
                    node.padding = UiRect::axes(px(12.0), px(7.0));
                } else if short_land {
                    node.left = px(10.0);
                    node.top = px(82.0);
                    node.padding = UiRect::axes(px(10.0), px(6.0));
                } else {
                    node.left = px(22.0);
                    node.top = px(152.0);
                    node.padding = UiRect::axes(px(16.0), px(10.0));
                }
            }
            AdaptiveLayout::ToastWrap => {
                if is_mob && is_port {
                    node.bottom = px(92.0);
                    node.left = percent(4.0);
                    node.width = percent(92.0);
                } else if short_land {
                    node.bottom = px(14.0);
                    node.left = percent(14.0);
                    node.width = percent(58.0);
                } else {
                    node.bottom = px(88.0);
                    node.left = percent(15.0);
                    node.width = percent(70.0);
                }
            }
            AdaptiveLayout::ModalCard => {
                if short_land {
                    node.padding = UiRect::axes(px(14.0), px(8.0));
                    node.row_gap = px(4.0);
                } else if is_mob {
                    node.padding = UiRect::axes(px(16.0), px(14.0));
                    node.row_gap = px(7.0);
                } else {
                    node.padding = UiRect::axes(px(28.0), px(22.0));
                    node.row_gap = px(10.0);
                }
            }
            AdaptiveLayout::ShopSnackBtn => {
                if short_land {
                    node.padding = UiRect::axes(px(10.0), px(5.0));
                } else if is_mob {
                    node.padding = UiRect::axes(px(12.0), px(8.0));
                } else {
                    node.padding = UiRect::axes(px(14.0), px(10.0));
                }
            }
        }
    }

    let active_dialog_view = match hub.active {
        Some(RareMissionKind::Dubrovka) => dubrovka.dialog_view(),
        Some(RareMissionKind::Teamlead) => teamlead.dialog_view(),
        None => None,
    };
    let active_ending_view = match hub.active {
        Some(RareMissionKind::Dubrovka) => dubrovka.ending_view(&shift, &profile),
        Some(RareMissionKind::Teamlead) => teamlead.ending_view(&shift, &profile),
        None => None,
    };

    for (btn, mut node, mut vis) in &mut choice_btns_q {
        let show = active_dialog_view
            .as_ref()
            .is_some_and(|v| btn.0 < v.choices.len());
        let want_display = if show { Display::Flex } else { Display::None };
        if node.display != want_display {
            node.display = want_display;
        }
        node.padding = if short_land {
            UiRect::axes(px(10.0), px(5.0))
        } else if is_mob {
            UiRect::axes(px(12.0), px(8.0))
        } else {
            UiRect::axes(px(14.0), px(10.0))
        };
        let want_vis = if show {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *vis != want_vis {
            *vis = want_vis;
        }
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
    let left_val = active_dialog_view.as_ref().map(|v| v.left_val).unwrap_or(50);
    let right_val = active_dialog_view.as_ref().map(|v| v.right_val).unwrap_or(50);
    let polite_color = if left_val >= 60 {
        GREEN
    } else if left_val >= 35 {
        GOLD
    } else {
        RED
    };
    let anger_color = if right_val >= 75 {
        RED
    } else if right_val >= 45 {
        Color::srgb(1.0, 0.58, 0.16)
    } else {
        GREEN
    };

    let bladder_color = if shift.peeing {
        GOLD
    } else if shift.bladder >= 85.0 {
        let pulse = (time.elapsed_secs() * 7.0).sin() > 0.0;
        if pulse { RED } else { Color::srgb(1.0, 0.70, 0.16) }
    } else if shift.bladder >= 55.0 {
        GOLD
    } else {
        Color::srgb(0.56, 0.82, 0.96)
    };

    for (fill, mut node, mut bg) in &mut bar_q {
        match fill {
            BarFill::Satiety => {
                node.width = percent(shift.satiety.clamp(0.0, 100.0));
                bg.0 = sat_color;
            }
            BarFill::Bladder => {
                node.width = percent(shift.bladder.clamp(0.0, 100.0));
                bg.0 = bladder_color;
            }
            BarFill::Politeness => {
                node.width = percent(left_val.clamp(0, 100) as f32);
                bg.0 = polite_color;
            }
            BarFill::RafikAnger => {
                node.width = percent(right_val.clamp(0, 100) as f32);
                bg.0 = anger_color;
            }
        }
    }

    for (slot, mut text, mut color, mut font, mut node) in &mut slots_q {
        match slot {
            HudSlot::OrderLine => {
                font.font_size = FontSize::Px(if is_mob { 12.5 } else { 17.0 });
                if teamlead.phase == TeamleadPhase::RunHome {
                    let delta = teamlead.home_pos - player_xz;
                    let dist = delta.length().round() as i32;
                    let arrow = compass_arrow(cam_fwd, cam_right, delta);
                    let timer = fmt_timer(teamlead.curfew_left);
                    text.0 = if is_mob {
                        format!("{arrow} ★ ДОМ ({dist} м) · до темноты {timer}")
                    } else {
                        format!("{arrow} ★ ДОМОЙ ДО ТЕМНОТЫ ({dist} м) · осталось {timer}")
                    };
                    color.0 = if teamlead.curfew_left < 15.0 { RED } else { GOLD };
                } else {
                match dubrovka.phase {
                    DubrovkaPhase::GoToMall => {
                        let delta = dubrovka.mall_pos - player_xz;
                        let dist = delta.length().round() as i32;
                        let arrow = compass_arrow(cam_fwd, cam_right, delta);
                        text.0 = if is_mob {
                            format!("{arrow} ★ РЕДКАЯ: ТЦ «Дубровка» ({dist} м)")
                        } else {
                            format!("{arrow} ★ РЕДКАЯ МИССИЯ: ТЦ «Дубровка» ({dist} м) — возврат без камер")
                        };
                        color.0 = Color::srgb(1.0, 0.62, 0.95);
                    }
                    DubrovkaPhase::FindPavilion => {
                        if let Some((pos, label, rem)) =
                            dubrovka.nearest_unchecked_pavilion(player_xz)
                        {
                            let delta = pos - player_xz;
                            let dist = delta.length().round() as i32;
                            let arrow = compass_arrow(cam_fwd, cam_right, delta);
                            text.0 = format!("{arrow} ★ {label} ({dist} м · осталось {rem})");
                        } else {
                            text.0 = "★ ТЦ «Дубровка»: ищи нужный павильон".to_string();
                        }
                        color.0 = CYAN;
                    }
                    _ => {
                        if let Some(o) = &orders.current {
                            let delta = o.target_pos() - player_xz;
                            let dist = delta.length().round() as i32;
                            let arrow = compass_arrow(cam_fwd, cam_right, delta);
                            let action = match o.stage {
                                OrderStage::Pickup => "Забрать",
                                OrderStage::Deliver => "Доставить",
                            };
                            text.0 = if is_mob {
                                format!(
                                    "{arrow} {action}: {} ({dist} м) · {} ₽ · {}",
                                    o.target_zone(),
                                    o.reward_rub,
                                    fmt_timer(o.time_left)
                                )
                            } else {
                                format!(
                                    "{arrow} {}: {action} ({}, {dist} м) · {} ₽ · {}",
                                    o.tier.label(),
                                    o.target_zone(),
                                    o.reward_rub,
                                    fmt_timer(o.time_left)
                                )
                            };
                            color.0 = match (o.stage, o.tier) {
                                (_, _) if o.time_left < 12.0 => RED,
                                (OrderStage::Deliver, _) => GREEN,
                                (OrderStage::Pickup, OrderTier::Fat) => {
                                    Color::srgb(1.0, 0.68, 0.16)
                                }
                                _ => GOLD,
                            };
                        } else {
                            text.0 = "Ждём новый жирный заказик…".to_string();
                            color.0 = TEXT_SOFT;
                        }
                    }
                }
                }
            }
            HudSlot::ShopLine => {
                font.font_size = FontSize::Px(if is_mob { 11.5 } else { 14.0 });
                if shift.satiety < 25.0 {
                    text.0 = if is_mob {
                        format!("{shop_arrow} В ПЯТЁРОЧКУ: {shop_dist} м!")
                    } else {
                        format!("{shop_arrow} СРОЧНО В ПЯТЁРОЧКУ ЗА ВКУСНЯШКАМИ: {shop_dist} м")
                    };
                    color.0 = RED;
                } else {
                    text.0 = format!("{shop_arrow} Пятёрочка: {shop_dist} м");
                    color.0 = TEXT_SOFT;
                }
            }
            HudSlot::Rating => {
                if is_mob {
                    font.font_size = FontSize::Px(if short_land { 11.5 } else { 12.5 });
                    text.0 = format!(
                        "★ {}  •  {} ₽  •  Сыт. {:.0}%  •  Пуз. {:.0}%",
                        profile.total_rating, shift.money, shift.satiety, shift.bladder
                    );
                    color.0 = if shift.satiety < 25.0 {
                        sat_color
                    } else if shift.bladder >= 85.0 {
                        bladder_color
                    } else {
                        TEXT_MAIN
                    };
                } else {
                    font.font_size = FontSize::Px(17.0);
                    text.0 = format!(
                        "Достависта: {} (+{} за смену)",
                        profile.total_rating, shift.shift_rating
                    );
                    color.0 = CYAN;
                }
            }
            HudSlot::Rank => {
                node.display = if is_mob { Display::None } else { Display::Flex };
                if !is_mob {
                    text.0 = format!(
                        "Смен: {} · редкая: {}/{}",
                        profile.shifts_completed,
                        profile.rare_mission_progress.min(RARE_MISSION_THRESHOLD),
                        RARE_MISSION_THRESHOLD
                    );
                }
            }
            HudSlot::Money => {
                node.display = if is_mob { Display::None } else { Display::Flex };
                if !is_mob {
                    text.0 = format!("Баланс: {} ₽", shift.money);
                }
            }
            HudSlot::SatietyText => {
                node.display = if is_mob { Display::None } else { Display::Flex };
                if !is_mob {
                    text.0 = format!("Сытость: {:.0}%", shift.satiety);
                    color.0 = sat_color;
                }
            }
            HudSlot::BladderText => {
                node.display = if is_mob { Display::None } else { Display::Flex };
                if !is_mob {
                    text.0 = if shift.peeing {
                        format!("Пузырь: {:.0}% — ОТЛИВАЕШЬ [F]", shift.bladder)
                    } else if shift.bladder >= 90.0 {
                        format!("Пузырь: {:.0}% — ПРИСПИЧИЛО! [F]", shift.bladder)
                    } else {
                        format!("Пузырь: {:.0}% [F]", shift.bladder)
                    };
                    color.0 = bladder_color;
                }
            }
            HudSlot::BuffText => {
                font.font_size = FontSize::Px(if is_mob { 11.5 } else { 13.0 });
                text.0 = if is_mob {
                    format!("Цикорий: {:.0} с", shift.chicory_timer)
                } else {
                    format!("Цикорий: {:.0} с (бег +15%, голод ×0.5)", shift.chicory_timer)
                };
            }
            HudSlot::PromptText => {
                if teamlead.near_home {
                    text.0 = "[E] Зайти домой в панельку (успел до темноты!)".to_string();
                } else if let Some(pav_idx) = dubrovka.near_pavilion
                    && let Some(pav) = dubrovka.pavilions.get(pav_idx)
                {
                    text.0 = format!("[E] Зайти в павильон ({})", pav.label);
                } else if shift.near_shop {
                    text.0 = "[E] Зайти в «Пятёрочку» за вкусняшками".to_string();
                } else if let Some(o) = &orders.current {
                    text.0 = match o.stage {
                        OrderStage::Pickup => format!("[E] Взять: {}", o.tier.label()),
                        OrderStage::Deliver => "[E] Сдать заказ клиенту".to_string(),
                    };
                }
            }
            HudSlot::MobileActionText => {
                if teamlead.near_home {
                    text.0 = "Зайти домой".to_string();
                } else if let Some(pav_idx) = dubrovka.near_pavilion
                    && let Some(pav) = dubrovka.pavilions.get(pav_idx)
                {
                    text.0 = format!("Зайти: {}", pav.label);
                } else if shift.near_shop {
                    text.0 = "5  Пятёрочка".to_string();
                } else if let Some(o) = &orders.current {
                    text.0 = match o.stage {
                        OrderStage::Pickup => "Взять заказ".to_string(),
                        OrderStage::Deliver => "Сдать заказ".to_string(),
                    };
                }
            }
            HudSlot::MobilePeeText => {
                text.0 = if shift.peeing {
                    "Хватит".to_string()
                } else if shift.bladder >= 80.0 {
                    format!("Отлить! {:.0}%", shift.bladder)
                } else {
                    "Отлить".to_string()
                };
                color.0 = if shift.bladder >= 85.0 && !shift.peeing {
                    GOLD
                } else {
                    Color::WHITE
                };
            }
            HudSlot::ToastText => {
                font.font_size = FontSize::Px(if is_mob { 12.5 } else { 15.0 });
                text.0 = shift.toast_text.clone();
            }
            HudSlot::ShopBalance => {
                font.font_size = FontSize::Px(if is_mob { 13.0 } else { 15.0 });
                text.0 = if is_mob {
                    format!("Баланс: {} ₽  •  Сытость: {:.0}%", shift.money, shift.satiety)
                } else {
                    format!(
                        "Баланс: {} ₽  •  Сытость: {:.0}%  (клавиши 1–4 или клик)",
                        shift.money, shift.satiety
                    )
                };
            }
            HudSlot::GameOverStats => {
                font.font_size = FontSize::Px(if short_land {
                    12.0
                } else if is_mob {
                    13.5
                } else {
                    16.0
                });
                if shift.modal == ActiveModal::GameOver {
                    let mut hist = String::new();
                    for (i, rec) in profile.history.iter().take(3).enumerate() {
                        hist.push_str(&format!(
                            "\n  #{}: {} ₽ · {} зак. · +{} рейт.",
                            i + 1,
                            rec.earned,
                            rec.delivered,
                            rec.rating
                        ));
                    }
                    text.0 = format!(
                        "За смену: {} зак. · {} ₽ · +{} рейт.\n\
                         Всего: {} смен · {} ₽ ({})\n\
                         До редкой миссии: {}/{}\n\
                         Последние смены:{}",
                        shift.shift_delivered,
                        shift.shift_earned,
                        shift.shift_rating,
                        profile.shifts_completed,
                        profile.total_earned,
                        profile.rank(),
                        profile.rare_mission_progress.min(RARE_MISSION_THRESHOLD),
                        RARE_MISSION_THRESHOLD,
                        if hist.is_empty() { " —" } else { &hist }
                    );
                }
            }
            HudSlot::BannerTitle => {
                if let Some(kind) = hub.offered {
                    text.0 = kind.banner_title().to_string();
                }
            }
            HudSlot::BannerSubtitle => {
                if let Some(kind) = hub.offered {
                    text.0 = kind.banner_subtitle().to_string();
                }
            }
            HudSlot::DialogSpeaker => {
                font.font_size = FontSize::Px(if short_land {
                    14.0
                } else if is_mob {
                    15.5
                } else {
                    19.0
                });
                if let Some(v) = &active_dialog_view {
                    text.0 = v.speaker.to_string();
                }
            }
            HudSlot::DialogBody => {
                font.font_size = FontSize::Px(if short_land {
                    11.5
                } else if is_mob {
                    13.0
                } else {
                    15.0
                });
                if let Some(v) = &active_dialog_view {
                    text.0 = v.body.to_string();
                }
            }
            HudSlot::DialogReaction => {
                font.font_size = FontSize::Px(if is_mob { 11.5 } else { 13.0 });
                let reaction = active_dialog_view
                    .as_ref()
                    .map(|v| v.reaction.as_str())
                    .unwrap_or("");
                if reaction.is_empty() {
                    text.0 = if is_mob {
                        "Выбери реплику касанием".to_string()
                    } else {
                        "Клавиши 1–4 или клик мышью по реплике".to_string()
                    };
                    color.0 = TEXT_SOFT;
                } else {
                    text.0 = reaction.to_string();
                    color.0 = GOLD;
                }
            }
            HudSlot::DialogPolitenessText => {
                font.font_size = FontSize::Px(if is_mob { 11.5 } else { 13.0 });
                if let Some(v) = &active_dialog_view {
                    text.0 = format!("{}: {}%", v.left_label, v.left_val);
                }
                color.0 = polite_color;
            }
            HudSlot::DialogAngerText => {
                font.font_size = FontSize::Px(if is_mob { 11.5 } else { 13.0 });
                if let Some(v) = &active_dialog_view {
                    text.0 = format!("{}: {}%", v.right_label, v.right_val);
                }
                color.0 = anger_color;
            }
            HudSlot::DialogChoiceText(idx) => {
                font.font_size = FontSize::Px(if short_land {
                    11.0
                } else if is_mob {
                    12.5
                } else {
                    14.0
                });
                if let Some(v) = &active_dialog_view
                    && let Some(label) = v.choices.get(*idx)
                {
                    text.0 = if is_mob {
                        (*label).to_string()
                    } else {
                        format!("[{}] {}", idx + 1, label)
                    };
                }
            }
            HudSlot::EndingTitle => {
                font.font_size = FontSize::Px(if short_land {
                    17.0
                } else if is_mob {
                    20.0
                } else {
                    28.0
                });
                if let Some(v) = &active_ending_view {
                    text.0 = v.title.to_string();
                    color.0 = if v.is_victory {
                        GOLD
                    } else if v.is_neutral {
                        CYAN
                    } else {
                        RED
                    };
                }
            }
            HudSlot::EndingBody => {
                font.font_size = FontSize::Px(if short_land {
                    11.0
                } else if is_mob {
                    12.5
                } else {
                    14.5
                });
                if let Some(v) = &active_ending_view {
                    text.0 = v.body.clone();
                }
            }
            HudSlot::EndingCredits => {
                font.font_size = FontSize::Px(if is_mob { 10.5 } else { 12.5 });
                if let Some(v) = &active_ending_view {
                    text.0 = v.credits.to_string();
                }
            }
        }
    }
}
