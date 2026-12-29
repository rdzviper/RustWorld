//! Локальное хранение рейтинга Достависты (`localStorage` в WASM, память в native).

use bevy::prelude::*;

#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "folomkin_life_dostavista_v1";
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
    pub history: Vec<ShiftRecord>,
}

impl DostavistaProfile {
    pub fn rank(&self) -> &'static str {
        rank_name(self.total_rating)
    }

    pub fn record_shift(&mut self, rating: i32, delivered: u32, earned: i32) {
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
        let mut out = format!(
            "{};{};{};{}",
            self.total_rating, self.best_shift_rating, self.total_delivered, self.total_earned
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
        Self {
            total_rating: total_rating.max(0),
            best_shift_rating: best_shift_rating.max(0),
            total_delivered,
            total_earned: total_earned.max(0),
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
            history: Vec::new(),
        };
        p.record_shift(155, 3, 2100);
        p.record_shift(80, 2, 950);
        let decoded = DostavistaProfile::deserialize(&p.serialize());
        assert_eq!(decoded, p);
        assert_eq!(decoded.best_shift_rating, 155);
        assert_eq!(decoded.rank(), "Вкусняшкиизпятёрочки-мен");
    }

    #[test]
    fn corrupt_storage_falls_back_to_default() {
        assert_eq!(DostavistaProfile::deserialize("broken"), DostavistaProfile::default());
        assert_eq!(rank_name(0), "Новичок с Тройкой");
        assert_eq!(rank_name(1200), "Айти-босс Достависты");
    }
}
