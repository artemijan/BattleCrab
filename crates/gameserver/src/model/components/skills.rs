//! What a creature knows and what is currently on it: the skill book, its
//! enchant/clan/option overlays, hennas, reuses and active buffs.

use bevy_ecs::component::Component;
use std::collections::HashMap;

/// Known skills (skill_id → level), loaded from `character_skills` (or the
/// class's autoGet initial set at creation). Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct SkillBook(pub HashMap<i32, i32>);

/// The enchant sub-level per skill id (0/absent = unenchanted) — Java keeps
/// this on the `Skill` instance itself (`getSubLevel()`); the port's book is
/// (id → level), so the routes live in a parallel map. Persisted in the same
/// `character_skills` rows (`skill_sub_level`), banked per class index on a
/// subclass switch like the book. PLAN_G19_SKILL_ENCHANT.md.
#[derive(Component, Debug, Clone, Default)]
pub struct SkillEnchants(pub HashMap<i32, i32>);

/// `AbsorbDamage`'s static holders for this creature: the `DIFF` damage left,
/// the `PER` cut and the hits taken. Every `AbsorbDamage` buff on the bearer
/// shares them, as in Java.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AbsorbDamagePools {
    pub diff: f64,
    pub per: f64,
    pub hits: i32,
}

/// Clan skills currently granted to this member (skill_id → level), Java's
/// `Player.addSkill(clanSkill, false)` set. **Transient** — re-derived from the
/// clan on every login (see `game_loop::clans::apply_clan_skills`) and never
/// written to `character_skills` (Java passes `store=false`). Kept separate from
/// [`SkillBook`] both to preserve that no-persist contract and so leaving/
/// dispersing the clan strips exactly these. Folded into the `SkillList` packet
/// alongside the skill book. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct ClanSkills(pub HashMap<i32, i32>);

/// Skills granted by currently-equipped items with `addSkill(skill, false)`
/// (skill_id → level): the active skills of their **augment options**
/// (`Options.apply`) and the passives of their **soul crystal options**
/// (`Item.applySpecialAbilities`, [`crate::game_loop::items::ensoul`]), and
/// the relic family skills (`Player.giveRelicSkill`,
/// [`crate::game_loop::character::relics`]).
///
/// **Transient**, for the same reason [`ClanSkills`] is: Java's `store = false`
/// never reaches `character_skills`, and this port persists the whole
/// [`SkillBook`] — so an option skill kept there would survive the item being
/// unequipped and re-arm on every login with nothing equipped to explain it.
/// Re-derived from the equipped items on each equip/unequip. Folded into the
/// `SkillList` packet, into the cast path's known-skill lookup, which is what
/// makes an augment active actually castable, and into the conditioned passive
/// pump, which is where an ensoul passive's stats come from. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct OptionSkills(pub HashMap<i32, i32>);

/// Java `Playable._replacedSkills` / `_originalSkills`: the
/// `ReplaceSkillBySkill` swaps in force, original → replacement and back.
/// While one is on, the replacement sits in the [`SkillBook`] instead of the
/// original; the save writes the original back and `SkillList` shows the
/// original's id. Session-only. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct ReplacedSkills {
    pub replaced: HashMap<i32, i32>,
    pub original: HashMap<i32, i32>,
}

impl ReplacedSkills {
    /// Java `Playable.getReplacementSkill`: follow the original →
    /// replacement chain to its end, or the id itself.
    pub fn replacement_of(&self, skill_id: i32) -> i32 {
        Self::follow(&self.replaced, skill_id)
    }

    /// Java `Playable.getOriginalSkill`: follow the replacement → original
    /// chain back to its start, or the id itself.
    pub fn original_of(&self, skill_id: i32) -> i32 {
        Self::follow(&self.original, skill_id)
    }

    fn follow(map: &HashMap<i32, i32>, skill_id: i32) -> i32 {
        let mut id = skill_id;
        // The chain is short; the bound only guards a data cycle Java would
        // spin on.
        for _ in 0..map.len() {
            match map.get(&id) {
                Some(&next) if next != id => id = next,
                _ => break,
            }
        }
        id
    }
}

/// Augment **activation** skills — Java `Creature._triggerSkills`, a map keyed
/// by the triggered skill's id (so re-adding the same skill replaces rather
/// than stacks, and one option's removal takes exactly one entry).
///
/// Populated by `Options.apply`/`remove` from `<attack_skill>`,
/// `<magic_skill>` and `<critical_skill>`; read on every landed auto-attack and
/// every finished cast. Transient like [`OptionSkills`]. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct OptionTriggers(pub HashMap<i32, crate::data::option_data::OptionTrigger>);

/// Essence's henna slot count (Java `Player._hennaPoten = new HennaPoten[4]`,
/// and `getAvailableHennaSlots`' default of 4).
pub const HENNA_SLOT_COUNT: usize = 4;

/// The player's worn henna dyes (Java `Player._hennaPoten[4]`), slot 1 at
/// index 0 → dye id. Loaded from `character_hennas`, persisted in the store
/// transaction. The dyes' base-stat bonuses are folded into
/// [`super::stats::BaseStats`] (recomputed on add/remove); this component
/// holds only the slot assignments. Player-only. The potential half of a
/// `HennaPoten` is [`HennaPotentials`].
#[derive(Component, Debug, Clone, Default)]
pub struct HennaSlots(pub [Option<i32>; HENNA_SLOT_COUNT]);

impl HennaSlots {
    /// Number of filled slots (Java `3 - getHennaEmptySlots()` counts these).
    pub fn worn(&self) -> usize {
        self.0.iter().filter(|s| s.is_some()).count()
    }

    /// The worn dye ids in slot order.
    pub fn dye_ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.0.iter().filter_map(|s| *s)
    }
}

/// The potential half of Java's `HennaPoten`: one per slot, per character
/// (not per class), stored in `character_potens`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HennaPoten {
    /// 0 for a slot Java never numbered (see [`HennaPotentials::from_rows`]).
    pub slot_position: i32,
    pub poten_id: i32,
    pub enchant_level: i32,
    /// Capped at the table's top exp when written (Java caps it in the
    /// getter, which every reader calls first).
    pub enchant_exp: i32,
    pub unlock_slot: i32,
}

impl Default for HennaPoten {
    fn default() -> Self {
        Self {
            slot_position: 0,
            poten_id: 0,
            enchant_level: 1,
            enchant_exp: 0,
            unlock_slot: 1,
        }
    }
}

impl HennaPoten {
    /// `getActiveStep`: the level whose skill applies — the current one once
    /// the exp is full, the one below it until then, never past the unlocked
    /// step.
    pub fn active_step(&self, max_exp: i32) -> i32 {
        if self.enchant_exp == max_exp {
            self.enchant_level.min(self.unlock_slot)
        } else {
            (self.enchant_level - 1).min(self.unlock_slot)
        }
    }
}

/// Java `Player._hennaPoten`'s potentials.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HennaPotentials(pub [HennaPoten; HENNA_SLOT_COUNT]);

impl Default for HennaPotentials {
    fn default() -> Self {
        Self::from_rows(&[])
    }
}

impl HennaPotentials {
    /// `restoreDyePoten`: the rows, in slot order, fill the array from the
    /// front whatever their `slot_position` (one stored row for slot 3 lands
    /// in slot 1); the rest are fresh, numbered by their index.
    pub fn from_rows(rows: &[(i32, i32, i32, i32, i32)]) -> Self {
        let mut rows = rows.to_vec();
        rows.sort_unstable_by_key(|r| r.0);
        let mut out = [HennaPoten::default(); HENNA_SLOT_COUNT];
        for (i, p) in out.iter_mut().enumerate() {
            *p = match rows.get(i) {
                Some(&(slot_position, poten_id, enchant_level, enchant_exp, unlock_slot)) => {
                    HennaPoten {
                        slot_position,
                        poten_id,
                        enchant_level,
                        enchant_exp,
                        unlock_slot,
                    }
                }
                None => HennaPoten {
                    slot_position: i as i32 + 1,
                    ..Default::default()
                },
            };
        }
        Self(out)
    }

    /// `storeDyePoten`: a row per numbered slot. Two slots sharing a
    /// number (the gap case of [`Self::from_rows`]) keep the later one, as
    /// Java's successive `REPLACE`s do.
    pub fn rows(&self) -> Vec<(i32, i32, i32, i32, i32)> {
        let mut by_slot = std::collections::BTreeMap::new();
        for p in self.0.iter().filter(|p| p.slot_position > 0) {
            by_slot.insert(
                p.slot_position,
                (
                    p.slot_position,
                    p.poten_id,
                    p.enchant_level,
                    p.enchant_exp,
                    p.unlock_slot,
                ),
            );
        }
        by_slot.into_values().collect()
    }
}

/// Live cooldowns (Java `_reuseTimeStampsSkills` + `_disabledSkills`,
/// unified), keyed by `Skill::reuse_key()`. Checked lazily — no expiry tasks.
/// Persisted across relog via `character_skills_save` (Java `storeEffect`/
/// `restoreEffects`, reuse half; gated by `StoreSkillCooltime`) — see
/// `db::SkillReuseRow` + `PlayerData::restore_reuses`. Buff restore (the
/// `restore_type = 0` half) is still deferred.
#[derive(Component, Debug, Clone, Default)]
pub struct Reuses(pub HashMap<i32, crate::model::SkillReuse>);

/// Java `Creature._reuseTimeStampsItems`: item reuse stamps keyed by the
/// item's object id. Persisted through `character_item_reuse_save`
/// (`storeItemReuseDelay` / `restoreItemReuse`).
#[derive(Component, Debug, Clone, Default)]
pub struct ItemReuses(pub HashMap<i32, crate::model::ItemReuse>);

/// Java `Player._lastSkillUsed`, by id — the one thing its only reader
/// (`CallSkillOnEnemyDeath`) asks of it. Written by `Skill.activateSkill` for
/// a player's non-continuous, non-debuff, non-passive skills.
#[derive(Component, Debug, Clone, Copy)]
pub struct LastSkillUsed(pub i32);

/// Java `Creature._disabledSkills` on its own — what `disableSkill` writes
/// when nothing else does: a trigger cast's `reuseDelay`
/// (`SkillCaster.triggerCast`). Keyed by `Skill::reuse_key()`, value the tick
/// the lock lifts. Unlike [`Reuses`] it is never persisted and never shown in
/// `SkillCoolTime`, which is the whole difference from a timestamp.
#[derive(Component, Debug, Clone, Default)]
pub struct DisabledSkills(pub HashMap<i32, u64>);

/// Java `EffectList._shortBuff`: the healing-potion buff the
/// `ShortBuffStatusUpdate` slot last showed, by skill id. Present only while
/// that slot is filled; its removal sends `RESET_SHORT_BUFF`.
#[derive(Component, Debug, Clone, Copy)]
pub struct ShortBuff(pub i32);

/// Active buffs/debuffs (Java `EffectList`). Expiry is driven by the
/// `Scheduler` (`ScheduledTask::BuffExpire`), not by anything here.
#[derive(Component, Debug, Clone, Default)]
pub struct Buffs(pub Vec<crate::model::skill::active_buff::ActiveBuff>);
