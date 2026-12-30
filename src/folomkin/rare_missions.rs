//! Общий диспетчер суперредких случайных миссий («ТЦ Дубровка», «Тимлид» и будущие эвенты).
//!
//! Вынесен согласно `plan-003` («Make the change easy, then make the change»),
//! чтобы добавление новых редких миссий не требовало дублирования HUD-модалок.

use bevy::prelude::*;

use crate::util::rng::Rng;

use super::storage::{DostavistaProfile, consume_forced_rare_mission};

/// Порог очков рейтинга для выпадения следующей случайной редкой миссии.
pub const RARE_MISSION_THRESHOLD: i32 = 400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RareMissionKind {
    #[default]
    Dubrovka,
    Teamlead,
}

pub const RARE_MISSION_POOL: &[RareMissionKind] = &[
    RareMissionKind::Dubrovka,
    RareMissionKind::Teamlead,
];

impl RareMissionKind {
    pub fn to_id(self) -> u8 {
        match self {
            RareMissionKind::Dubrovka => 0,
            RareMissionKind::Teamlead => 1,
        }
    }

    pub fn from_id(id: u8) -> Option<Self> {
        match id {
            0 => Some(RareMissionKind::Dubrovka),
            1 => Some(RareMissionKind::Teamlead),
            _ => None,
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "dubrovka" => Some(RareMissionKind::Dubrovka),
            "teamlead" | "timlid" => Some(RareMissionKind::Teamlead),
            _ => None,
        }
    }

    pub fn banner_title(self) -> &'static str {
        match self {
            RareMissionKind::Dubrovka => "★ [M] РЕДКАЯ МИССИЯ: ТЦ «Дубровка»",
            RareMissionKind::Teamlead => "★ [M] РЕДКАЯ МИССИЯ: Звонок Тимлида",
        }
    }

    pub fn banner_subtitle(self) -> &'static str {
        match self {
            RareMissionKind::Dubrovka => "Кликни или жми M — возврат без камер",
            RareMissionKind::Teamlead => "Кликни или жми M — отжим денег и домой до темноты",
        }
    }

    pub fn toast_unlocked(self) -> &'static str {
        match self {
            RareMissionKind::Dubrovka => {
                "★ Суперредкая миссия: ТЦ «Дубровка»! Нажми [M] или баннер сверху"
            }
            RareMissionKind::Teamlead => {
                "★ Суперредкая миссия: Звонок Тимлида! Нажми [M] или баннер сверху"
            }
        }
    }
}

/// Единое представление диалоговой модалки для любой редкой миссии.
pub struct RareDialogView {
    pub speaker: &'static str,
    pub body: &'static str,
    pub reaction: String,
    pub left_label: &'static str,
    pub left_val: i32,
    pub right_label: &'static str,
    pub right_val: i32,
    pub choices: Vec<&'static str>,
}

/// Единое представление экрана итогов любой редкой миссии.
pub struct RareEndingView {
    pub title: &'static str,
    pub is_victory: bool,
    pub is_neutral: bool,
    pub body: String,
    pub credits: &'static str,
}

/// Единый ресурс состояния пула редких миссий.
#[derive(Resource, Debug)]
pub struct RareMissionHub {
    /// Выпавшая, но ещё не принятая игроком миссия (показывает баннер `[M]`).
    pub offered: Option<RareMissionKind>,
    /// Активно выполняемая редкая миссия (ставит на паузу обычные заказы).
    pub active: Option<RareMissionKind>,
    rng: Rng,
}

impl Default for RareMissionHub {
    fn default() -> Self {
        Self {
            offered: None,
            active: None,
            rng: Rng::new(0xFA1E_5010_2026_1230),
        }
    }
}

impl RareMissionHub {
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// Выбирает следующую миссию из пула с учётом тестового оверрайда и защиты от повтора подряд.
    pub fn roll_kind(&mut self, last_id: Option<u8>, forced: Option<&str>) -> RareMissionKind {
        if let Some(key) = forced
            && let Some(kind) = RareMissionKind::from_key(key)
        {
            info!("folomkin/rare: forced roll -> {kind:?}");
            return kind;
        }
        let last_kind = last_id.and_then(RareMissionKind::from_id);
        let candidates: Vec<RareMissionKind> = if RARE_MISSION_POOL.len() > 1 {
            RARE_MISSION_POOL
                .iter()
                .copied()
                .filter(|&k| Some(k) != last_kind)
                .collect()
        } else {
            RARE_MISSION_POOL.to_vec()
        };
        let pool = if candidates.is_empty() {
            RARE_MISSION_POOL
        } else {
            candidates.as_slice()
        };
        let picked = pool[self.rng.index(pool.len())];
        info!("folomkin/rare: rolled {picked:?} (last={last_kind:?})");
        picked
    }

    /// Проверяет порог 400 очков и при достижении предлагает случайную миссию.
    /// Возвращает `Some(kind)` в момент нового выпадения.
    pub fn maybe_offer(&mut self, profile: &DostavistaProfile) -> Option<RareMissionKind> {
        if self.active.is_some() || self.offered.is_some() {
            return None;
        }
        if profile.rare_mission_progress < RARE_MISSION_THRESHOLD {
            return None;
        }
        let forced = consume_forced_rare_mission();
        let kind = self.roll_kind(profile.last_rare_mission, forced.as_deref());
        self.offered = Some(kind);
        Some(kind)
    }

    /// Сброс диспетчера при рестарте смены (и начальной инициализации).
    pub fn reset(&mut self, profile: &DostavistaProfile) {
        self.active = None;
        self.offered = None;
        let _ = self.maybe_offer(profile);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anti_repeat_avoids_same_mission_twice_in_a_row() {
        let mut hub = RareMissionHub::default();
        for _ in 0..8 {
            assert_eq!(
                hub.roll_kind(Some(RareMissionKind::Dubrovka.to_id()), None),
                RareMissionKind::Teamlead
            );
            assert_eq!(
                hub.roll_kind(Some(RareMissionKind::Teamlead.to_id()), None),
                RareMissionKind::Dubrovka
            );
        }
    }

    #[test]
    fn forced_key_overrides_random_roll() {
        let mut hub = RareMissionHub::default();
        assert_eq!(
            hub.roll_kind(Some(RareMissionKind::Teamlead.to_id()), Some("teamlead")),
            RareMissionKind::Teamlead
        );
        assert_eq!(
            hub.roll_kind(Some(RareMissionKind::Dubrovka.to_id()), Some("dubrovka")),
            RareMissionKind::Dubrovka
        );
    }
}
