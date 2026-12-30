//! Вторая суперредкая миссия: «Звонок Тимлида — отжим денег и домой до темноты».
//!
//! Лор опирается на `folomkin.wiki/terms/timlid.html`:
//! 1. Сразу при старте открывается 3-узловой диалог с тимлидом (побор 25% дохода,
//!    аппрув на покупки и цикорий, ультиматум вернуться домой до темноты).
//! 2. Отбился в диалоге → `DayCycle` переводится на закат (`19:30 → 21:30` за `70` сек),
//!    в спальном районе (`PanelBlock`) зажигается 3D-маяк и вывеска «ДОМ».
//! 3. Успел домой засветло → `+1500 ₽` и `+250` рейтинга; любой провал сжигает
//!    заработок текущей смены в `0 ₽` (с корректным откатом из `profile.total_earned`).

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::env::lighting::DayCycle;
use crate::island::{CITY_SCALE, CITY_X, CITY_Z};
use crate::plan::{BuildingStyle, CityPlan};
use crate::player::Player;
use crate::state::GameState;

use super::mobile::MobileInput;
use super::rare_missions::{RareDialogView, RareEndingView, RareMissionHub, RareMissionKind};
use super::storage::{DostavistaProfile, save_profile, sync_leaderboard};
use super::{ActiveModal, ShiftState};

pub const TEAMLEAD_CURFEW_SECS: f32 = 70.0;
pub const TEAMLEAD_BONUS_RUB: i32 = 1500;
pub const TEAMLEAD_BONUS_RATING: i32 = 250;
pub const CURFEW_START_HOUR: f32 = 19.5;
pub const CURFEW_END_HOUR: f32 = 21.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamleadFail {
    GaveIn,
    Furious,
    Extorted,
    CurfewMissed,
    Starved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamleadEnding {
    Victory,
    Failure(TeamleadFail),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeamleadPhase {
    #[default]
    Idle,
    Dialog(usize),
    RunHome,
    Ending(TeamleadEnding),
}

pub struct TeamleadChoice {
    pub label: &'static str,
    pub pressure_delta: i32,
    pub conviction_delta: i32,
    pub surrender: bool,
    /// Если `Some((min_conviction, fallback_pressure))` и `conviction < min_conviction`,
    /// используется `fallback_pressure` вместо `pressure_delta`.
    pub conditional_pressure: Option<(i32, i32)>,
    pub reaction: &'static str,
}

pub struct TeamleadNode {
    pub speaker: &'static str,
    pub text: &'static str,
    pub choices: &'static [TeamleadChoice],
}

pub const TEAMLEAD_NODES: [TeamleadNode; 3] = [
    TeamleadNode {
        speaker: "Тимлид (входящий звонок)",
        text: "«Алло, бездельник! Где отчёт за смену? Считаем честно: 25% дохода сдаёшь мне,\n\
               ещё 25% ты уже спустил на вкусняшки из Пятёрочки. Переводи выручку смены —\n\
               и чтобы до темноты был дома в своей панельке!»",
        choices: &[
            TeamleadChoice {
                label: "«Отчёт готов: заказики закрыты, норма выполнена — выручка нужна на проезд и смену.»",
                pressure_delta: -15,
                conviction_delta: 15,
                surrender: false,
                conditional_pressure: None,
                reaction: "Тимлид хмыкнул: «Ладно, хоть цифры знаешь — но проверку ещё не прошёл.»",
            },
            TeamleadChoice {
                label: "«Какие 25%? Сегодня в Достависте одни мелкие заказы, на булочку едва хватает…»",
                pressure_delta: 10,
                conviction_delta: -5,
                surrender: false,
                conditional_pressure: None,
                reaction: "«Не прибедняйся! Я вижу, сколько ты набегал по городу!»",
            },
            TeamleadChoice {
                label: "«Я сам себе тимлид! Скоро в айти ворвусь и улечу под айти-пальму!»",
                pressure_delta: 30,
                conviction_delta: -20,
                surrender: false,
                conditional_pressure: None,
                reaction: "В трубке слышно тяжёлое дыхание: «Какая пальма?! Спустись на землю!»",
            },
            TeamleadChoice {
                label: "«Ладно, забирай весь заработок за смену, только не ругайся…»",
                pressure_delta: 0,
                conviction_delta: 0,
                surrender: true,
                conditional_pressure: None,
                reaction: "",
            },
        ],
    },
    TeamleadNode {
        speaker: "Тимлид (проверка аппрува)",
        text: "«А кто тебе дал аппрув на кружку цикория и новые ботинки?! Без моего одобрения\n\
               даже шнурки не покупаются! Или отдаёшь деньги смены прямо сейчас,\n\
               или я перекрываю поток хрючева и домашнюю пиццу!»",
        choices: &[
            TeamleadChoice {
                label: "«Аппрув ценю! Цикорий взял ради бодрости — зато принесу больше денег с дальняков.»",
                pressure_delta: -15,
                conviction_delta: 15,
                surrender: false,
                conditional_pressure: None,
                reaction: "Тимлид смягчился: «Хм… бизнес-эффект в этом есть. Допустим.»",
            },
            TeamleadChoice {
                label: "«Больше без аппрува ни одной булочки! Можно оставить заработок смены себе?»",
                pressure_delta: -5,
                conviction_delta: 5,
                surrender: false,
                conditional_pressure: Some((55, 15)),
                reaction: "Тимлид прищурился через трубку, оценивая твою честность.",
            },
            TeamleadChoice {
                label: "«На рынке Садовод сами джинсы с подворотами выбирали — а мне за цикорий отчитываться?!»",
                pressure_delta: 35,
                conviction_delta: -20,
                surrender: false,
                conditional_pressure: None,
                reaction: "«Ты ещё спорить со мной будешь?! Всё, достал!»",
            },
            TeamleadChoice {
                label: "«Хорошо, отдаю всю смену, лишь бы не перекрывали пельмени…»",
                pressure_delta: 0,
                conviction_delta: 0,
                surrender: true,
                conditional_pressure: None,
                reaction: "",
            },
        ],
    },
    TeamleadNode {
        speaker: "Тимлид (ультиматум до темноты)",
        text: "«Ладно, отчёт принят, деньги смены пока остаются у тебя. Но солнце уже садится!\n\
               Чтобы через минуту с небольшим был в родной панельке в спальном районе —\n\
               не успеешь до темноты, вся выручка смены сгорит в ноль!»",
        choices: &[
            TeamleadChoice {
                label: "«Принято, шеф! Выдвигаюсь в спальный район — успею до заката!»",
                pressure_delta: -15,
                conviction_delta: 10,
                surrender: false,
                conditional_pressure: None,
                reaction: "",
            },
            TeamleadChoice {
                label: "«А если успею засветло — похвалишь и накинешь премию за рекорд?»",
                pressure_delta: -5,
                conviction_delta: 5,
                surrender: false,
                conditional_pressure: Some((65, 20)),
                reaction: "",
            },
            TeamleadChoice {
                label: "«Не успею — переночую в парке, я взрослый курьер!»",
                pressure_delta: 40,
                conviction_delta: -25,
                surrender: false,
                conditional_pressure: None,
                reaction: "",
            },
        ],
    },
];

#[derive(Resource, Debug)]
pub struct TeamleadMission {
    pub phase: TeamleadPhase,
    pub home_pos: Vec2,
    pub conviction: i32,
    pub pressure: i32,
    pub last_reaction: String,
    pub curfew_left: f32,
    pub burned_rub: i32,
    pub near_home: bool,
    saved_cycle: Option<(f32, bool)>,
}

impl Default for TeamleadMission {
    fn default() -> Self {
        Self {
            phase: TeamleadPhase::Idle,
            home_pos: Vec2::new(CITY_X, CITY_Z + 170.0 * CITY_SCALE),
            conviction: 50,
            pressure: 55,
            last_reaction: String::new(),
            curfew_left: TEAMLEAD_CURFEW_SECS,
            burned_rub: 0,
            near_home: false,
            saved_cycle: None,
        }
    }
}

impl TeamleadMission {
    pub fn is_in_field(&self) -> bool {
        self.phase == TeamleadPhase::RunHome
    }

    pub fn start(&mut self, shift: &mut ShiftState, profile: &mut DostavistaProfile) {
        self.phase = TeamleadPhase::Dialog(0);
        self.conviction = 50;
        self.pressure = 55;
        self.last_reaction.clear();
        self.curfew_left = TEAMLEAD_CURFEW_SECS;
        self.burned_rub = 0;
        self.near_home = false;
        profile.rare_mission_progress = 0;
        profile.last_rare_mission = Some(RareMissionKind::Teamlead.to_id());
        save_profile(profile);
        shift.modal = ActiveModal::RareDialog;
        info!("folomkin/teamlead: started -> Dialog(0)");
    }

    pub fn reset(&mut self, day_cycle: Option<&mut DayCycle>) {
        self.restore_cycle(day_cycle);
        self.phase = TeamleadPhase::Idle;
        self.conviction = 50;
        self.pressure = 55;
        self.last_reaction.clear();
        self.curfew_left = TEAMLEAD_CURFEW_SECS;
        self.burned_rub = 0;
        self.near_home = false;
    }

    fn restore_cycle(&mut self, day_cycle: Option<&mut DayCycle>) {
        if let (Some((speed, paused)), Some(dc)) = (self.saved_cycle.take(), day_cycle) {
            dc.speed = speed;
            dc.paused = paused;
        }
    }

    fn enter_curfew(&mut self, shift: &mut ShiftState, day_cycle: Option<&mut DayCycle>) {
        self.phase = TeamleadPhase::RunHome;
        self.curfew_left = TEAMLEAD_CURFEW_SECS;
        self.near_home = false;
        shift.modal = ActiveModal::None;
        if let Some(dc) = day_cycle {
            if self.saved_cycle.is_none() {
                self.saved_cycle = Some((dc.speed, dc.paused));
            }
            dc.hour = CURFEW_START_HOUR;
            dc.paused = true;
        }
        shift.toast(
            "Отбился от тимлида! Солнце садится — бегом в родную панельку («ДОМ») до темноты!",
        );
        info!(
            "folomkin/teamlead: curfew started ({TEAMLEAD_CURFEW_SECS}s), home=({:.1}, {:.1})",
            self.home_pos.x, self.home_pos.y
        );
    }

    pub fn finish(
        &mut self,
        ending: TeamleadEnding,
        shift: &mut ShiftState,
        profile: &mut DostavistaProfile,
        day_cycle: Option<&mut DayCycle>,
    ) {
        self.restore_cycle(day_cycle);
        self.near_home = false;
        match ending {
            TeamleadEnding::Victory => {
                self.burned_rub = 0;
                shift.money += TEAMLEAD_BONUS_RUB;
                shift.shift_earned += TEAMLEAD_BONUS_RUB;
                shift.shift_rating += TEAMLEAD_BONUS_RATING;
                shift.shift_delivered += 1;
                profile.total_earned += TEAMLEAD_BONUS_RUB;
                profile.total_rating += TEAMLEAD_BONUS_RATING;
                profile.total_delivered += 1;
                profile.rare_mission_progress = 0;
                profile.record_shift(
                    shift.shift_rating,
                    shift.shift_delivered,
                    shift.shift_earned,
                );
            }
            TeamleadEnding::Failure(_) => {
                // При провале весь заработок текущей смены сгорает в ноль,
                // при этом корректно откатываем его из profile.total_earned.
                let burned = shift.shift_earned;
                self.burned_rub = burned;
                profile.total_earned = (profile.total_earned - burned).max(0);
                shift.shift_earned = 0;
                shift.money = 0;
                profile.rare_mission_progress = 0;
                profile.record_shift(shift.shift_rating, shift.shift_delivered, 0);
            }
        }
        save_profile(profile);
        sync_leaderboard(
            profile,
            shift.shift_earned,
            shift.shift_delivered,
            shift.shift_rating,
        );
        self.phase = TeamleadPhase::Ending(ending);
        shift.modal = ActiveModal::RareEnding;
        info!(
            "folomkin/teamlead: ending -> {ending:?}, burned={}",
            self.burned_rub
        );
    }

    pub fn trigger_starved(
        &mut self,
        shift: &mut ShiftState,
        profile: &mut DostavistaProfile,
        day_cycle: Option<&mut DayCycle>,
    ) {
        self.finish(
            TeamleadEnding::Failure(TeamleadFail::Starved),
            shift,
            profile,
            day_cycle,
        );
    }

    pub fn choose_dialog(
        &mut self,
        choice_idx: usize,
        shift: &mut ShiftState,
        profile: &mut DostavistaProfile,
        day_cycle: Option<&mut DayCycle>,
    ) {
        let TeamleadPhase::Dialog(node_idx) = self.phase else {
            return;
        };
        let Some(node) = TEAMLEAD_NODES.get(node_idx) else {
            return;
        };
        let Some(choice) = node.choices.get(choice_idx) else {
            return;
        };

        if choice.surrender {
            self.finish(
                TeamleadEnding::Failure(TeamleadFail::GaveIn),
                shift,
                profile,
                day_cycle,
            );
            return;
        }

        let pressure_delta = match choice.conditional_pressure {
            Some((min_conv, fallback)) if self.conviction < min_conv => fallback,
            _ => choice.pressure_delta,
        };
        self.conviction = (self.conviction + choice.conviction_delta).clamp(0, 100);
        self.pressure = (self.pressure + pressure_delta).clamp(0, 100);
        self.last_reaction = choice.reaction.to_string();

        info!(
            "folomkin/teamlead: dialog node {node_idx} choice {choice_idx} -> conviction={}, pressure={}",
            self.conviction, self.pressure
        );

        if self.pressure >= 100 {
            self.finish(
                TeamleadEnding::Failure(TeamleadFail::Furious),
                shift,
                profile,
                day_cycle,
            );
            return;
        }

        if node_idx + 1 < TEAMLEAD_NODES.len() {
            self.phase = TeamleadPhase::Dialog(node_idx + 1);
        } else if self.pressure < 65 && self.conviction >= 55 {
            self.enter_curfew(shift, day_cycle);
        } else {
            self.finish(
                TeamleadEnding::Failure(TeamleadFail::Extorted),
                shift,
                profile,
                day_cycle,
            );
        }
    }

    pub fn dialog_view(&self) -> Option<RareDialogView> {
        let TeamleadPhase::Dialog(idx) = self.phase else {
            return None;
        };
        let node = TEAMLEAD_NODES.get(idx)?;
        Some(RareDialogView {
            speaker: node.speaker,
            body: node.text,
            reaction: self.last_reaction.clone(),
            left_label: "Убедительность",
            left_val: self.conviction,
            right_label: "Напор тимлида",
            right_val: self.pressure,
            choices: node.choices.iter().map(|c| c.label).collect(),
        })
    }

    pub fn ending_view(
        &self,
        shift: &ShiftState,
        profile: &DostavistaProfile,
    ) -> Option<RareEndingView> {
        let TeamleadPhase::Ending(ending) = self.phase else {
            return None;
        };
        let burned = self.burned_rub;
        let (title, is_victory, is_neutral, story) = match ending {
            TeamleadEnding::Victory => (
                "РЕДКАЯ МИССИЯ ВЫПОЛНЕНА · ТИМЛИД ПОХВАЛИЛ",
                true,
                false,
                format!(
                    "Ты успел в родную панельку до наступления темноты и отстоял всю выручку!\n\
                     Тимлид одобрительно кивнул, выдал аппрув на покупки и поставил на стол\n\
                     домашнюю пиццу с пельменями. «Спасибо большое доброму и заботливому тимлиду!»\n\n\
                     Награда за редкую миссию: +{TEAMLEAD_BONUS_RUB} ₽ · +{TEAMLEAD_BONUS_RATING} рейтинга Достависты"
                ),
            ),
            TeamleadEnding::Failure(TeamleadFail::GaveIn) => (
                "СМЕНА ЗАВЕРШЕНА · ОТДАЛ ВЫРУЧКУ ТИМЛИДУ",
                false,
                false,
                format!(
                    "Ты не стал спорить и отдал тимлиду всю выручку смены ({burned} ₽),\n\
                     лишь бы не перекрыли поток хрючева и не отобрали аппрув на Пятёрочку.\n\
                     Заработок за эту смену сгорел в 0 ₽, но сама смена пошла в стаж."
                ),
            ),
            TeamleadEnding::Failure(TeamleadFail::Furious) => (
                "СМЕНА ЗАВЕРШЕНА · ТИМЛИД В ЯРОСТИ",
                false,
                false,
                format!(
                    "Тимлид вышел из себя, отчитал за отсутствие аппрува и дерзость про айти-пальму,\n\
                     и забрал весь заработок смены ({burned} ₽) «в воспитательных целях».\n\
                     Заработок за эту смену сгорел в 0 ₽."
                ),
            ),
            TeamleadEnding::Failure(TeamleadFail::Extorted) => (
                "СМЕНА ЗАВЕРШЕНА · ДЕНЬГИ ОТЖАТЫ",
                false,
                false,
                format!(
                    "Аргументов не хватило — тимлид не дал аппрув, назвал бездельником\n\
                     и отжал всю выручку за смену ({burned} ₽).\n\
                     Заработок за эту смену сгорел в 0 ₽."
                ),
            ),
            TeamleadEnding::Failure(TeamleadFail::CurfewMissed) => (
                "СМЕНА ЗАВЕРШЕНА · НЕ УСПЕЛ ДО ТЕМНОТЫ",
                false,
                false,
                format!(
                    "Над городом сгустилась ночь, зажглись фонари, а ты так и не добежал до родной панельки!\n\
                     Тимлид сдержал слово: вся выручка этой смены ({burned} ₽) сгорела в ноль.\n\
                     В следующий раз держись поближе к спальному району или запасайся цикорием!"
                ),
            ),
            TeamleadEnding::Failure(TeamleadFail::Starved) => (
                "СМЕНА ЗАВЕРШЕНА · СИЛЫ ЗАКОНЧИЛИСЬ ПО ПУТИ ДОМОЙ",
                false,
                true,
                format!(
                    "Сытость упала до нуля прямо на спринте в спальный район!\n\
                     До темноты не дотянул — заработок смены ({burned} ₽) сгорел в 0 ₽."
                ),
            ),
        };
        let body = format!(
            "{story}\n\n\
             За смену в зачёт: {} зак. · {} ₽ · +{} рейт.\n\
             Всего в рейтинге: {} смен · {} ₽ ({})",
            shift.shift_delivered,
            shift.shift_earned,
            shift.shift_rating,
            profile.shifts_completed,
            profile.total_earned,
            profile.rank(),
        );
        Some(RareEndingView {
            title,
            is_victory,
            is_neutral,
            body,
            credits: "Смена записана в глобальный рейтинг · Следующая случайная редкая миссия через 400 очков рейтинга",
        })
    }
}

#[derive(Component)]
pub struct TeamleadHomeBeacon;

/// Выбирает конкретную панельку (`BuildingStyle::PanelBlock`) в спальном районе под «ДОМ»
/// и спавнит скрытый до начала спринта 3D-маяк + вывеску у входа.
pub fn spawn_teamlead_world(
    mut commands: Commands,
    plan: Res<CityPlan>,
    mut mission: ResMut<TeamleadMission>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let target_plan = Vec2::new(0.0, 170.0);
    let mut best: Option<(f32, Vec2)> = None;

    for b in &plan.buildings {
        if b.style != BuildingStyle::PanelBlock {
            continue;
        }
        let d = b.pos.distance(target_plan);
        let half = b.facing.footprint_half(b.width, b.depth);
        let dir = b.facing.dir();
        let front_local = b.pos + dir * (dir.x.abs() * half.x + dir.y.abs() * half.y + 3.5);
        let front_world = Vec2::new(
            CITY_X + front_local.x * CITY_SCALE,
            CITY_Z + front_local.y * CITY_SCALE,
        );
        if best.is_none() || d < best.unwrap().0 {
            best = Some((d, front_world));
        }
    }

    if let Some((_, front_world)) = best {
        mission.home_pos = front_world;
    }

    let beam_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.72, 0.18, 0.36),
        emissive: LinearRgba::rgb(3.6, 2.0, 0.3),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let sign_bg = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.24, 0.44),
        emissive: LinearRgba::rgb(0.3, 0.65, 1.5),
        perceptual_roughness: 0.35,
        ..default()
    });
    let sign_gold = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.80, 0.20),
        emissive: LinearRgba::rgb(3.4, 2.2, 0.35),
        perceptual_roughness: 0.25,
        ..default()
    });

    // Корневая группа маяка «ДОМ» — показывается только во время фазы RunHome.
    commands
        .spawn((
            Name::new("TeamleadHomeBeacon"),
            TeamleadHomeBeacon,
            Transform::from_xyz(mission.home_pos.x, 0.0, mission.home_pos.y),
            Visibility::Hidden,
        ))
        .with_children(|p| {
            // Высокий тёплый янтарный луч маяка.
            p.spawn((
                NotShadowCaster,
                Mesh3d(meshes.add(Cylinder::new(0.70, 68.0))),
                MeshMaterial3d(beam_mat.clone()),
                Transform::from_xyz(0.0, 34.0, 0.0),
            ));
            // Светящееся кольцо входа у подъезда.
            p.spawn((
                NotShadowCaster,
                Mesh3d(meshes.add(Cylinder::new(3.0, 0.14))),
                MeshMaterial3d(beam_mat),
                Transform::from_xyz(0.0, 0.18, 0.0),
            ));
            // Парящая табличка «ДОМ» (стилизованный домик с крышей) над входом.
            p.spawn((
                NotShadowCaster,
                Mesh3d(meshes.add(Cuboid::new(4.8, 1.5, 0.35))),
                MeshMaterial3d(sign_bg),
                Transform::from_xyz(0.0, 5.2, 0.0),
            ));
            // Золотая окантовка и силуэт крыши домика.
            for (dx, dy, sx, sy, rot_z) in [
                (0.0f32, 0.82f32, 5.0f32, 0.16f32, 0.0f32),
                (0.0, -0.82, 5.0, 0.16, 0.0),
                (-0.48, 0.25, 1.25, 0.22, 0.58),
                (0.48, 0.25, 1.25, 0.22, -0.58),
                (0.0, -0.25, 1.25, 0.82, 0.0),
            ] {
                p.spawn((
                    NotShadowCaster,
                    Mesh3d(meshes.add(Cuboid::new(sx, sy, 0.42))),
                    MeshMaterial3d(sign_gold.clone()),
                    Transform::from_xyz(dx, 5.2 + dy, 0.0)
                        .with_rotation(Quat::from_rotation_z(rot_z)),
                ));
            }
        });
}

#[allow(clippy::too_many_arguments)]
pub fn update_teamlead(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    hub: Res<RareMissionHub>,
    mut day_cycle: ResMut<DayCycle>,
    mut shift: ResMut<ShiftState>,
    mut profile: ResMut<DostavistaProfile>,
    mut mission: ResMut<TeamleadMission>,
    mut mobile: ResMut<MobileInput>,
    player_q: Query<&Transform, With<Player>>,
    mut beacon_q: Query<&mut Visibility, With<TeamleadHomeBeacon>>,
) {
    let playing = *state.get() == GameState::Playing;
    mission.near_home = false;

    if !playing || hub.active != Some(RareMissionKind::Teamlead) {
        if let Ok(mut vis) = beacon_q.single_mut() {
            *vis = Visibility::Hidden;
        }
        return;
    }

    match mission.phase {
        TeamleadPhase::Idle | TeamleadPhase::Ending(_) => {}
        TeamleadPhase::Dialog(_) => {
            for (idx, key) in [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
            ]
            .into_iter()
            .enumerate()
            {
                if keys.just_pressed(key) {
                    mission.choose_dialog(idx, &mut shift, &mut profile, Some(&mut day_cycle));
                    break;
                }
            }
        }
        TeamleadPhase::RunHome => {
            if shift.modal == ActiveModal::None {
                let dt = time.delta_secs().min(0.1);
                mission.curfew_left = (mission.curfew_left - dt).max(0.0);
                let progress = 1.0 - (mission.curfew_left / TEAMLEAD_CURFEW_SECS).clamp(0.0, 1.0);
                day_cycle.hour = CURFEW_START_HOUR + (CURFEW_END_HOUR - CURFEW_START_HOUR) * progress;
                day_cycle.paused = true;

                let mut arrived = false;
                if let Ok(tf) = player_q.single() {
                    let p_xz = Vec2::new(tf.translation.x, tf.translation.z);
                    let d = p_xz.distance(mission.home_pos);
                    mission.near_home = d <= 5.5;
                    if d <= 4.0
                        || (mission.near_home
                            && (keys.just_pressed(KeyCode::KeyE) || mobile.consume_action()))
                    {
                        arrived = true;
                    }
                }

                if arrived {
                    mission.finish(
                        TeamleadEnding::Victory,
                        &mut shift,
                        &mut profile,
                        Some(&mut day_cycle),
                    );
                } else if mission.curfew_left <= 0.0 {
                    mission.finish(
                        TeamleadEnding::Failure(TeamleadFail::CurfewMissed),
                        &mut shift,
                        &mut profile,
                        Some(&mut day_cycle),
                    );
                }
            }
        }
    }

    if let Ok(mut vis) = beacon_q.single_mut() {
        *vis = if mission.phase == TeamleadPhase::RunHome {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_started() -> (TeamleadMission, ShiftState, DostavistaProfile, DayCycle) {
        let mut m = TeamleadMission::default();
        let mut s = ShiftState {
            money: 1350,
            shift_earned: 1200,
            shift_rating: 90,
            shift_delivered: 3,
            ..default()
        };
        let mut p = DostavistaProfile {
            total_rating: 400,
            total_earned: 4200, // 3000 до смены + 1200 за текущую смену
            rare_mission_progress: 400,
            shifts_completed: 2,
            ..default()
        };
        let dc = DayCycle::default();
        m.start(&mut s, &mut p);
        (m, s, p, dc)
    }

    #[test]
    fn diplomatic_dialog_starts_curfew_and_victory_awards_bonus() {
        let (mut m, mut s, mut p, mut dc) = setup_started();
        assert_eq!(m.phase, TeamleadPhase::Dialog(0));
        assert_eq!(s.modal, ActiveModal::RareDialog);
        assert_eq!(p.rare_mission_progress, 0);

        for _ in 0..3 {
            m.choose_dialog(0, &mut s, &mut p, Some(&mut dc));
        }
        assert_eq!(m.phase, TeamleadPhase::RunHome);
        assert_eq!(s.modal, ActiveModal::None);
        assert!((dc.hour - CURFEW_START_HOUR).abs() < 1e-4);
        assert!(dc.paused);

        m.finish(TeamleadEnding::Victory, &mut s, &mut p, Some(&mut dc));
        assert_eq!(m.phase, TeamleadPhase::Ending(TeamleadEnding::Victory));
        assert_eq!(s.modal, ActiveModal::RareEnding);
        assert_eq!(s.shift_earned, 1200 + TEAMLEAD_BONUS_RUB);
        assert_eq!(p.total_earned, 4200 + TEAMLEAD_BONUS_RUB);
        assert_eq!(p.total_rating, 400 + TEAMLEAD_BONUS_RATING);
        assert_eq!(p.shifts_completed, 3);
        assert!(!dc.paused);
    }

    #[test]
    fn surrender_burns_shift_earnings_and_rolls_back_profile_total() {
        let (mut m, mut s, mut p, mut dc) = setup_started();
        m.choose_dialog(3, &mut s, &mut p, Some(&mut dc)); // сдаться на узле 0
        assert_eq!(
            m.phase,
            TeamleadPhase::Ending(TeamleadEnding::Failure(TeamleadFail::GaveIn))
        );
        assert_eq!(s.shift_earned, 0);
        assert_eq!(s.money, 0);
        assert_eq!(m.burned_rub, 1200);
        assert_eq!(p.total_earned, 3000); // вернулись к до-сменному балансу
        assert_eq!(p.shifts_completed, 3);
    }

    #[test]
    fn aggressive_dialog_triggers_furious_failure_and_burns_shift() {
        let (mut m, mut s, mut p, mut dc) = setup_started();
        m.choose_dialog(2, &mut s, &mut p, Some(&mut dc)); // pressure 55 + 30 = 85
        m.choose_dialog(2, &mut s, &mut p, Some(&mut dc)); // pressure 85 + 35 -> 100
        assert_eq!(
            m.phase,
            TeamleadPhase::Ending(TeamleadEnding::Failure(TeamleadFail::Furious))
        );
        assert_eq!(s.shift_earned, 0);
        assert_eq!(p.total_earned, 3000);
    }
}
