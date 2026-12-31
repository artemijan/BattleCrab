//! `Player::apply_buff` / `remove_buff` — landing and clearing one buff's stat
//! modifiers, and the recalc each triggers.

use crate::GameData;
use commons::number::ToNumber;

use super::Player;
use super::components::skills::Buffs;
use super::components::stats::{BaseStats, CombatStats, Speeds, StatModifiers};
use super::equip_conditions::effect_counts;
use super::inventory::Inventory;
use super::skill::BuffSlot;
use super::skill::active_buff::ActiveBuff;
use super::stat_finalize::apply_modifier;
use super::stats::Stat;

/// `EffectList.isLimitExceeded`'s DEBUFF arm: `_debuffCount.get() > 24`.
const MAX_DEBUFF_COUNT: i32 = 24;

/// What Java `EffectList.addActive`'s stacking makes of a new buff.
pub struct Stacking {
    /// Live buffs it replaces (indices, ascending).
    pub removed: Vec<usize>,
    /// Live buffs it parks hidden (an herb, or one overriding an
    /// irreplaceable buff).
    pub hidden: Vec<usize>,
    /// The new buff itself lands hidden (a lower irreplaceable buff).
    pub lands_hidden: bool,
}

/// Java `EffectList.addActive`'s stacking verdict for a buff of `skill_id`/
/// `skill_level` with the given abnormal type and level, cast by
/// `effector_oid`; `None` when it is refused. Effects with no abnormal type
/// conflict only with the same skill id; typed effects conflict with any buff
/// of the same abnormal type. Every conflicting buff is weighed in turn, as
/// Java walks `_actives`. Asked both before anything only a landed buff may
/// do and by `apply_buff` itself.
#[must_use]
pub fn stacking_verdict(
    data: &GameData,
    buffs: &Buffs,
    skill_id: i32,
    skill_level: i32,
    abnormal_type: &str,
    abnormal_level: i32,
    effector_oid: i32,
) -> Option<Stacking> {
    let incoming = data.skill_data.get(skill_id, skill_level);
    // "Fix for stacking trigger skills": a triggered skill already on at this
    // level or higher is left as it is — not replaced, its timer not reset.
    // Java reads `getBuffInfoBySkillId`: the first entry of the skill.
    if incoming.is_some_and(|s| s.is_triggered_skill)
        && buffs
            .0
            .iter()
            .find(|e| e.skill_id == skill_id)
            .is_some_and(|e| e.skill_level >= skill_level)
    {
        return None;
    }
    let subordination = incoming.map_or("NONE", |s| s.subordination_abnormal_type.as_str());
    let instant = incoming.is_some_and(|s| s.abnormal_instant);
    let irreplaceable = incoming.is_some_and(|s| s.irreplaceable_buff);
    let none_type = abnormal_type.is_empty() || abnormal_type == "NONE";
    let mut verdict = Stacking {
        removed: Vec::new(),
        hidden: Vec::new(),
        lands_hidden: false,
    };
    for (idx, e) in buffs.0.iter().enumerate() {
        let conflicts = !e.passive
            && if none_type {
                e.skill_id == skill_id
            } else {
                e.abnormal_type == abnormal_type
            };
        if !conflicts {
            continue;
        }
        let existing = data.skill_data.get(e.skill_id, e.skill_level);
        // Subordinate abnormals (poisons, bleeds) stack side by side
        // unless the same caster landed both — the very same skill
        // included: two casters' copies of one poison each keep their own
        // `BuffInfo`, timer and ticks.
        if subordination != "NONE"
            && existing.is_some_and(|s| s.subordination_abnormal_type == subordination)
            && (effector_oid == 0 || e.effector_oid == 0 || effector_oid != e.effector_oid)
        {
            continue;
        }
        if abnormal_level >= e.abnormal_level {
            // An herb, or a buff overriding an irreplaceable one, parks
            // the other hidden instead of removing it.
            if (instant || existing.is_some_and(|s| s.irreplaceable_buff)) && e.skill_id != skill_id
            {
                verdict.hidden.push(idx);
            } else {
                verdict.removed.push(idx);
            }
        } else if irreplaceable {
            // The incoming irreplaceable buff lands hidden behind it.
            verdict.lands_hidden = true;
        } else {
            return None;
        }
    }
    Some(verdict)
}

impl Player {
    /// Land a buff, applying Java `EffectList.addActive`'s stacking and the
    /// `MaxBuffAmount`/`MaxDanceAmount` slot caps, then recompute. Returns
    /// whether the buff actually landed (`false` = refused because a same-type
    /// buff of equal/higher level is already active). Java
    /// `BuffInfo.initializeEffects` → `AbstractEffect.pump`.
    pub fn apply_buff(
        &self,
        data: &GameData,
        base: &mut BaseStats,
        mods: &mut StatModifiers,
        inventory: &Inventory,
        buffs: &mut Buffs,
        speeds: &mut Speeds,
        combat: &mut CombatStats,
        buff: ActiveBuff,
    ) -> bool {
        // Passive stat-pump markers aren't real buffs — they never stack-conflict
        // or count against the caps; fold and push as before.
        if buff.passive {
            for effect in &buff.effects {
                apply_modifier(mods, effect);
            }
            buffs.0.push(buff);
            base.refinalize(mods);
            self.recalculate_stats(data, base, mods, inventory, speeds, combat);
            return true;
        }

        let Some(verdict) = stacking_verdict(
            data,
            buffs,
            buff.skill_id,
            buff.skill_level,
            &buff.abnormal_type,
            buff.abnormal_level,
            buff.effector_oid,
        ) else {
            return false;
        };
        let mut buff = buff;
        if verdict.lands_hidden {
            buff.in_use = false;
        }
        let Stacking {
            removed, hidden, ..
        } = verdict;
        for &idx in &hidden {
            buffs.0[idx].in_use = false;
        }
        for &idx in removed.iter().rev() {
            buffs.0.remove(idx);
        }

        // Slot count cap: drop the oldest same-pool buff until this one fits
        // (Java removes the oldest in-use buff of the exceeding category).
        // `EnlargeAbnormalSlot` (Divine Inspiration 1405) raises the *good
        // buff* cap only — Java's `setMaxBuffCount`, which `EffectList` reads
        // for the buff pool and never for dances (G34 S4). A hidden buff does
        // not count against the buff pool (`getBuffCount` subtracts
        // `_hiddenBuffs`), and is never the one dropped. Triggered buffs and
        // debuffs have pools of their own (`isLimitExceeded`'s TRIGGER and
        // DEBUFF arms, the latter a fixed 24).
        let bonus_slots = mods
            .add
            .get(&Stat::MaxBuffSlots)
            .copied()
            .unwrap_or(0.0)
            .to_i32();
        let cap = match buff.slot {
            BuffSlot::Buff => Some(data.combat_caps.max_buff_count + bonus_slots),
            BuffSlot::Dance => Some(data.combat_caps.max_dance_count),
            BuffSlot::Trigger => Some(data.combat_caps.max_triggered_buff_count),
            BuffSlot::Debuff => Some(MAX_DEBUFF_COUNT),
            BuffSlot::Uncapped => None,
        };
        let slot = buff.slot;
        let counted = |b: &ActiveBuff| b.slot == slot && (b.in_use || slot != BuffSlot::Buff);
        // A buff landing hidden does not raise the buff count, so it evicts
        // nothing.
        let cap = cap.filter(|_| counted(&buff));
        if let Some(cap) = cap.filter(|c| *c > 0) {
            while buffs.0.iter().filter(|b| counted(b)).count().to_i32() >= cap {
                let Some(oldest) = buffs.0.iter().position(|b| b.slot == slot && b.in_use) else {
                    break;
                };
                buffs.0.remove(oldest);
            }
        }

        buffs.0.push(buff);
        unhide_buffs(buffs);
        // A removal/override means the maps must be rebuilt from the survivors
        // (can't just fold the new one in) — same as `remove_buff`.
        self.rebuild_modifiers(data, base, mods, inventory, buffs, speeds, combat);
        true
    }

    /// Remove an expired/replaced buff and recompute from scratch (Java just
    /// removes the `BuffInfo` and calls `resetStats()`, which rebuilds the
    /// maps from the remaining active buffs — do the same here rather than
    /// trying to subtract in place, which would drift under rounding).
    ///
    /// `effector` `None` takes off every entry of `skill_id` (the passive
    /// pumps, one per id); `Some(oid)` takes off the one `BuffInfo` that
    /// caster landed, leaving another caster's copy of the same skill.
    pub fn remove_buff(
        &self,
        data: &GameData,
        base: &mut BaseStats,
        mods: &mut StatModifiers,
        inventory: &Inventory,
        buffs: &mut Buffs,
        speeds: &mut Speeds,
        combat: &mut CombatStats,
        skill_id: i32,
        effector: Option<i32>,
    ) {
        match effector {
            None => buffs.0.retain(|b| b.skill_id != skill_id),
            Some(oid) => {
                if let Some(at) = buffs
                    .0
                    .iter()
                    .position(|b| b.skill_id == skill_id && b.effector_oid == oid)
                {
                    buffs.0.remove(at);
                }
            }
        }
        unhide_buffs(buffs);
        self.rebuild_modifiers(data, base, mods, inventory, buffs, speeds, combat);
    }

    /// Java `resetStats()` — refold the modifier maps from whatever buffs are
    /// still up, then recompute. Both buff paths end here, and so does anything
    /// that edits a live buff's effects in place: the maps cannot be patched
    /// piecemeal without drifting under rounding.
    pub fn rebuild_modifiers(
        &self,
        data: &GameData,
        base: &mut BaseStats,
        mods: &mut StatModifiers,
        inventory: &Inventory,
        buffs: &Buffs,
        speeds: &mut Speeds,
        combat: &mut CombatStats,
    ) {
        mods.add.clear();
        mods.mul.clear();
        mods.by_move_type.clear();
        mods.by_position.clear();
        mods.item_elements = crate::model::attributes::ItemElementBase::of(data, inventory);
        // `CreatureStat` folds only the buffs in use: a hidden one adds nothing.
        for buff in buffs.0.iter().filter(|b| b.in_use) {
            for effect in &buff.effects {
                // A passive's effects were tested when it was put on.
                if buff.passive
                    || effect_counts(effect, inventory, &data.item_data, mods.hp_percent)
                {
                    apply_modifier(mods, effect);
                }
            }
        }
        base.refinalize(mods);
        self.recalculate_stats(data, base, mods, inventory, speeds, combat);
    }
}

/// `EffectList.updateEffectList`'s unhide pass: a hidden buff whose abnormal
/// type nothing in use holds any more comes back in use — of several hidden
/// ones of that type, the highest abnormal level, a later one winning a tie
/// (Java replaces a kept candidate of `<=` level).
pub fn unhide_buffs(buffs: &mut Buffs) {
    let mut picks: Vec<usize> = Vec::new();
    for (idx, b) in buffs.0.iter().enumerate() {
        if b.in_use
            || buffs
                .0
                .iter()
                .any(|o| o.in_use && o.abnormal_type == b.abnormal_type)
        {
            continue;
        }
        match picks
            .iter()
            .position(|&p| buffs.0[p].abnormal_type == b.abnormal_type)
        {
            Some(at) if buffs.0[picks[at]].abnormal_level <= b.abnormal_level => picks[at] = idx,
            Some(_) => {}
            None => picks.push(idx),
        }
    }
    for idx in picks {
        buffs.0[idx].in_use = true;
    }
}
