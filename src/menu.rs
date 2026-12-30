//! Main menu (`GameState::Menu`) — a Bevy UI overlay above the live 3D scene.
//!
//! The city keeps rendering and the day–night cycle keeps running behind the
//! menu while the camera slowly orbits, so the menu doubles as an "attract
//! mode". Pressing Enter / Space or clicking the button switches the state to
//! `Playing`; the overlay is automatically despawned by `DespawnOnExit`.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::{Activate, Button};

use crate::state::GameState;

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Menu), spawn_menu)
            .add_systems(
                Update,
                (menu_hotkeys, style_start_button, adapt_menu_for_mobile)
                    .run_if(in_state(GameState::Menu)),
            );
    }
}

/// Marker for the start button so its hover/pressed colours can be styled.
#[derive(Component)]
struct StartButton;

#[derive(Component)]
struct MenuCard;

#[derive(Component)]
struct MenuTitleBadge;

#[derive(Component)]
struct MenuTitleText;

#[derive(Component)]
struct MenuDesktopHint;

const BUTTON_IDLE: Color = Color::srgb(0.98, 0.80, 0.42);
const BUTTON_HOVER: Color = Color::srgb(1.0, 0.89, 0.60);
const BUTTON_PRESSED: Color = Color::srgb(0.86, 0.66, 0.30);

const TITLE_SKY_BG: Color = Color::srgb(0.20, 0.68, 0.96);
const TEXT_SOFT: Color = Color::srgb(0.82, 0.87, 0.94);

fn spawn_menu(mut commands: Commands, assets: Res<AssetServer>) {
    if std::env::var_os("RW_NO_MENU_UI").is_some() {
        return;
    }
    let font_regular = assets.load("fonts/DejaVuSans.ttf");
    let font_bold = assets.load("fonts/DejaVuSans-Bold.ttf");
    let font_cartoon = assets.load("fonts/TitanOne-Regular.ttf");

    commands
        .spawn((
            Name::new("MainMenu"),
            DespawnOnExit(GameState::Menu),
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
            BackgroundColor(Color::srgba(0.02, 0.035, 0.07, 0.30)),
        ))
        .with_children(|root| {
            // ---- Central card ---------------------------------------------------
            root.spawn((
                Name::new("MenuCard"),
                MenuCard,
                Node {
                    width: percent(94.0),
                    max_width: px(680.0),
                    padding: UiRect::axes(px(44.0), px(36.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(10.0),
                    border_radius: BorderRadius::all(px(26.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.035, 0.055, 0.09, 0.84)),
            ))
            .with_children(|card| {
                // Cartoon sky-blue title badge with bold white letters.
                card.spawn((
                    Name::new("TitleBadge"),
                    MenuTitleBadge,
                    Node {
                        padding: UiRect::axes(px(36.0), px(14.0)),
                        margin: UiRect::bottom(px(8.0)),
                        border: UiRect::all(px(4.0)),
                        border_radius: BorderRadius::all(px(24.0)),
                        ..default()
                    },
                    BackgroundColor(TITLE_SKY_BG),
                    BorderColor::all(Color::WHITE),
                ))
                .with_children(|badge| {
                    badge.spawn((
                        MenuTitleText,
                        Text::new("Folomkin Life"),
                        TextFont {
                            font: font_cartoon.into(),
                            font_size: FontSize::Px(68.0),
                            ..default()
                        },
                        TextColor(Color::WHITE),
                        TextShadow {
                            offset: Vec2::new(0.0, 5.0),
                            color: Color::srgba(0.05, 0.28, 0.52, 0.88),
                        },
                    ));
                });

                card.spawn((
                    Text::new(
                        "Река и мосты  •  Усадьба Мэра  •  Деловой квартал  •  Парки и фонтаны",
                    ),
                    TextFont {
                        font: font_regular.clone().into(),
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(TEXT_SOFT),
                    TextShadow::default(),
                ));

                // Small vertical spacer before the call-to-action button.
                card.spawn(Node {
                    height: px(10.0),
                    ..default()
                });

                // Bevy 0.20 widget button: `ButtonPlugin` (part of
                // `DefaultPlugins`) turns clicks / Enter / Space into the
                // entity event `Activate`, handled by the observer below.
                card.spawn((
                    Name::new("StartButton"),
                    Button,
                    StartButton,
                    Node {
                        padding: UiRect::axes(px(40.0), px(14.0)),
                        border_radius: BorderRadius::all(px(14.0)),
                        ..default()
                    },
                    BackgroundColor(BUTTON_IDLE),
                ))
                .observe(start_game_on_activate)
                .with_children(|button| {
                    button.spawn((
                        Text::new("Войти в город"),
                        TextFont {
                            font: font_bold.clone().into(),
                            font_size: FontSize::Px(26.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.05, 0.07, 0.11)),
                    ));
                });

                card.spawn((
                    MenuDesktopHint,
                    Text::new("Enter или Пробел — начать игру  •  клик по кнопке"),
                    TextFont {
                        font: font_regular.clone().into(),
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(TEXT_SOFT),
                    TextShadow::default(),
                ));

                card.spawn((
                    MenuDesktopHint,
                    Text::new(
                        "В игре: ПКМ — обзор, WASD — движение, колесо — приближение,\n\
                         T / Y — время суток, [ ] — скорость, H — скрыть HUD, Esc — в меню",
                    ),
                    TextFont {
                        font: font_regular.clone().into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.66, 0.73, 0.83)),
                    TextShadow::default(),
                ));
            });

            // ---- Footer note ----------------------------------------------------
            // (The text is a child so that `justify_content` can centre it.)
            root.spawn((
                MenuDesktopHint,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.0),
                    bottom: px(24.0),
                    width: percent(100.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                children![(
                    Text::new("Смена дня и ночи продолжается и в меню — город живёт своей жизнью"),
                    TextFont {
                        font: font_regular.into(),
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(Color::srgba(0.96, 0.97, 0.99, 0.85)),
                    TextShadow::default(),
                )],
            ));
        });
}

/// Observer: the button (click, or Enter/Space while focused) was activated.
fn start_game_on_activate(_activate: On<Activate>, mut next: ResMut<NextState<GameState>>) {
    next.set(GameState::Playing);
}

/// Keyboard shortcut: Enter / NumpadEnter / Space starts the game from the menu.
fn menu_hotkeys(keys: Res<ButtonInput<KeyCode>>, mut next: ResMut<NextState<GameState>>) {
    if crate::folomkin::storage::is_typing_in_ui() {
        return;
    }
    let start = keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::NumpadEnter)
        || keys.just_pressed(KeyCode::Space);
    if start {
        next.set(GameState::Playing);
    }
}

type StartButtonQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut BackgroundColor,
        Option<&'static Hovered>,
        Option<&'static Pressed>,
    ),
    With<StartButton>,
>;

/// Simple hover / pressed feedback for the start button.
fn style_start_button(mut buttons: StartButtonQuery) {
    for (mut bg, hovered, pressed) in &mut buttons {
        let hovered = hovered.is_some_and(|h| h.0);
        bg.0 = if pressed.is_some() {
            BUTTON_PRESSED
        } else if hovered {
            BUTTON_HOVER
        } else {
            BUTTON_IDLE
        };
    }
}

#[allow(clippy::type_complexity)]
fn adapt_menu_for_mobile(
    mobile: Option<Res<crate::folomkin::mobile::MobileInput>>,
    mut card_q: Query<
        &mut Node,
        (
            With<MenuCard>,
            Without<MenuTitleBadge>,
            Without<MenuDesktopHint>,
        ),
    >,
    mut badge_q: Query<
        &mut Node,
        (
            With<MenuTitleBadge>,
            Without<MenuCard>,
            Without<MenuDesktopHint>,
        ),
    >,
    mut title_q: Query<&mut TextFont, With<MenuTitleText>>,
    mut hints_q: Query<
        &mut Node,
        (
            With<MenuDesktopHint>,
            Without<MenuCard>,
            Without<MenuTitleBadge>,
        ),
    >,
) {
    let (is_mob, is_port) = mobile
        .as_deref()
        .map(|m| (m.is_mobile, m.is_portrait))
        .unwrap_or((false, false));

    if let Ok(mut n) = card_q.single_mut() {
        if is_mob && is_port {
            n.padding = UiRect::axes(px(18.0), px(22.0));
            n.row_gap = px(8.0);
        } else if is_mob {
            n.padding = UiRect::axes(px(22.0), px(14.0));
            n.row_gap = px(6.0);
        } else {
            n.padding = UiRect::axes(px(44.0), px(36.0));
            n.row_gap = px(10.0);
        }
    }
    if let Ok(mut n) = badge_q.single_mut() {
        n.padding = if is_mob {
            UiRect::axes(px(20.0), px(10.0))
        } else {
            UiRect::axes(px(36.0), px(14.0))
        };
    }
    if let Ok(mut f) = title_q.single_mut() {
        f.font_size = FontSize::Px(if is_mob && is_port {
            38.0
        } else if is_mob {
            44.0
        } else {
            68.0
        });
    }
    let want_hints = if is_mob { Display::None } else { Display::Flex };
    for mut n in &mut hints_q {
        if n.display != want_hints {
            n.display = want_hints;
        }
    }
}
