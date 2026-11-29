//! `Player::apply_buff` / `remove_buff` — landing and clearing one buff's stat
//! modifiers, and the recalc each triggers.

use crate::data::GameData;

use super::Player;
use super::components::skills::Buffs;
use super::components::stats::{BaseStats, CombatStats, Speeds, StatModifiers};
use super::inventory::Inventory;
use super::skill::BuffSlot;
use super::skill::active_buff::ActiveBuff;
use super::skill::effects::PumpGate;
use super::stat_finalize::apply_modifier;
use super::stats::Stat;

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
            // A gated pump needs the two-pass fold, and so does anything
            // landing beside one: a delayed gate reads the stats it moves.
            if buffs
                .0
                .iter()
                .chain(std::iter::once(&buff))
                .flat_map(|b| &b.effects)
                .any(|e| e.gate.is_some())
            {
                buffs.0.push(buff);
                self.rebuild_modifiers(data, base, mods, inventory, buffs, speeds, combat);
                return true;
            }
            for effect in &buff.effects {
                apply_modifier(mods, effect);
            }
            buffs.0.push(buff);
            base.refinalize(mods);
            self.recalculate_stats(data, base, mods, inventory, speeds, combat);
            return true;
        }

        // Java `EffectList.addActive` stacking: effects with no abnormal type
        // conflict only with the same skill id; typed effects conflict with any
        // buff of the same abnormal type. Every conflicting entry is visited, in
        // order, and a removal made on the way stays made even when a later one
        // refuses the new buff.
        let mut buff = buff;
        let none_type = buff.abnormal_type.is_empty() || buff.abnormal_type == "NONE";
        let mut i = 0;
        while i < buffs.0.len() {
            let e = &buffs.0[i];
            let conflicts = if none_type {
                e.skill_id == buff.skill_id
            } else {
                e.abnormal_type == buff.abnormal_type
            };
            if !conflicts {
                i += 1;
                continue;
            }
            // "Skills with subordination abnormal stack with each other, unless
            // the caster is the same."
            let sub = &buff.subordination_abnormal_type;
            if sub != "NONE"
                && !sub.is_empty()
                && *sub == e.subordination_abnormal_type
                && (buff.effector == 0 || e.effector == 0 || buff.effector != e.effector)
            {
                i += 1;
                continue;
            }
            if buff.abnormal_level >= e.abnormal_level {
                // A herb, or an irreplaceable buff being overridden by another
                // skill, is hidden rather than removed.
                if (buff.abnormal_instant || e.irreplaceable) && buff.skill_id != e.skill_id {
                    buffs.0[i].in_use = false;
                    i += 1;
                } else {
                    buffs.0.remove(i);
                }
            } else if buff.irreplaceable {
                // The buff being added is the one hidden.
                buff.in_use = false;
                i += 1;
            } else {
                return false;
            }
        }

        // Slot count cap: drop the oldest same-pool buff until this one fits
        // (Java removes the oldest in-use buff of the exceeding category).
        // `EnlargeAbnormalSlot` (Divine Inspiration 1405) raises the *good
        // buff* cap only — Java's `setMaxBuffCount`, which `EffectList` reads
        // for the buff pool and never for dances (G34 S4).
        let bonus_slots = mods.add.get(&Stat::MaxBuffSlots).copied().unwrap_or(0.0) as i32;
        let cap = match buff.slot {
            BuffSlot::Buff => Some(data.combat_caps.max_buff_count + bonus_slots),
            BuffSlot::Dance => Some(data.combat_caps.max_dance_count),
            BuffSlot::Uncapped => None,
        };
        if let Some(cap) = cap.filter(|c| *c > 0) {
            while buffs
                .0
                .iter()
                .filter(|b| b.slot == buff.slot && b.in_use)
                .count() as i32
                >= cap
            {
                let Some(oldest) = buffs.0.iter().position(|b| b.slot == buff.slot && b.in_use)
                else {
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
    ) {
        buffs.0.retain(|b| b.skill_id != skill_id);
        unhide_buffs(buffs);
        self.rebuild_modifiers(data, base, mods, inventory, buffs, speeds, combat);
    }

    /// Take off the single entry at `index` (which must be `skill_id`'s) and
    /// recompute — [`Self::remove_buff`] for a skill held by two casters.
    pub fn remove_buff_entry(
        &self,
        data: &GameData,
        base: &mut BaseStats,
        mods: &mut StatModifiers,
        inventory: &Inventory,
        buffs: &mut Buffs,
        speeds: &mut Speeds,
        combat: &mut CombatStats,
        skill_id: i32,
        index: usize,
    ) {
        if buffs.0.get(index).is_some_and(|b| b.skill_id == skill_id) {
            buffs.0.remove(index);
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
        mods.physical_defence_types = Default::default();
        mods.magical_defence_types = Default::default();
        // `CreatureStat` folds only the buffs that are `isInUse()`.
        let effects = || buffs.0.iter().filter(|b| b.in_use).flat_map(|b| &b.effects);
        for effect in effects().filter(|e| e.gate.is_none_or(|g| !g.is_delayed())) {
            // `AbstractStatEffect.pump` tests its conditions on every pump, a buff's
            // as much as a passive's: a bonus "for heavy armor" is off in robes.
            if (effect.armor_condition != 0
                && !super::equip_conditions::armor_condition_passes(
                    effect.armor_condition,
                    inventory,
                    &data.item_data,
                ))
                || (effect.weapon_condition != 0
                    && !super::equip_conditions::weapon_condition_passes(
                        effect.weapon_condition,
                        inventory,
                        &data.item_data,
                    ))
                || (effect.two_handed
                    && !super::equip_conditions::two_handed_weapon_equipped(
                        inventory,
                        &data.item_data,
                    ))
            {
                continue;
            }
            if !effect
                .gate
                .is_none_or(|g| self.gate_passes(data, base, mods, inventory, g))
            {
                continue;
            }
            match effect.gate {
                // `ArmorBonusPhysicalDefence.pump`: the type's bonus, then the
                // ordinary stat pump. `ArmorBonusMagicalDefence.pump`: the
                // type's bonus, then `mergeAdd(amount × equipped count)` in
                // place of the stat pump.
                Some(PumpGate::ArmorBonus(slot)) => {
                    let types = if slot.is_magical() {
                        &mut mods.magical_defence_types[..]
                    } else {
                        &mut mods.physical_defence_types[..]
                    };
                    types[slot.defence_type()] += effect.amount as i32;
                    if slot.is_magical() {
                        let count = slot.equipped_count(inventory) as f64;
                        apply_modifier(
                            mods,
                            &crate::model::skill::effects::StatModifierEffect {
                                mode: crate::model::stats::StatModifierType::Diff,
                                amount: effect.amount * count,
                                ..*effect
                            },
                        );
                    } else {
                        apply_modifier(mods, effect);
                    }
                }
                _ => apply_modifier(mods, effect),
            }
        }
        base.refinalize(mods);
        // Java's `delayPump` effects run after every other pump, so their
        // tests read the stats the first pass finished.
        let delayed: Vec<_> = effects()
            .filter(|e| {
                e.gate.is_some_and(|g| {
                    g.is_delayed() && self.gate_passes(data, base, mods, inventory, g)
                })
            })
            .copied()
            .collect();
        if !delayed.is_empty() {
            for effect in &delayed {
                apply_modifier(mods, effect);
            }
            base.refinalize(mods);
        }
        self.recalculate_stats(data, base, mods, inventory, speeds, combat);
    }

    /// A `StatAddFor*` effect's own test against the stats folded so far.
    fn gate_passes(
        &self,
        data: &GameData,
        base: &BaseStats,
        mods: &StatModifiers,
        inventory: &Inventory,
        gate: PumpGate,
    ) -> bool {
        match gate {
            PumpGate::Level(level) => self.level == level,
            PumpGate::ArmorBonus(slot) => slot.equipped_count(inventory) > 0,
            // `getAttackElementValue` reads `(int) getValue(*_POWER)` off
            // the stats folded so far; the first strictly greater positive
            // value wins, FIRE when none is positive.
            PumpGate::StrongestAttackAttribute(element) => {
                use crate::model::stats::Element;
                let mut best = (Element::Fire, 0);
                for el in Element::ALL {
                    let v =
                        super::stat_finalize::finalize(mods, el.attribute_stat(false), 0.0) as i32;
                    if v > 0 && v > best.1 {
                        best = (el, v);
                    }
                }
                best.0 == element
            }
            PumpGate::MaxMp(mp) => {
                let t = data
                    .player_templates
                    .get_or_base(self.class_id, self.base_class_id)
                    .cloned()
                    .unwrap_or_default();
                let max_mp = super::max_vitals::calc_max_mp(
                    data,
                    &t,
                    base,
                    self.level,
                    Some(inventory),
                    mods,
                );
                max_mp as i32 >= mp
            }
            PumpGate::StatRange { stat, min, max } => {
                // The base stats are finalized into `BaseStats`; any other
                // stat reads its folded value over a zero base.
                let value = match stat {
                    Stat::StatStr => base.str_,
                    Stat::StatDex => base.dex,
                    Stat::StatCon => base.con,
                    Stat::StatInt => base.int_,
                    Stat::StatWit => base.wit,
                    Stat::StatMen => base.men,
                    _ => super::stat_finalize::finalize(mods, stat, 0.0) as i32,
                };
                (min..=max).contains(&value)
            }
        }
    }
}

/// The unhide pass of `EffectList.updateEffectList`: after a removal or an
/// addition, a hidden buff comes back into use when nothing in-use of its
/// abnormal type is left above it — walking the list in order, an in-use buff
/// cancels the pending unhides of its type, and a hidden one queues itself if
/// it is the first of its type or displaces a pending one of equal or lower
/// abnormal level.
pub(crate) fn unhide_buffs(buffs: &mut Buffs) {
    if buffs.0.iter().all(|b| b.in_use) {
        return;
    }
    let mut pending: Vec<usize> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (i, b) in buffs.0.iter().enumerate() {
        if !b.displayed || b.passive {
            continue;
        }
        if b.in_use {
            pending.retain(|&j| buffs.0[j].abnormal_type != b.abnormal_type);
        } else {
            let before = pending.len();
            pending.retain(|&j| {
                !(buffs.0[j].abnormal_type == b.abnormal_type
                    && buffs.0[j].abnormal_level <= b.abnormal_level)
            });
            let displaced = pending.len() != before;
            if !seen.contains(&b.abnormal_type) || displaced {
                pending.push(i);
            }
        }
        seen.push(b.abnormal_type.clone());
    }
    for i in pending {
        buffs.0[i].in_use = true;
    }
}
