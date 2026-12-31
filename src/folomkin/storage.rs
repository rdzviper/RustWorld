//! Локальное хранение профиля курьера (`localStorage` в WASM) и мост к веб-рейтингу.

use bevy::prelude::*;

use super::rare_missions::RARE_MISSION_THRESHOLD;

#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "folomkin_life_dostavista_v1";
#[cfg(target_arch = "wasm32")]
const FORCE_RARE_KEY: &str = "folomkin_life_force_rare_v1";
const MAX_HISTORY: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShiftRecord {
    pub rating: i32,
    pub delivered: u32,
    pub earned: i32,
}

#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct DostavistaProfile {
    pub total_rating: i32,
    pub best_shift_rating: i32,
    pub total_delivered: u32,
    pub total_earned: i32,
    pub shifts_completed: u32,
    /// Накопленные очки рейтинга до следующей случайной редкой миссии (сбрасываются при старте миссии).
    pub rare_mission_progress: i32,
    /// ID последней сыгранной редкой миссии (для защиты от повтора подряд).
    pub last_rare_mission: Option<u8>,
    pub history: Vec<ShiftRecord>,
}

impl DostavistaProfile {
    pub fn rank(&self) -> &'static str {
        rank_name(self.total_rating)
    }

    /// Начисляет рейтинг за обычный заказ: в общий счёт и в прогресс редкой миссии.
    pub fn add_order_rating(&mut self, rating: i32) {
        self.total_rating += rating;
        self.rare_mission_progress += rating;
    }

    pub fn record_shift(&mut self, rating: i32, delivered: u32, earned: i32) {
        self.shifts_completed += 1;
        if rating > self.best_shift_rating {
            self.best_shift_rating = rating;
        }
        self.history.insert(
            0,
            ShiftRecord {
                rating,
                delivered,
                earned,
            },
        );
        self.history.truncate(MAX_HISTORY);
    }

    pub fn serialize(&self) -> String {
        let last_str = self
            .last_rare_mission
            .map(|id| id.to_string())
            .unwrap_or_default();
        let mut out = format!(
            "{};{};{};{};{};{};{}",
            self.total_rating,
            self.best_shift_rating,
            self.total_delivered,
            self.total_earned,
            self.shifts_completed,
            self.rare_mission_progress,
            last_str
        );
        for rec in &self.history {
            out.push('\n');
            out.push_str(&format!("{}|{}|{}", rec.rating, rec.delivered, rec.earned));
        }
        out
    }

    pub fn deserialize(raw: &str) -> Self {
        let mut lines = raw.lines();
        let Some(header) = lines.next() else {
            return Self::default();
        };
        let parts: Vec<&str> = header.split(';').collect();
        if parts.len() < 4 {
            return Self::default();
        }
        let Ok(total_rating) = parts[0].parse::<i32>() else {
            return Self::default();
        };
        let best_shift_rating = parts[1].parse::<i32>().unwrap_or(0);
        let total_delivered = parts[2].parse::<u32>().unwrap_or(0);
        let total_earned = parts[3].parse::<i32>().unwrap_or(0);
        let mut history = Vec::new();
        for line in lines.take(MAX_HISTORY) {
            let cols: Vec<&str> = line.split('|').collect();
            if cols.len() == 3
                && let (Ok(rating), Ok(delivered), Ok(earned)) = (
                    cols[0].parse::<i32>(),
                    cols[1].parse::<u32>(),
                    cols[2].parse::<i32>(),
                )
            {
                history.push(ShiftRecord {
                    rating,
                    delivered,
                    earned,
                });
            }
        }
        let total_rating = total_rating.max(0);
        let shifts_completed = parts
            .get(4)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(history.len() as u32);
        let rare_mission_progress = parts
            .get(5)
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(total_rating % RARE_MISSION_THRESHOLD)
            .max(0);
        let last_rare_mission = parts.get(6).and_then(|s| s.parse::<u8>().ok());
        Self {
            total_rating,
            best_shift_rating: best_shift_rating.max(0),
            total_delivered,
            total_earned: total_earned.max(0),
            shifts_completed,
            rare_mission_progress,
            last_rare_mission,
            history,
        }
    }
}

pub fn rank_name(total_rating: i32) -> &'static str {
    if total_rating >= 1000 {
        "Айти-босс Достависты"
    } else if total_rating >= 600 {
        "Почти как Лёха Хомяков"
    } else if total_rating >= 350 {
        "Вкусняшкиизпятёрочки-мен"
    } else if total_rating >= 180 {
        "Мастер дальняка"
    } else if total_rating >= 60 {
        "Растрясатель жирка"
    } else {
        "Новичок с Тройкой"
    }
}

pub fn load_profile() -> DostavistaProfile {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten())
            && let Ok(Some(raw)) = storage.get_item(STORAGE_KEY)
        {
            return DostavistaProfile::deserialize(&raw);
        }
    }
    DostavistaProfile::default()
}

pub fn save_profile(profile: &DostavistaProfile) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.set_item(STORAGE_KEY, &profile.serialize());
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = profile;
}

/// Читает и однократно очищает тестовый оверрайд редкой миссии из `localStorage`
/// (`folomkin_life_force_rare_v1 = "teamlead" | "dubrovka"`).
pub fn consume_forced_rare_mission() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten())
            && let Ok(Some(val)) = storage.get_item(FORCE_RARE_KEY)
        {
            let _ = storage.remove_item(FORCE_RARE_KEY);
            let trimmed = val.trim().to_ascii_lowercase();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

#[cfg(target_arch = "wasm32")]
mod web_bridge {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = window, js_name = __folomkinSetScreen)]
        pub fn js_set_screen(screen: &str);

        #[wasm_bindgen(js_namespace = window, js_name = __folomkinSyncScore)]
        pub fn js_sync_score(
            shifts: u32,
            total_earned: i32,
            total_delivered: u32,
            total_rating: i32,
            shift_earned: i32,
            shift_delivered: u32,
            shift_rating: i32,
        );

        #[wasm_bindgen(js_namespace = window, js_name = __folomkinIsTyping)]
        pub fn js_is_typing() -> bool;

        #[wasm_bindgen(js_namespace = window, js_name = __folomkinQueryParam)]
        pub fn js_query_param(name: &str) -> String;
    }
}

/// Уведомляет HTML-оболочку о текущем экране (`"menu"`, `"playing"`, `"shift_end"`).
pub fn notify_screen(screen: &str) {
    #[cfg(target_arch = "wasm32")]
    web_bridge::js_set_screen(screen);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = screen;
}

/// Отправляет актуальные итоги завершённой смены на глобальный рейтинг (`folomkin.wiki/api/leaderboard`).
pub fn sync_leaderboard(
    profile: &DostavistaProfile,
    shift_earned: i32,
    shift_delivered: u32,
    shift_rating: i32,
) {
    #[cfg(target_arch = "wasm32")]
    web_bridge::js_sync_score(
        profile.shifts_completed,
        profile.total_earned,
        profile.total_delivered,
        profile.total_rating,
        shift_earned,
        shift_delivered,
        shift_rating,
    );
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (profile, shift_earned, shift_delivered, shift_rating);
}

/// True, если фокус сейчас в HTML-поле ввода имени (чтобы Bevy не перехватывал Enter/Space).
pub fn is_typing_in_ui() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_bridge::js_is_typing()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

/// Читает query-параметр URL в WASM (например `?ny=0`) или env `RW_<NAME>` на native.
pub fn query_param(name: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let v = web_bridge::js_query_param(name);
        let trimmed = v.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var(format!("RW_{}", name.to_ascii_uppercase()))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_roundtrip_preserves_stats_and_history() {
        let mut p = DostavistaProfile {
            total_rating: 410,
            best_shift_rating: 120,
            total_delivered: 9,
            total_earned: 6200,
            shifts_completed: 2,
            rare_mission_progress: 140,
            last_rare_mission: Some(1),
            history: Vec::new(),
        };
        p.record_shift(155, 3, 2100);
        p.record_shift(80, 2, 950);
        let decoded = DostavistaProfile::deserialize(&p.serialize());
        assert_eq!(decoded, p);
        assert_eq!(decoded.shifts_completed, 4);
        assert_eq!(decoded.best_shift_rating, 155);
        assert_eq!(decoded.rank(), "Вкусняшкиизпятёрочки-мен");
    }

    #[test]
    fn v1_storage_migrates_cleanly() {
        let decoded = DostavistaProfile::deserialize("450;120;8;3000\n120|3|1500");
        assert_eq!(decoded.total_rating, 450);
        assert_eq!(decoded.shifts_completed, 1);
        assert_eq!(decoded.rare_mission_progress, 50);
    }

    #[test]
    fn corrupt_storage_falls_back_to_default() {
        assert_eq!(
            DostavistaProfile::deserialize("broken"),
            DostavistaProfile::default()
        );
        assert_eq!(rank_name(0), "Новичок с Тройкой");
        assert_eq!(rank_name(1200), "Айти-босс Достависты");
    }
}
