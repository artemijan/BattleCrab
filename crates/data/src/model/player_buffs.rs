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

const MAX_DEBUFF_COUNT: i32 = 24;

pub struct Stacking {
    pub removed: Vec<usize>,
    pub hidden: Vec<usize>,
    pub lands_hidden: bool,
}

/// `None` when refused. A buff with no abnormal type conflicts only with its
/// own skill id, a typed one with any buff of that type. Ask this before doing
/// anything that only a landed buff may do.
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
    // A triggered skill already on at this level or higher is left as it is:
    // not replaced, its timer not reset.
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
        // Subordinate abnormals (poisons, bleeds) stack side by side unless one
        // caster landed both, even for the same skill.
        if subordination != "NONE"
            && existing.is_some_and(|s| s.subordination_abnormal_type == subordination)
            && (effector_oid == 0 || e.effector_oid == 0 || effector_oid != e.effector_oid)
        {
            continue;
        }
        if abnormal_level >= e.abnormal_level {
            if (instant || existing.is_some_and(|s| s.irreplaceable_buff)) && e.skill_id != skill_id
            {
                verdict.hidden.push(idx);
            } else {
                verdict.removed.push(idx);
            }
        } else if irreplaceable {
            verdict.lands_hidden = true;
        } else {
            return None;
        }
    }
    Some(verdict)
}

impl Player {
    /// Returns `false` when the buff is refused.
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

        // `EnlargeAbnormalSlot` raises the good-buff cap only, never dances. A
        // hidden buff neither counts nor gets dropped; triggered buffs and
        // debuffs have caps of their own.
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
        self.rebuild_modifiers(data, base, mods, inventory, buffs, speeds, combat);
        true
    }

    /// `effector` `None` removes every entry of `skill_id` (passives);
    /// `Some(oid)` only the one that caster landed.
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

    /// Anything that edits a live buff's effects in place must call this:
    /// patching the maps piecemeal drifts under rounding.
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
        for buff in buffs.0.iter().filter(|b| b.in_use) {
            for effect in &buff.effects {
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

/// A hidden buff returns once nothing in use holds its abnormal type; of
/// several, the highest abnormal level wins, the later one on a tie.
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
