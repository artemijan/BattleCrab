//! Port of `data/xml/HitConditionBonusData` — the auto-attack hit-chance
//! modifiers from `data/stats/hitConditionBonus.xml`. The `rain` term is
//! parsed but never applied: there is no weather (Java's rain check is
//! commented out upstream too). The `dark` term **is** applied — the caller
//! passes `game_time::is_night_at`, the same clock the night spawns use.

use crate::xml;
use quick_xml::events::Event;

pub const HIT_CONDITION_BONUS_FILE: &str = "data/stats/hitConditionBonus.xml";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HitConditionBonusData {
    pub front_bonus: f64,
    pub side_bonus: f64,
    pub back_bonus: f64,
    pub high_bonus: f64,
    pub low_bonus: f64,
    pub dark_bonus: f64,
}

impl Default for HitConditionBonusData {
    /// The stock XML values, doubling as the no-file default.
    fn default() -> Self {
        Self {
            front_bonus: 0.0,
            side_bonus: 5.0,
            back_bonus: 10.0,
            high_bonus: 3.0,
            low_bonus: -3.0,
            dark_bonus: -10.0,
        }
    }
}

impl HitConditionBonusData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut out = Self::default();
        if let Ok(content) =
            std::fs::read_to_string(format!("{file_path}{HIT_CONDITION_BONUS_FILE}"))
        {
            for event in xml::events(&content) {
                let e = match event {
                    Event::Empty(e) | Event::Start(e) => e,
                    _ => continue,
                };
                let val = e
                    .attributes()
                    .flatten()
                    .find(|a| a.key.as_ref() == "val")
                    .and_then(|a| a.value.parse::<f64>().ok());
                let Some(val) = val else { continue };
                match e.name().as_ref() {
                    "front" => out.front_bonus = val,
                    "side" => out.side_bonus = val,
                    "back" => out.back_bonus = val,
                    "high" => out.high_bonus = val,
                    "low" => out.low_bonus = val,
                    "dark" => out.dark_bonus = val,
                    _ => {}
                }
            }
        }
        out
    }

    /// `getConditionBonus`, minus the rain term (no weather): 100 base,
    /// ± elevation (z-diff > 50), + `dark` at night, + position bonus, as a
    /// multiplier (Java divides by 100), floored at 0.
    ///
    /// `is_night` is Java's `GameTimeTaskManager.isNight()`, passed in rather
    /// than read here so the data layer stays clock-free.
    pub fn condition_bonus(
        &self,
        attacker_z: i32,
        target_z: i32,
        position: crate::model::movement::Position,
        is_night: bool,
    ) -> f64 {
        use crate::model::movement::Position;
        let mut modifier = 100.0;
        if attacker_z - target_z > 50 {
            modifier += self.high_bonus;
        } else if attacker_z - target_z < -50 {
            modifier += self.low_bonus;
        }
        if is_night {
            modifier += self.dark_bonus;
        }
        modifier += match position {
            Position::Side => self.side_bonus,
            Position::Back => self.back_bonus,
            Position::Front => self.front_bonus,
        };
        (modifier / 100.0).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::movement::Position;

    /// Percent points on a base of 100: the height past 50, the night, and
    /// where the attacker stands.
    #[test]
    fn height_night_and_position_add_up() {
        let data = HitConditionBonusData {
            front_bonus: 1.0,
            side_bonus: 2.0,
            back_bonus: 4.0,
            high_bonus: 8.0,
            low_bonus: -16.0,
            dark_bonus: -32.0,
        };
        // (attacker's height over the target, position, night, percent)
        for (dz, position, night, want) in [
            (0, Position::Front, false, 101.0),
            (50, Position::Side, false, 102.0),
            (51, Position::Side, false, 110.0),
            (-50, Position::Back, false, 104.0),
            (-51, Position::Back, false, 88.0),
            (0, Position::Front, true, 69.0),
            (51, Position::Back, true, 80.0),
        ] {
            let got = data.condition_bonus(1000 + dz, 1000, position, night);
            assert!(
                (got * 100.0 - want).abs() < 1e-9,
                "{dz} {position:?} night {night}: {got}"
            );
        }
        let pitch_black = HitConditionBonusData {
            dark_bonus: -200.0,
            ..data
        };
        assert_eq!(
            pitch_black.condition_bonus(0, 0, Position::Front, true),
            0.0,
            "never below nothing"
        );
    }
}
