//! Игровой режим «Folomkin Life»: жирные заказики, Пятёрочка, голод и рейтинг Достависты.
//!
//! Весь код изолирован в `src/folomkin/` согласно `MANIFEST.md` для бесшовных
//! обновлений из `upstream` (`Folombas/RustWorld`).

pub mod collisions;
pub mod dubrovka;
pub mod hud;
pub mod mobile;
pub mod new_year;
pub mod orders;
pub mod pee;
pub mod rare_missions;
pub mod shop;
pub mod storage;
pub mod teamlead;

use bevy::prelude::*;

use crate::camera::ThirdPersonRig;
use crate::config::SetupSet;
use crate::env::lighting::DayCycle;
use crate::island::{CITY_X, CITY_Z};
use crate::player::{Player, PlayerMovement};
use crate::state::GameState;

pub const WALK_SPEED: f32 = 3.8;
pub const SPRINT_SPEED: f32 = 8.5;

const DRAIN_IDLE: f32 = 0.125;
const DRAIN_WALK: f32 = 0.275;
const DRAIN_SPRINT: f32 = 1.2;

const BLADDER_FILL_BASE: f32 = 0.45;
const BLADDER_FILL_CHICORY: f32 = 1.65;

const START_MONEY: i32 = 150;
const START_SATIETY: f32 = 100.0;

pub struct FolomkinGamePlugin;

impl Plugin for FolomkinGamePlugin {
    fn build(&self, app: &mut App) {
        let profile = storage::load_profile();
        let new_year_event = new_year::NewYearEvent::from_env_or_url();
        let mut rare_hub = rare_missions::RareMissionHub::default();
        rare_hub.reset(&profile);
        app.insert_resource(ShiftState::default())
            .insert_resource(profile)
            .insert_resource(new_year_event)
            .insert_resource(rare_hub)
            .init_resource::<orders::ActiveOrder>()
            .init_resource::<collisions::WorldColliders>()
            .init_resource::<dubrovka::DubrovkaMission>()
            .init_resource::<teamlead::TeamleadMission>()
            .init_resource::<mobile::MobileInput>()
            .init_resource::<pee::PeeVfxState>()
            .init_resource::<new_year::FireworkState>()
            .add_systems(
                Startup,
                (
                    collisions::build_colliders,
                    orders::init_order_spots,
                    orders::spawn_order_beacons,
                    shop::spawn_pyaterochka,
                    dubrovka::spawn_dubrovka_world,
                    teamlead::spawn_teamlead_world,
                    pee::spawn_pee_vfx,
                    new_year::apply_winter_world.run_if(new_year::is_enabled),
                    new_year::spawn_snow_and_fireworks.run_if(new_year::is_enabled),
                )
                    .in_set(SetupSet::Environment),
            )
            .add_systems(
                Startup,
                (mobile::spawn_joystick_ui, hud::setup_gameplay_hud).in_set(SetupSet::Hud),
            )
            .add_systems(
                Update,
                (
                    (
                        mobile::update_mobile_input,
                        mobile::adapt_base_ui_for_mobile,
                        tick_hunger_and_buffs,
                        pee::update_pee,
                        update_rare_mission_hub,
                        dubrovka::update_dubrovka,
                        teamlead::update_teamlead,
                    )
                        .chain(),
                    (
                        orders::update_orders,
                        shop::update_shop_interaction,
                        hud::update_gameplay_hud,
                        hud::handle_gameover_keys,
                        sync_web_overlay_state,
                        mobile::clear_mobile_pulses,
                    )
                        .chain(),
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (new_year::update_snowflakes, new_year::update_fireworks)
                    .run_if(new_year::is_enabled),
            );
    }
}

/// Единый источник правды об активном модальном окне (взаимное исключение модалок и хоткеев).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActiveModal {
    #[default]
    None,
    Shop,
    RareDialog,
    RareEnding,
    GameOver,
}

#[derive(Resource, Debug, Clone)]
pub struct ShiftState {
    pub money: i32,
    pub satiety: f32,
    pub bladder: f32,
    pub peeing: bool,
    pub bladder_warned: bool,
    pub shift_rating: i32,
    pub shift_delivered: u32,
    pub shift_earned: i32,
    pub chicory_timer: f32,
    pub modal: ActiveModal,
    pub esc_cooldown: u8,
    pub near_shop: bool,
    pub near_order: bool,
    pub toast_text: String,
    pub toast_timer: f32,
}

impl Default for ShiftState {
    fn default() -> Self {
        Self {
            money: START_MONEY,
            satiety: START_SATIETY,
            bladder: 0.0,
            peeing: false,
            bladder_warned: false,
            shift_rating: 0,
            shift_delivered: 0,
            shift_earned: 0,
            chicory_timer: 0.0,
            modal: ActiveModal::None,
            esc_cooldown: 0,
            near_shop: false,
            near_order: false,
            toast_text: "Смена началась! Беги за первым заказиком — Shift ускоряет, но жжёт сытость"
                .to_string(),
            toast_timer: 5.5,
        }
    }
}

impl ShiftState {
    /// Движение курьера заблокировано при любом открытом модальном окне.
    pub fn movement_locked(&self) -> bool {
        self.modal != ActiveModal::None
    }

    /// Голод на паузе в магазине, в диалоге с Рафиком, на титрах и при Game Over.
    pub fn hunger_paused(&self) -> bool {
        self.modal != ActiveModal::None
    }

    /// Блокирует возврат в главное меню по `Esc` (чтобы `Esc` закрывал текущую модалку).
    pub fn blocks_escape(&self) -> bool {
        self.modal != ActiveModal::None || self.esc_cooldown > 0
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self.modal, ActiveModal::GameOver | ActiveModal::RareEnding)
    }

    /// Скорость перемещения с учётом бега (`Shift`), баффа цикория, голода и переполненного пузыря.
    pub fn move_speed(&self, running: bool) -> f32 {
        let mut speed = if running { SPRINT_SPEED } else { WALK_SPEED };
        if self.chicory_timer > 0.0 {
            speed *= 1.15;
        }
        if running && self.satiety < 10.0 {
            speed *= 0.8;
        }
        if self.bladder >= 90.0 {
            speed *= 0.62;
        }
        speed
    }

    /// Скорость убывания сытости (% в секунду).
    pub fn satiety_drain_per_sec(&self, speed: f32) -> f32 {
        if speed < 0.1 {
            DRAIN_IDLE
        } else if speed < 5.0 {
            DRAIN_WALK
        } else if self.chicory_timer > 0.0 {
            DRAIN_SPRINT * 0.5
        } else {
            DRAIN_SPRINT
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast_text = msg.into();
        self.toast_timer = 4.0;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[allow(clippy::too_many_arguments)]
fn tick_hunger_and_buffs(
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut day_cycle: ResMut<DayCycle>,
    mut shift: ResMut<ShiftState>,
    mut profile: ResMut<storage::DostavistaProfile>,
    mut dubrovka: ResMut<dubrovka::DubrovkaMission>,
    mut teamlead: ResMut<teamlead::TeamleadMission>,
    player_q: Query<&PlayerMovement, With<Player>>,
) {
    let dt = time.delta_secs().min(0.1);
    shift.esc_cooldown = shift.esc_cooldown.saturating_sub(1);
    if shift.toast_timer > 0.0 {
        shift.toast_timer = (shift.toast_timer - dt).max(0.0);
    }

    if *state.get() != GameState::Playing || shift.is_terminal() {
        return;
    }

    if shift.chicory_timer > 0.0 {
        shift.chicory_timer = (shift.chicory_timer - dt).max(0.0);
    }

    if shift.hunger_paused() {
        return;
    }

    let speed = player_q.single().map(|m| m.speed).unwrap_or(0.0);
    let drain = shift.satiety_drain_per_sec(speed);
    shift.satiety = (shift.satiety - drain * dt).max(0.0);

    if !shift.peeing {
        let fill = if shift.chicory_timer > 0.0 {
            BLADDER_FILL_CHICORY
        } else {
            BLADDER_FILL_BASE
        };
        shift.bladder = (shift.bladder + fill * dt).min(100.0);
        if shift.bladder >= 85.0 && !shift.bladder_warned {
            shift.bladder_warned = true;
            shift.toast("Приспичило! Нажми [F] (или кнопку «Отлить»), иначе бег замедлится!");
        } else if shift.bladder < 70.0 {
            shift.bladder_warned = false;
        }
    }

    if shift.satiety <= 0.0 {
        if dubrovka.is_in_field() {
            dubrovka.trigger_starved(&mut shift, &mut profile);
        } else if teamlead.is_in_field() {
            teamlead.trigger_starved(&mut shift, &mut profile, Some(&mut day_cycle));
        } else {
            shift.modal = ActiveModal::GameOver;
            profile.record_shift(shift.shift_rating, shift.shift_delivered, shift.shift_earned);
            storage::save_profile(&profile);
            storage::sync_leaderboard(
                &profile,
                shift.shift_earned,
                shift.shift_delivered,
                shift.shift_rating,
            );
        }
    }
}

/// Запускает предложенную редкую миссию из пула (клавиша `[M]` или клик по баннеру).
pub fn start_offered_rare_mission(
    hub: &mut rare_missions::RareMissionHub,
    shift: &mut ShiftState,
    profile: &mut storage::DostavistaProfile,
    dubrovka: &mut dubrovka::DubrovkaMission,
    teamlead: &mut teamlead::TeamleadMission,
) {
    if shift.modal != ActiveModal::None || hub.active.is_some() {
        return;
    }
    let Some(kind) = hub.offered.take() else {
        return;
    };
    hub.active = Some(kind);
    match kind {
        rare_missions::RareMissionKind::Dubrovka => dubrovka.start(shift, profile),
        rare_missions::RareMissionKind::Teamlead => teamlead.start(shift, profile),
    }
}

fn update_rare_mission_hub(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    mut hub: ResMut<rare_missions::RareMissionHub>,
    mut shift: ResMut<ShiftState>,
    mut profile: ResMut<storage::DostavistaProfile>,
    mut dubrovka: ResMut<dubrovka::DubrovkaMission>,
    mut teamlead: ResMut<teamlead::TeamleadMission>,
) {
    if *state.get() != GameState::Playing {
        return;
    }
    if let Some(kind) = hub.maybe_offer(&profile) {
        shift.toast(kind.toast_unlocked());
    }
    if hub.offered.is_some()
        && shift.modal == ActiveModal::None
        && keys.just_pressed(KeyCode::KeyM)
    {
        start_offered_rare_mission(
            &mut hub,
            &mut shift,
            &mut profile,
            &mut dubrovka,
            &mut teamlead,
        );
    }
}

/// Синхронизирует состояние экранов с HTML-оверлеем (имя курьера + глобальный рейтинг).
fn sync_web_overlay_state(
    state: Res<State<GameState>>,
    shift: Res<ShiftState>,
    mut last: Local<Option<&'static str>>,
) {
    let screen = if *state.get() == GameState::Menu {
        "menu"
    } else if shift.is_terminal() {
        "shift_end"
    } else {
        "playing"
    };
    if *last != Some(screen) {
        *last = Some(screen);
        storage::notify_screen(screen);
    }
}

/// Полный перезапуск смены после окончания смены или редкой миссии.
#[allow(clippy::too_many_arguments)]
pub fn restart_shift(
    shift: &mut ShiftState,
    profile: &storage::DostavistaProfile,
    orders: &mut orders::ActiveOrder,
    hub: &mut rare_missions::RareMissionHub,
    dubrovka: &mut dubrovka::DubrovkaMission,
    teamlead: &mut teamlead::TeamleadMission,
    day_cycle: &mut DayCycle,
    player_q: &mut Query<&mut Transform, With<Player>>,
    tp: &mut ThirdPersonRig,
) {
    shift.reset();
    orders.current = None;
    orders.respawn_timer = 1.0;
    dubrovka.reset();
    teamlead.reset(Some(day_cycle));
    hub.reset(profile);
    if let Ok(mut tf) = player_q.single_mut() {
        tf.translation = Vec3::new(CITY_X, 0.0, CITY_Z + 20.0);
        tf.rotation = Quat::from_rotation_y(std::f32::consts::PI);
    }
    tp.snap_next_frame();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprint_drains_much_faster_than_walk_and_chicory_halves_sprint_drain() {
        let mut s = ShiftState::default();
        let walk_drain = s.satiety_drain_per_sec(WALK_SPEED);
        let sprint_drain = s.satiety_drain_per_sec(SPRINT_SPEED);
        assert!(sprint_drain >= walk_drain * 4.0);
        s.chicory_timer = 10.0;
        let chicory_sprint = s.satiety_drain_per_sec(SPRINT_SPEED);
        assert!((chicory_sprint - sprint_drain * 0.5).abs() < 1e-4);
    }
}
