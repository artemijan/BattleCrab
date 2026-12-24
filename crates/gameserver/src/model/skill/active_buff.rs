//! Java `BuffInfo` — one landed buff/debuff on a creature.

use super::BuffSlot;
use super::effects::StatModifierEffect;

/// A landed buff/debuff on a `Player` (Java `BuffInfo`, trimmed to what G6
/// needs: which stats it's modifying and when it wears off — the "when" is
/// tracked by the `Scheduler`, not stored here).
#[derive(Debug, Clone)]
pub struct ActiveBuff {
    pub skill_id: i32,
    pub skill_level: i32,
    pub abnormal_type_client_id: i32,
    /// Java `Skill.getAbnormalType()` ("NONE" when unset) — the stacking key:
    /// effects of the same abnormal type don't stack (`EffectList.addActive`).
    pub abnormal_type: String,
    /// Java `Skill.getAbnormalLevel()` — decides which of two same-type buffs
    /// wins (the higher level overrides; a lower one is refused).
    pub abnormal_level: i32,
    /// Which slot pool this occupies for the count caps (`MaxBuffAmount` /
    /// `MaxDanceAmount`); debuffs/toggles/passives are `Uncapped`.
    pub slot: BuffSlot,
    /// Absolute tick the buff expires at (for `AbnormalStatusUpdate`'s
    /// remaining-time field).
    pub expires_at_tick: u64,
    /// Java `BuffInfo._abnormalTime`, in seconds (0 for a permanent entry):
    /// the duration it landed with, which a debuff refresh resets it to.
    pub abnormal_time: i32,
    /// Java `BuffInfo.isDisplayedForEffected()`:
    /// `!isSelfContinuous() || (effected == effector) || !hasEffects(SELF)`.
    ///
    /// An `A3` skill that also carries `<selfEffects>` hides its row from
    /// anyone who is not the caster — Blinding Blow 321, Vengeance 368, Evade
    /// Shot 369, Critical Blow 409, Aura Flare 1231 and Hurricane Shackle 1996
    /// on this dist. The victim feels the debuff but is never shown an icon
    /// for it. Stamped at creation because the effector is not stored.
    pub displayed: bool,
    /// True for entries that stand in for a passive skill's stat pump (the
    /// grade-penalty skills 6209/6213) rather than a timed buff. They drive
    /// stats through the same modifier maps but are hidden from
    /// `AbnormalStatusUpdate` (Java passive skills never show an abnormal icon)
    /// and never get a `BuffExpire` schedule.
    pub passive: bool,
    /// OR of the [`super::effect_flag`] bits this buff's skill contributes (0 for the
    /// overwhelming majority). Stamped at creation so the creature's live mask
    /// is a fold over its buff list — see [`super::effect_flag`].
    pub effect_flags: u64,
    /// Java `BuffInfo._item` reduced to `isPotion() || isElixir()`: the
    /// over-time heals add the `ADDITIONAL_POTION_*` bonus per tick.
    pub item_potion: bool,
    /// Client ids of the visual effects this buff shows while up. Stamped at
    /// creation and folded over the buff list when a packet needs the creature's
    /// current look — same pattern as `effect_flags`.
    pub abnormal_visuals: Vec<i16>,
    /// Abnormal types this buff *blocks* from landing while it is up
    /// (`BlockAbnormalSlot`). Empty for almost every buff; stamped at creation
    /// and folded on read, the same way `effect_flags` is.
    pub blocked_abnormals: Vec<String>,
    /// Java `BuffInfo.getEffectorObjectId()` — who landed it, 0 when unknown
    /// (a buff restored from the database). The subordination rule of
    /// `EffectList.addActive` compares it.
    pub effector_oid: i32,
    /// Java `BuffInfo.isInUse()`. A buff an herb (`abnormalInstant`) or an
    /// `irreplaceableBuff` overrode stays on the list hidden: its timer runs,
    /// but it adds no stats and shows no icon, and it comes back in use once
    /// nothing in use holds its abnormal type (`updateEffectList`'s unhide).
    pub in_use: bool,
    /// Java `BuffInfo._hideStartMessage`: true for a buff restored at login
    /// (`applyEffects(…, instant = false, abnormalTime)`), whose "S1's effect
    /// can be felt." is held back when it lands and when `setInUse(true)`
    /// brings it back after an herb or an irreplaceable buff hid it.
    pub hide_start_message: bool,
    /// Java `Skill.getSubLevel()` of the skill that landed it — the enchant
    /// route step `AbnormalStatusUpdate` and the target window show.
    pub sub_level: i32,
    /// Java `Skill.isAura()` (`A5`/`A6`/`AU`): its rows read `-1` seconds in
    /// `AbnormalStatusUpdate`, the target window and the Olympiad list.
    pub aura: bool,
    pub effects: Vec<StatModifierEffect>,
}

/// Java `BuffInfo._effector`, kept beside the buff list rather than on
/// [`ActiveBuff`]: skill id → the object id of whoever landed that buff on
/// this creature. Written where the buff lands (`apply_continuous`), read by
/// the on-exit effects that act in the caster's name — `ResurrectionSpecial`
/// proposes the revive as the caster. An entry may outlive its buff; the next
/// cast of the same skill overwrites it.
#[derive(bevy_ecs::component::Component, Debug, Clone, Default)]
pub struct BuffCasters(pub std::collections::HashMap<i32, i32>);

impl ActiveBuff {
    /// Java `Skill.isHealingPotionSkill()`: an `HP_RECOVER` abnormal. Its icon
    /// goes to the short-buff slot (`ShortBuffStatusUpdate`), never to the
    /// buff bars (`AbnormalStatusUpdate`, `PartySpelled`,
    /// `ExOlympiadSpelledInfo`).
    pub fn is_healing_potion(&self) -> bool {
        self.abnormal_type == "HP_RECOVER"
    }

    /// Whether `EffectList.updateEffectIcons` puts this buff on the buff bars:
    /// an active (not passive) buff in use, `isDisplayedForEffected()`, and
    /// not a healing potion.
    pub fn on_buff_bar(&self) -> bool {
        !self.passive && self.in_use && self.displayed && !self.is_healing_potion()
    }

    /// Java `BuffInfo.getTime()`: whole seconds left at `now_tick` (10 ticks a
    /// second); a permanent entry (`u64::MAX` expiry) reads `-1`.
    pub fn remaining_secs(&self, now_tick: u64) -> i32 {
        if self.expires_at_tick == u64::MAX {
            -1
        } else {
            (self.expires_at_tick.saturating_sub(now_tick) / 10) as i32
        }
    }

    /// A synthetic **passive stat pump**: displayed, but with no abnormal state
    /// of its own, `Uncapped`, and never scheduled to expire.
    ///
    /// The shape the grade-penalty, weight-penalty, clan-skill and
    /// passive-skill folds all want — they are stat contributions wearing a
    /// buff's clothes so that `remove_buff` can take them off again, not
    /// abnormals the client should stack or display an icon for.
    ///
    /// Augment options build a *similar* buff by hand in `game_loop::stats::options`
    /// with `expires_at_tick: 0` and an empty abnormal type; that difference is
    /// untested, so it is deliberately not folded in here.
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
