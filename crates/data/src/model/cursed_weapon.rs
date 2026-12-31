#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CursedWeapon {
    pub item_id: i32,
    pub skill_id: i32,
    pub name: String,
    pub disappear_chance: i32,
    /// 100000 = 100%.
    pub drop_rate: i32,
    pub duration: i32,
    pub duration_lost: i32,
    pub stage_kills: i32,
    pub skill_max_level: i32,

    pub is_activated: bool,
    pub is_dropped: bool,
    pub player_id: i32,
    /// The wielder's own reputation and PK kills, restored when the weapon's
    /// life ends.
    pub player_reputation: i32,
    pub player_pk_kills: i32,
    pub nb_kills: i32,
    /// Epoch ms. While `is_dropped`, when the un-grabbed weapon vanishes.
    pub end_time: i64,
    /// 0 unless `is_dropped`. Not persisted.
    pub dropped_item_oid: i32,
}

impl CursedWeapon {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.is_activated || self.is_dropped
    }

    /// The `UserInfo`/`CharInfo` glow byte: 0 on a fresh weapon, with no `1 +`
    /// as the skill level has.
    #[must_use]
    pub fn level(&self) -> i32 {
        if !self.is_activated {
            return 0;
        }
        let stage = self.stage_kills.max(1);
        if self.nb_kills > stage * self.skill_max_level {
            self.skill_max_level
        } else {
            self.nb_kills / stage
        }
    }

    #[must_use]
    pub fn time_left(&self, now_ms: i64) -> i64 {
        (self.end_time - now_ms).max(0)
    }

    pub fn reset(&mut self) {
        self.is_activated = false;
        self.is_dropped = false;
        self.player_id = 0;
        self.nb_kills = 0;
        self.end_time = 0;
        self.dropped_item_oid = 0;
    }
}
