//! Финальная миссия «ТЦ Дубровка»: возврат товара без камер и диалог с Рафиком.
//!
//! Изолированный модуль форка (`MANIFEST.md`). Вся геометрия маркеров и вывески
//! привязывается динамически к `BuildingStyle::Mall` из `CityPlan`.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::island::{CITY_SCALE, CITY_X, CITY_Z};
use crate::plan::{BuildingStyle, CityPlan};
use crate::player::Player;
use crate::state::GameState;
use crate::util::rng::Rng;

use super::mobile::MobileInput;
use super::rare_missions::{RareDialogView, RareEndingView, RareMissionHub, RareMissionKind};
use super::storage::{DostavistaProfile, save_profile, sync_leaderboard};
use super::{ActiveModal, ShiftState};

pub const VICTORY_BONUS_RUB: i32 = 1500;
pub const VICTORY_BONUS_RATING: i32 = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailReason {
    RafikExploded,
    Fled,
    Starved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DubrovkaEnding {
    Victory,
    Failure(FailReason),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DubrovkaPhase {
    #[default]
    Idle,
    GoToMall,
    FindPavilion,
    Dialog(usize),
    Ending(DubrovkaEnding),
}

pub struct DialogChoice {
    pub label: &'static str,
    pub anger_delta: i32,
    pub polite_delta: i32,
    pub flee: bool,
    /// Если `Some((min_politeness, fallback_anger))` и текущая вежливость < `min_politeness`,
    /// используется `fallback_anger` вместо `anger_delta`.
    pub conditional_anger: Option<(i32, i32)>,
    pub reaction: &'static str,
}

pub struct DialogNode {
    pub speaker: &'static str,
    pub text: &'static str,
    pub choices: &'static [DialogChoice],
}

pub const DIALOG_NODES: [DialogNode; 4] = [
    DialogNode {
        speaker: "Гюзель (павильон ТЦ «Дубровка»)",
        text: "«Здравствуйте! Товар на возврат? Так, всё на месте… Сколько я вам должна за работу?\n\
               Подождите, я сейчас позвоню Рафику и уточню… Алло, Рафик? Тут курьер привёз вчерашний товар.\n\
               Что? Какая ситуация? Ух… Сейчас дам ему трубочку — поговорите с ним.»",
        choices: &[
            DialogChoice {
                label: "Терпеливо взять трубку: «Пусть хоть горшком обзовёт, лишь бы в печку не ставил»",
                anger_delta: -5,
                polite_delta: 10,
                flee: false,
                conditional_anger: None,
                reaction: "Внутренняя установка на максимум вежливости активирована.",
            },
            DialogChoice {
                label: "Промямлить: «Ой, да не надо звонить, мне и так норм, я пойду…»",
                anger_delta: 10,
                polite_delta: -5,
                flee: false,
                conditional_anger: None,
                reaction: "Гюзель настойчиво протягивает телефон — Рафик уже кричит в трубку.",
            },
            DialogChoice {
                label: "Дать дёру из ТЦ «Дубровка», пока не началось!",
                anger_delta: 0,
                polite_delta: 0,
                flee: true,
                conditional_anger: None,
                reaction: "",
            },
        ],
    },
    DialogNode {
        speaker: "Рафик (по телефону, громкая связь)",
        text: "«Слющай, дарагой! Ты же в курсе, да, что вчера произошло?! Ты видаль, какой отзыв\n\
               написала клиентша о нашем магазине?! Ты подставил меня, всех наших братьев и сестёр!\n\
               Мы стараемся, работаем, все наши братья, все сёстры — это наш хлеб! А ты сорвал продажу!»",
        choices: &[
            DialogChoice {
                label: "«Алло, добрый день! Я вас внимательно слушаю и полностью понимаю ваше огорчение.»",
                anger_delta: -20,
                polite_delta: 10,
                flee: false,
                conditional_anger: None,
                reaction: "Рафик слегка сбавил тон — не ожидал настолько мягкого голоса.",
            },
            DialogChoice {
                label: "«Извините, у меня премиальный Samsung Galaxy S8+ опять завис, я вообще ни при чём!»",
                anger_delta: 10,
                polite_delta: -5,
                flee: false,
                conditional_anger: None,
                reaction: "Рафик фыркает: «При чём тут твой Самсунг, брат?! У нас бизнес горит!»",
            },
            DialogChoice {
                label: "«Сами виноваты! Заказ надо нормально оформлять и не орать на курьера!»",
                anger_delta: 35,
                polite_delta: -25,
                flee: false,
                conditional_anger: None,
                reaction: "Трубка буквально вибрирует от крика Рафика!",
            },
            DialogChoice {
                label: "Бросить трубку на прилавок и дать дёру из ТЦ",
                anger_delta: 0,
                polite_delta: 0,
                flee: true,
                conditional_anger: None,
                reaction: "",
            },
        ],
    },
    DialogNode {
        speaker: "Рафик (по понятиям)",
        text: "«Ты вчера опоздал, клиентша ушла злая, оставила одну звезду!\n\
               Я тут семью кормлю, аренду плачу! Кто мне теперь убыток возместит, а?!\n\
               Чего молчишь, курьер?! Отвечай по-мужски, раз пришёл без камеры!»",
        choices: &[
            DialogChoice {
                label: "«Вы правы, ситуация неприятная. Товар привёз лично, в целости, без камер — как мужики.»",
                anger_delta: -25,
                polite_delta: 15,
                flee: false,
                conditional_anger: None,
                reaction: "Рафик задумался: «Хм… ладно, хоть пришёл сам, не спрятался…»",
            },
            DialogChoice {
                label: "Молча кивать, думая: «Пусть поливает, пусть почувствует себя Господином»",
                anger_delta: -15,
                polite_delta: 5,
                flee: false,
                conditional_anger: None,
                reaction: "Рафик выпускает пар и постепенно выдыхается.",
            },
            DialogChoice {
                label: "«В приложении Достависта всё по регламенту, читайте оферту и не давите!»",
                anger_delta: 25,
                polite_delta: -15,
                flee: false,
                conditional_anger: None,
                reaction: "«Какая оферта, дарагой?! Я тебе про жизнь говорю, а ты мне про приложение!»",
            },
        ],
    },
    DialogNode {
        speaker: "Рафик (развязка)",
        text: "«Ладно… коробка целая, Гюзель говорит — всё на месте.\n\
               Но скажи мне честно, курьер: ты после всей этой истории ещё и денег за возврат хочешь?!»",
        choices: &[
            DialogChoice {
                label: "«Как скажете, уважаемый. Главное — чтобы ваш бизнес и братья не пострадали, а возврат закрыт.»",
                anger_delta: -25,
                polite_delta: 15,
                flee: false,
                conditional_anger: None,
                reaction: "",
            },
            DialogChoice {
                label: "«Хотя бы на проезд по „Тройке“ и булочку из Пятёрочки, по-человечески…»",
                anger_delta: -5,
                polite_delta: 0,
                flee: false,
                conditional_anger: Some((75, 20)),
                reaction: "",
            },
            DialogChoice {
                label: "«Конечно! Мне 900 даларов за жирный возврат положено — платите немедленно!»",
                anger_delta: 40,
                polite_delta: -25,
                flee: false,
                conditional_anger: None,
                reaction: "",
            },
        ],
    },
];

#[derive(Clone, Debug)]
pub struct PavilionSpot {
    pub label: &'static str,
    pub pos: Vec2,
    pub checked: bool,
    pub is_target: bool,
}

#[derive(Resource, Debug)]
pub struct DubrovkaMission {
    pub phase: DubrovkaPhase,
    pub mall_pos: Vec2,
    pub pavilions: Vec<PavilionSpot>,
    pub politeness: i32,
    pub rafik_anger: i32,
    pub near_pavilion: Option<usize>,
    pub last_reaction: String,
    rng: Rng,
}

impl Default for DubrovkaMission {
    fn default() -> Self {
        Self {
            phase: DubrovkaPhase::Idle,
            mall_pos: Vec2::new(CITY_X + 225.0 * CITY_SCALE, CITY_Z - 81.5 * CITY_SCALE),
            pavilions: Vec::new(),
            politeness: 70,
            rafik_anger: 65,
            near_pavilion: None,
            last_reaction: String::new(),
            rng: Rng::new(0xD0B2_0B4A_2026_1229),
        }
    }
}

impl DubrovkaMission {
    pub fn is_in_field(&self) -> bool {
        matches!(
            self.phase,
            DubrovkaPhase::GoToMall | DubrovkaPhase::FindPavilion
        )
    }

    pub fn start(&mut self, shift: &mut ShiftState, profile: &mut DostavistaProfile) {
        self.phase = DubrovkaPhase::GoToMall;
        self.politeness = 70;
        self.rafik_anger = 65;
        self.near_pavilion = None;
        self.last_reaction.clear();
        // Сбрасываем счётчик редкой миссии и запоминаем последнюю миссию для анти-повтора.
        profile.rare_mission_progress = 0;
        profile.last_rare_mission = Some(RareMissionKind::Dubrovka.to_id());
        save_profile(profile);
        let n = self.pavilions.len();
        if n > 0 {
            let target_idx = self.rng.index(n);
            for (i, p) in self.pavilions.iter_mut().enumerate() {
                p.checked = false;
                p.is_target = i == target_idx;
            }
        }
        shift.modal = ActiveModal::None;
        shift.toast("★ Редкая миссия! Без камеры, как настоящие мужики — неси возврат в ТЦ «Дубровка»!");
        info!("folomkin/dubrovka: phase -> GoToMall");
    }

    pub fn reset(&mut self) {
        self.phase = DubrovkaPhase::Idle;
        self.politeness = 70;
        self.rafik_anger = 65;
        self.near_pavilion = None;
        self.last_reaction.clear();
        for p in &mut self.pavilions {
            p.checked = false;
            p.is_target = false;
        }
    }

    fn finish(
        &mut self,
        ending: DubrovkaEnding,
        shift: &mut ShiftState,
        profile: &mut DostavistaProfile,
    ) {
        if ending == DubrovkaEnding::Victory {
            shift.money += VICTORY_BONUS_RUB;
            shift.shift_earned += VICTORY_BONUS_RUB;
            shift.shift_rating += VICTORY_BONUS_RATING;
            shift.shift_delivered += 1;
            profile.total_rating += VICTORY_BONUS_RATING;
            profile.total_delivered += 1;
            profile.total_earned += VICTORY_BONUS_RUB;
        }
        profile.rare_mission_progress = 0;
        profile.record_shift(shift.shift_rating, shift.shift_delivered, shift.shift_earned);
        save_profile(profile);
        sync_leaderboard(
            profile,
            shift.shift_earned,
            shift.shift_delivered,
            shift.shift_rating,
        );
        self.phase = DubrovkaPhase::Ending(ending);
        shift.modal = ActiveModal::RareEnding;
        info!("folomkin/dubrovka: ending -> {ending:?}");
    }

    pub fn dialog_view(&self) -> Option<RareDialogView> {
        let DubrovkaPhase::Dialog(idx) = self.phase else {
            return None;
        };
        let node = DIALOG_NODES.get(idx)?;
        Some(RareDialogView {
            speaker: node.speaker,
            body: node.text,
            reaction: self.last_reaction.clone(),
            left_label: "Вежливость",
            left_val: self.politeness,
            right_label: "Гнев Рафика",
            right_val: self.rafik_anger,
            choices: node.choices.iter().map(|c| c.label).collect(),
        })
    }

    pub fn ending_view(
        &self,
        shift: &ShiftState,
        profile: &DostavistaProfile,
    ) -> Option<RareEndingView> {
        let DubrovkaPhase::Ending(ending) = self.phase else {
            return None;
        };
        let (title, is_victory, is_neutral, story) = match ending {
            DubrovkaEnding::Victory => (
                "РЕДКАЯ МИССИЯ ВЫПОЛНЕНА · ТЦ «ДУБРОВКА»",
                true,
                false,
                format!(
                    "Рафик выдохнул, признал, что ты пришёл «как настоящий мужик — без камер»,\n\
                     и велел Гюзель закрыть возврат и выдать тебе премию!\n\n\
                     Отзыв в Достависте (★★★★★ 5.0):\n\
                     «Вежливый, стрессоустойчивый курьер. Привёз возврат лично в ТЦ „Дубровка“,\n\
                     достойно выдержал разговор по понятиям. Премиальный сервис!»\n\n\
                     Награда за редкую миссию: +{VICTORY_BONUS_RUB} ₽ · +{VICTORY_BONUS_RATING} рейтинга Достависты"
                ),
            ),
            DubrovkaEnding::Failure(FailReason::RafikExploded) => (
                "СМЕНА ЗАВЕРШЕНА · РАФИК ВЗОРВАЛСЯ",
                false,
                false,
                "Терпения не хватило — Рафик перешёл на ультразвук, накричал на всю Дубровку\n\
                 и пожаловался в поддержку Достависты. Возврат пришлось оставить на прилавке.\n\n\
                 Отзыв в Достависте (★☆☆☆☆ 1.0):\n\
                 «Дерзкий курьер, пререкался по телефону, подставил всех наших братьев и сестёр!\n\
                 Больше не вызывайте его в ТЦ „Дубровка“!»"
                    .to_string(),
            ),
            DubrovkaEnding::Failure(FailReason::Fled) => (
                "СМЕНА ЗАВЕРШЕНА · ДАЛ ДЁРУ",
                false,
                false,
                "Ты решил не испытывать судьбу и технично дал дёру из ТЦ «Дубровка» до метро,\n\
                 пока Рафик раскручивал разговор по понятиям. Возврат остался незакрытым.\n\n\
                 Отзыв в Достависте (★☆☆☆☆ 1.0):\n\
                 «Курьер бросил трубку и убежал из павильона. В ТЦ больше не пускать!»"
                    .to_string(),
            ),
            DubrovkaEnding::Failure(FailReason::Starved) => (
                "СМЕНА ЗАВЕРШЕНА · СИЛЫ ЗАКОНЧИЛИСЬ",
                false,
                true,
                "Сытость упала до нуля прямо на пути к павильону Рафика!\n\
                 Надо было заскочить в «Пятёрочку» за кружкой цикория и булочкой перед походом.\n\n\
                 Отзыв в Достависте (★☆☆☆☆ 1.0):\n\
                 «Курьер не дошёл до павильона — сказал, что сел и Samsung S8+, и сам курьер.»"
                    .to_string(),
            ),
        };
        let body = format!(
            "{story}\n\n\
             За смену: {} зак. · {} ₽ · +{} рейт.\n\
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

    pub fn trigger_starved(&mut self, shift: &mut ShiftState, profile: &mut DostavistaProfile) {
        self.finish(DubrovkaEnding::Failure(FailReason::Starved), shift, profile);
    }

    pub fn choose_dialog(
        &mut self,
        choice_idx: usize,
        shift: &mut ShiftState,
        profile: &mut DostavistaProfile,
    ) {
        let DubrovkaPhase::Dialog(node_idx) = self.phase else {
            return;
        };
        let Some(node) = DIALOG_NODES.get(node_idx) else {
            return;
        };
        let Some(choice) = node.choices.get(choice_idx) else {
            return;
        };

        if choice.flee {
            self.finish(DubrovkaEnding::Failure(FailReason::Fled), shift, profile);
            return;
        }

        let anger_delta = match choice.conditional_anger {
            Some((min_pol, fallback)) if self.politeness < min_pol => fallback,
            _ => choice.anger_delta,
        };
        self.politeness = (self.politeness + choice.polite_delta).clamp(0, 100);
        self.rafik_anger = (self.rafik_anger + anger_delta).clamp(0, 100);
        self.last_reaction = choice.reaction.to_string();

        info!(
            "folomkin/dubrovka: dialog node {node_idx} choice {choice_idx} -> anger={}, politeness={}",
            self.rafik_anger, self.politeness
        );

        if self.rafik_anger >= 100 {
            self.finish(
                DubrovkaEnding::Failure(FailReason::RafikExploded),
                shift,
                profile,
            );
            return;
        }

        if node_idx + 1 < DIALOG_NODES.len() {
            self.phase = DubrovkaPhase::Dialog(node_idx + 1);
        } else if self.rafik_anger < 55 && self.politeness >= 60 {
            self.finish(DubrovkaEnding::Victory, shift, profile);
        } else {
            self.finish(
                DubrovkaEnding::Failure(FailReason::RafikExploded),
                shift,
                profile,
            );
        }
    }

    pub fn nearest_unchecked_pavilion(&self, player_xz: Vec2) -> Option<(Vec2, &'static str, usize)> {
        let mut remaining = 0usize;
        let mut best: Option<(Vec2, &'static str, f32)> = None;
        for p in &self.pavilions {
            if p.checked {
                continue;
            }
            remaining += 1;
            let d = player_xz.distance(p.pos);
            if best.is_none() || d < best.unwrap().2 {
                best = Some((p.pos, p.label, d));
            }
        }
        best.map(|(pos, label, _)| (pos, label, remaining))
    }
}

#[derive(Component)]
pub struct DubrovkaMallBeacon;

#[derive(Component)]
pub struct DubrovkaPavilionMarker(pub usize);

/// Спавн вывески «ТЦ ДУБРОВКА» над Торговым кварталом и маркеров 3 павильонов из `CityPlan`.
pub fn spawn_dubrovka_world(
    mut commands: Commands,
    plan: Res<CityPlan>,
    mut mission: ResMut<DubrovkaMission>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut main_mall_world = Vec2::new(CITY_X + 225.0 * CITY_SCALE, CITY_Z - 102.0 * CITY_SCALE);
    let mut main_mall_front = Vec2::new(CITY_X + 225.0 * CITY_SCALE, CITY_Z - 82.0 * CITY_SCALE);
    let mut boutique_entries: Vec<Vec2> = Vec::new();

    for b in &plan.buildings {
        if b.style != BuildingStyle::Mall {
            continue;
        }
        let world_c = Vec2::new(CITY_X + b.pos.x * CITY_SCALE, CITY_Z + b.pos.y * CITY_SCALE);
        let half = b.facing.footprint_half(b.width, b.depth);
        let dir = b.facing.dir();
        let front_local = b.pos + dir * (dir.x.abs() * half.x + dir.y.abs() * half.y + 3.5);
        let front_world = Vec2::new(
            CITY_X + front_local.x * CITY_SCALE,
            CITY_Z + front_local.y * CITY_SCALE,
        );
        if b.width > 40.0 {
            main_mall_world = world_c;
            main_mall_front = front_world;
        } else {
            boutique_entries.push(front_world);
        }
    }

    mission.mall_pos = main_mall_front;
    boutique_entries.sort_by(|a, b| a.x.total_cmp(&b.x));
    let labels = ["Ряд Б-14", "Ряд В-07", "Ряд Г-22"];
    mission.pavilions.clear();
    if boutique_entries.len() >= 3 {
        let picks = [0, boutique_entries.len() / 2, boutique_entries.len() - 1];
        for (idx, &bi) in picks.iter().enumerate() {
            mission.pavilions.push(PavilionSpot {
                label: labels[idx],
                pos: boutique_entries[bi],
                checked: false,
                is_target: idx == 1,
            });
        }
    } else {
        for (idx, dx) in [-12.0f32, 0.0, 12.0].into_iter().enumerate() {
            mission.pavilions.push(PavilionSpot {
                label: labels[idx],
                pos: main_mall_front + Vec2::new(dx, 14.0),
                checked: false,
                is_target: idx == 1,
            });
        }
    }
    mission.reset();

    // Вывеска «ТЦ ДУБРОВКА» на крыше главного здания ТЦ (фирменный янтарно-синий короб).
    let sign_bg = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.24, 0.52),
        emissive: LinearRgba::rgb(0.35, 0.85, 2.2),
        perceptual_roughness: 0.35,
        ..default()
    });
    let sign_accent = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.72, 0.14),
        emissive: LinearRgba::rgb(3.2, 1.9, 0.25),
        perceptual_roughness: 0.3,
        ..default()
    });
    let beacon_mall = materials.add(StandardMaterial {
        base_color: Color::srgba(0.95, 0.26, 0.85, 0.36),
        emissive: LinearRgba::rgb(3.2, 0.55, 2.8),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let beacon_pav = materials.add(StandardMaterial {
        base_color: Color::srgba(0.22, 0.84, 1.0, 0.38),
        emissive: LinearRgba::rgb(0.4, 2.4, 3.2),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });

    // Крыша 2-этажного Mall в мировых единицах (~8.5 м) — ставим яркую вывеску по южному краю.
    let sign_z = main_mall_world.y + 8.0;
    commands
        .spawn((
            Name::new("DubrovkaMallSign"),
            Transform::from_xyz(main_mall_world.x, 9.2, sign_z),
            Visibility::default(),
        ))
        .with_children(|s| {
            s.spawn((
                Mesh3d(meshes.add(Cuboid::new(18.0, 2.4, 0.6))),
                MeshMaterial3d(sign_bg),
                Transform::default(),
            ));
            // Светящиеся золотые полосы сверху и снизу вывески.
            for dy in [-1.3f32, 1.3] {
                s.spawn((
                    Mesh3d(meshes.add(Cuboid::new(18.4, 0.24, 0.75))),
                    MeshMaterial3d(sign_accent.clone()),
                    Transform::from_xyz(0.0, dy, 0.0),
                ));
            }
            // Стилизованная буква «Д» в центре вывески (Дубровка).
            for (dx, dy, sx, sy) in [
                (0.0f32, 0.65f32, 2.4f32, 0.26f32),
                (-0.85, 0.0, 0.30, 1.35),
                (0.85, 0.0, 0.30, 1.35),
                (0.0, -0.62, 3.0, 0.26),
                (-1.35, -0.82, 0.28, 0.42),
                (1.35, -0.82, 0.28, 0.42),
            ] {
                s.spawn((
                    Mesh3d(meshes.add(Cuboid::new(sx, sy, 0.22))),
                    MeshMaterial3d(sign_accent.clone()),
                    Transform::from_xyz(dx, dy, 0.36),
                ));
            }
        });

    // Высокий маяк входа на площадь ТЦ «Дубровка».
    commands.spawn((
        Name::new("DubrovkaMallBeacon"),
        DubrovkaMallBeacon,
        NotShadowCaster,
        Mesh3d(meshes.add(Cylinder::new(0.75, 68.0))),
        MeshMaterial3d(beacon_mall),
        Transform::from_xyz(main_mall_front.x, 34.0, main_mall_front.y),
        Visibility::Hidden,
    ));

    // Маркеры 3 павильонов на площади перед бутиками.
    for (idx, pav) in mission.pavilions.iter().enumerate() {
        commands
            .spawn((
                Name::new(format!("DubrovkaPavilion_{idx}")),
                DubrovkaPavilionMarker(idx),
                Transform::from_xyz(pav.pos.x, 0.0, pav.pos.y),
                Visibility::Hidden,
            ))
            .with_children(|p| {
                p.spawn((
                    NotShadowCaster,
                    Mesh3d(meshes.add(Cylinder::new(0.32, 18.0))),
                    MeshMaterial3d(beacon_pav.clone()),
                    Transform::from_xyz(0.0, 9.0, 0.0),
                ));
                p.spawn((
                    NotShadowCaster,
                    Mesh3d(meshes.add(Cylinder::new(2.4, 0.12))),
                    MeshMaterial3d(beacon_pav.clone()),
                    Transform::from_xyz(0.0, 0.18, 0.0),
                ));
            });
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_dubrovka(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    hub: Res<RareMissionHub>,
    mut shift: ResMut<ShiftState>,
    mut profile: ResMut<DostavistaProfile>,
    mut mission: ResMut<DubrovkaMission>,
    mut mobile: ResMut<MobileInput>,
    player_q: Query<&Transform, With<Player>>,
    mut mall_beacon_q: Query<&mut Visibility, With<DubrovkaMallBeacon>>,
    mut pav_q: Query<
        (&DubrovkaPavilionMarker, &mut Visibility),
        Without<DubrovkaMallBeacon>,
    >,
) {
    let playing = *state.get() == GameState::Playing;
    mission.near_pavilion = None;

    if !playing || hub.active != Some(RareMissionKind::Dubrovka) {
        if let Ok(mut vis) = mall_beacon_q.single_mut() {
            *vis = Visibility::Hidden;
        }
        for (_, mut vis) in &mut pav_q {
            *vis = Visibility::Hidden;
        }
        return;
    }

    match mission.phase {
        DubrovkaPhase::Idle | DubrovkaPhase::Ending(_) => {}
        DubrovkaPhase::GoToMall => {
            if shift.modal == ActiveModal::None
                && let Ok(tf) = player_q.single()
            {
                let p_xz = Vec2::new(tf.translation.x, tf.translation.z);
                if p_xz.distance(mission.mall_pos) <= 18.0 {
                    mission.phase = DubrovkaPhase::FindPavilion;
                    shift.toast(
                        "Ты у ТЦ «Дубровка»! Samsung Galaxy S8+ глючит — проверь 3 павильона на площади",
                    );
                    info!("folomkin/dubrovka: phase -> FindPavilion");
                }
            }
        }
        DubrovkaPhase::FindPavilion => {
            if shift.modal == ActiveModal::None
                && let Ok(tf) = player_q.single()
            {
                let p_xz = Vec2::new(tf.translation.x, tf.translation.z);
                let mut near: Option<usize> = None;
                let mut hit: Option<usize> = None;
                for (i, pav) in mission.pavilions.iter().enumerate() {
                    if pav.checked {
                        continue;
                    }
                    let d = p_xz.distance(pav.pos);
                    if d <= 5.0 {
                        near = Some(i);
                    }
                    if d <= 3.1
                        || (d <= 5.0
                            && (keys.just_pressed(KeyCode::KeyE) || mobile.consume_action()))
                    {
                        hit = Some(i);
                        break;
                    }
                }
                mission.near_pavilion = near;
                if let Some(i) = hit {
                    let is_target = mission.pavilions[i].is_target;
                    let label = mission.pavilions[i].label;
                    mission.pavilions[i].checked = true;
                    if is_target {
                        mission.phase = DubrovkaPhase::Dialog(0);
                        shift.modal = ActiveModal::RareDialog;
                        info!("folomkin/dubrovka: entered target pavilion {label} -> Dialog(0)");
                    } else {
                        shift.toast(format!(
                            "Павильон {label} — не тот! Samsung Galaxy S8+ тупит, ищи соседний ряд"
                        ));
                        info!("folomkin/dubrovka: checked wrong pavilion {label}");
                    }
                }
            }
        }
        DubrovkaPhase::Dialog(_) => {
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
                    mission.choose_dialog(idx, &mut shift, &mut profile);
                    break;
                }
            }
        }
    }

    // Синхронизация видимости 3D-маяков ТЦ и павильонов.
    if let Ok(mut vis) = mall_beacon_q.single_mut() {
        *vis = if mission.phase == DubrovkaPhase::GoToMall {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for (marker, mut vis) in &mut pav_q {
        let show = mission.phase == DubrovkaPhase::FindPavilion
            && mission
                .pavilions
                .get(marker.0)
                .is_some_and(|p| !p.checked);
        *vis = if show {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started_dialog() -> (DubrovkaMission, ShiftState, DostavistaProfile) {
        let mut m = DubrovkaMission::default();
        let mut s = ShiftState::default();
        let mut p = DostavistaProfile {
            total_rating: 400,
            rare_mission_progress: 400,
            ..default()
        };
        m.start(&mut s, &mut p);
        m.phase = DubrovkaPhase::Dialog(0);
        s.modal = ActiveModal::RareDialog;
        (m, s, p)
    }

    #[test]
    fn polite_path_wins_dubrovka_and_awards_bonus() {
        let (mut m, mut s, mut p) = started_dialog();
        assert_eq!(p.rare_mission_progress, 0);
        // Вежливые выборы на всех 4 узлах (индекс 0).
        for _ in 0..4 {
            m.choose_dialog(0, &mut s, &mut p);
        }
        assert_eq!(m.phase, DubrovkaPhase::Ending(DubrovkaEnding::Victory));
        assert_eq!(s.modal, ActiveModal::RareEnding);
        assert_eq!(p.total_rating, 400 + VICTORY_BONUS_RATING);
        assert_eq!(p.rare_mission_progress, 0);
        assert_eq!(p.shifts_completed, 1);
        assert_eq!(s.money, 150 + VICTORY_BONUS_RUB);
        m.reset();
        assert_eq!(m.phase, DubrovkaPhase::Idle);
    }

    #[test]
    fn aggressive_path_triggers_rafik_explosion_failure() {
        let (mut m, mut s, mut p) = started_dialog();
        m.choose_dialog(1, &mut s, &mut p); // anger 65 -> 75
        m.choose_dialog(2, &mut s, &mut p); // anger 75 + 35 -> 100 => explosion
        assert_eq!(
            m.phase,
            DubrovkaPhase::Ending(DubrovkaEnding::Failure(FailReason::RafikExploded))
        );
        assert_eq!(s.modal, ActiveModal::RareEnding);
    }

    #[test]
    fn fleeing_immediately_fails_mission() {
        let (mut m, mut s, mut p) = started_dialog();
        m.choose_dialog(2, &mut s, &mut p); // Дать дёру на узле 0
        assert_eq!(
            m.phase,
            DubrovkaPhase::Ending(DubrovkaEnding::Failure(FailReason::Fled))
        );
        // Некорректный индекс не паникует.
        m.choose_dialog(99, &mut s, &mut p);
    }
}
