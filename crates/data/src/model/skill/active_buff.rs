use super::BuffSlot;
use super::effects::StatModifierEffect;
use commons::number::ToNumber;

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the independent boolean fields of Java's `BuffInfo`"
)]
pub struct ActiveBuff {
    pub skill_id: i32,
    pub skill_level: i32,
    pub abnormal_type_client_id: i32,
    pub abnormal_type: String,
    pub abnormal_level: i32,
    pub slot: BuffSlot,
    pub expires_at_tick: u64,
    /// Seconds it landed with, 0 = permanent; a debuff refresh resets to this.
    pub abnormal_time: i32,
    /// False for an `A3` skill with self effects when the holder is not the
    /// caster: the victim gets no icon.
    pub displayed: bool,
    /// A passive skill's stat pump: no icon, never scheduled to expire.
    pub passive: bool,
    pub effect_flags: u64,
    pub item_potion: bool,
    pub abnormal_visuals: Vec<i16>,
    pub blocked_abnormals: Vec<String>,
    /// Who landed it, 0 for none. With the skill id it keys the entry: two
    /// casters' copies of a subordinate abnormal are two entries.
    pub effector_oid: i32,
    /// False while an herb or an irreplaceable buff overrides it: the timer
    /// runs, but no stats and no icon until nothing in use holds its abnormal
    /// type.
    pub in_use: bool,
    /// Set for a buff restored at login: its "effect can be felt" message is
    /// held back, also when it returns from hidden.
    pub hide_start_message: bool,
    pub sub_level: i32,
    /// Auras are sent with -1 seconds left.
    pub aura: bool,
    pub effects: Vec<StatModifierEffect>,
}

impl ActiveBuff {
    /// Its icon goes to the short-buff slot, never to the buff bars.
    #[must_use]
    pub fn is_healing_potion(&self) -> bool {
        self.abnormal_type == "HP_RECOVER"
    }

    #[must_use]
    pub fn on_buff_bar(&self) -> bool {
        !self.passive && self.in_use && self.displayed && !self.is_healing_potion()
    }

    /// Whole seconds left at 10 ticks a second; a permanent entry (`u64::MAX`)
    /// reads -1.
    #[must_use]
    pub fn remaining_secs(&self, now_tick: u64) -> i32 {
        if self.expires_at_tick == u64::MAX {
            -1
        } else {
            (self.expires_at_tick.saturating_sub(now_tick) / 10).to_i32()
        }
    }

    #[must_use]
    pub fn passive_pump(skill_id: i32, skill_level: i32, effects: Vec<StatModifierEffect>) -> Self {
        Self {
            displayed: true,
            skill_id,
            skill_level,
            abnormal_type_client_id: -1,
            abnormal_type: "NONE".to_string(),
            abnormal_level: 0,
            slot: BuffSlot::Uncapped,
            expires_at_tick: u64::MAX,
            abnormal_time: 0,
            passive: true,
            effect_flags: 0,
            item_potion: false,
            blocked_abnormals: Vec::new(),
            abnormal_visuals: Vec::new(),
            effector_oid: 0,
            in_use: true,
            hide_start_message: false,
            sub_level: 0,
            aura: false,
            effects,
        }
    }
}
