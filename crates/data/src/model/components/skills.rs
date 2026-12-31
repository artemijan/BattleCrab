//! What a creature knows and what is currently on it: the skill book, its
//! enchant/clan/option overlays, hennas, reuses and active buffs.

use crate::model::skill::active_buff::ActiveBuff;
use bevy_ecs::component::Component;
use commons::number::ToNumber;
use rustc_hash::FxHashMap;

/// Known skills (`skill_id` → level), loaded from `character_skills` (or the
/// class's autoGet initial set at creation). Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct SkillBook(pub FxHashMap<i32, i32>);

/// The skills the current transform put into the [`SkillBook`] (Java keeps
/// them apart, in `Player._transformSkills`), each with the level the book
/// held for that id before (`None`: not known). Untransforming puts those
/// levels back, and a save writes them in place of the transform's, so a
/// learned skill that shares an id with a transform skill (Aggression 28 in
/// the knight stances, the cubic summons in the summoner forms) is neither
/// lost nor stored at the form's level. Player-only, absent when untransformed.
#[derive(Component, Debug, Clone, Default)]
pub struct TransformGrantedSkills(pub Vec<(i32, Option<i32>)>);

impl TransformGrantedSkills {
    /// Java `addTransformSkill`: put `id` at `level` into the book, keeping
    /// what the book held before the first grant of that id.
    pub fn grant(&mut self, book: &mut SkillBook, id: i32, level: i32) {
        if !self.0.iter().any(|&(granted, _)| granted == id) {
            self.0.push((id, book.0.get(&id).copied()));
        }
        book.0.insert(id, level);
    }

    /// Java `removeAllTransformSkills`: every granted id back to its level
    /// from before the transform, or out of the book.
    pub fn restore(&self, book: &mut SkillBook) {
        for &(id, previous) in &self.0 {
            match previous {
                Some(level) => {
                    book.0.insert(id, level);
                }
                None => {
                    book.0.remove(&id);
                }
            }
        }
    }

    /// Java `addSkill` while a transform skill shadows `id`: the learned map
    /// takes the new level, the transform's stays on top. Here that is the
    /// saved pre-transform level, which `restore` hands back on untransform.
    /// Returns whether `id` was a granted one (the book itself is left alone).
    pub fn learn_under(&mut self, id: i32, level: i32) -> bool {
        match self.0.iter_mut().find(|(granted, _)| *granted == id) {
            Some((_, previous)) => {
                *previous = Some(level);
                true
            }
            None => false,
        }
    }

    /// The level a save writes for a book entry: the pre-transform level of a
    /// granted id (`None`: no row), else `level` itself.
    #[must_use]
    pub fn stored_level(&self, id: i32, level: i32) -> Option<i32> {
        self.0
            .iter()
            .find(|&&(granted, _)| granted == id)
            .map_or(Some(level), |&(_, previous)| previous)
    }
}

/// `//setskill`'s grants: Java's `Creature.addSkill(skill)` writes no
/// `character_skills` row, so the skill lasts the session only. Per id: the
/// level the GM set and the book's level from before the first grant
/// (`None`: not known). A save writes the earlier level (or no row) while
/// the book still holds the GM's level; anything that changed it since (a
/// real learn) is saved as it stands. Player-only, never persisted.
#[derive(Component, Debug, Clone, Default)]
pub struct AdminSessionSkills(pub FxHashMap<i32, (i32, Option<i32>)>);

impl AdminSessionSkills {
    /// The level a save writes for book entry `id` at `level`.
    #[must_use]
    pub fn saved_level(&self, id: i32, level: i32) -> Option<i32> {
        match self.0.get(&id) {
            Some(&(set, before)) if set == level => before,
            _ => Some(level),
        }
    }
}

/// Java `AbilityLearnRequest`: an ability learn or reset in progress, held
/// until its 300 ms follow-up has gone out.
#[derive(Component, Debug, Clone, Copy)]
pub struct AbilityLearnRequest;

/// The enchant sub-level per skill id (0/absent = unenchanted) — Java keeps
/// this on the `Skill` instance itself (`getSubLevel()`); the port's book is
/// (id → level), so the routes live in a parallel map. Persisted in the same
/// `character_skills` rows (`skill_sub_level`), banked per class index on a
/// subclass switch like the book. `PLAN_G19_SKILL_ENCHANT.md`.
#[derive(Component, Debug, Clone, Default)]
pub struct SkillEnchants(pub FxHashMap<i32, i32>);

/// `AbsorbDamage`'s static holders for this creature: the `DIFF` damage left,
/// and the `PER` cut. Every `AbsorbDamage` buff on the bearer
/// shares them, as in Java.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AbsorbDamagePools {
    pub diff: f64,
    pub per: f64,
}

/// Clan skills currently granted to this member (`skill_id` → level), Java's
/// `Player.addSkill(clanSkill, false)` set. **Transient** — re-derived from the
/// clan on every login (see `game_loop::clans::apply_clan_skills`) and never
/// written to `character_skills` (Java passes `store=false`). Kept separate from
/// [`SkillBook`] both to preserve that no-persist contract and so leaving/
/// dispersing the clan strips exactly these. Folded into the `SkillList` packet
/// alongside the skill book. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct ClanSkills(pub FxHashMap<i32, i32>);

/// Java `Player._replacedSkills`: the `ReplaceSkillBySkill` swaps in force,
/// kept as original → replacement and back. While one is on, the replacement
/// sits in the [`SkillBook`] instead of the original and the save writes the
/// original back. Session-only. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct ReplacedSkills {
    pub replaced: FxHashMap<i32, i32>,
    pub original: FxHashMap<i32, i32>,
}

impl ReplacedSkills {
    /// The skill `skill_id` stands in for, or itself.
    #[must_use]
    pub fn original_of(&self, skill_id: i32) -> i32 {
        self.original.get(&skill_id).copied().unwrap_or(skill_id)
    }
}

/// `GiveItemByExp.PLAYER_VALUES`: exp gained toward the next hourglass item.
/// Java keys it by player in one map every carrier shares; `onExit` drops it.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct GiveItemByExpProgress(pub i64);

/// The book raises `AddSkillBySkill` made, one per (carrier skill, added
/// skill): the level the added skill had before (`None` when it was not
/// known), what the save writes and what the carrier's exit restores.
/// Session-only. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct SkillsAddedBySkill(pub Vec<AddedSkill>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddedSkill {
    pub carrier: i32,
    pub skill_id: i32,
    pub level: i32,
    pub previous: Option<i32>,
}

/// Skills granted by currently-equipped items with `addSkill(skill, false)`
/// (`skill_id` → level): the active skills of their **augment options**
/// (`Options.apply`) and the passives of their **soul crystal options**
/// (`Item.applySpecialAbilities`, `game_loop::items::ensoul`).
///
/// **Transient**, for the same reason [`ClanSkills`] is: Java's `store = false`
/// never reaches `character_skills`, and this port persists the whole
/// [`SkillBook`] — so an option skill kept there would survive the item being
/// unequipped and re-arm on every login with nothing equipped to explain it.
/// Re-derived from the equipped items on each equip/unequip. Folded into the
/// `SkillList` packet, into the cast path's known-skill lookup, which is what
/// makes an augment active actually castable, and into the conditioned passive
/// pump, which is where an ensoul passive's stats come from. Player-only.
///
/// The second map is the sub-level of a grant that has one (`skill_id` →
/// subLevel; absent = 0): Java's `addSkill` stores the `Skill` instance,
/// `SkillData.getSkill(id, level, subLevel)`, so a talisman's variant
/// (skill 21364 at 2001–9004) is what pumps. Only the item listener grants
/// one; [`Self::grant`] keeps the two maps in step and [`Self::sub_level`]
/// ignores an entry whose id has left the first map.
#[derive(Component, Debug, Clone, Default)]
pub struct OptionSkills(pub FxHashMap<i32, i32>, pub FxHashMap<i32, i32>);

impl OptionSkills {
    /// Grant `skill_id` at `(level, sub_level)`, replacing any earlier grant.
    pub fn grant(&mut self, skill_id: i32, level: i32, sub_level: i32) {
        self.0.insert(skill_id, level);
        if sub_level > 0 {
            self.1.insert(skill_id, sub_level);
        } else {
            self.1.remove(&skill_id);
        }
    }

    /// The sub-level `skill_id` is held at, 0 when it has none or is not held.
    #[must_use]
    pub fn sub_level(&self, skill_id: i32) -> i32 {
        if self.0.contains_key(&skill_id) {
            self.1.get(&skill_id).copied().unwrap_or(0)
        } else {
            0
        }
    }
}

/// The current tick chain of each buff on this creature, by (skill id,
/// effector) — the key a `BuffInfo` has: every landing takes a fresh value,
/// and a `DamOverTimeTick` or `GetMomentumTick` armed under an older value
/// ends itself. Java's `BuffInfo` owns its tasks and a replaced or removed
/// info cancels them; without this a buff re-landed (or a toggle switched
/// off and on) within one period ran two chains. Values come from one
/// counter per creature, so no two chains ever share one.
#[derive(Component, Debug, Clone, Default)]
pub struct TickChains {
    pub next: u64,
    pub live: FxHashMap<(i32, i32), u64>,
}

/// The passives the runes in the bag hold in [`OptionSkills`] (Java
/// `Item.giveSkillsToOwner` on an `ENCHT_ATTR_RUNE` in the inventory), so
/// the sweep can take back the ones whose rune has left.
#[derive(Component, Debug, Clone, Default)]
pub struct RuneSkills(pub FxHashMap<i32, i32>);

/// Augment **activation** skills — Java `Creature._triggerSkills`, a map keyed
/// by the triggered skill's id (so re-adding the same skill replaces rather
/// than stacks, and one option's removal takes exactly one entry).
///
/// Populated by `Options.apply`/`remove` from `<attack_skill>`,
/// `<magic_skill>` and `<critical_skill>`; read on every landed auto-attack and
/// every finished cast. Transient like [`OptionSkills`]. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct OptionTriggers(pub FxHashMap<i32, crate::option_data::OptionTrigger>);

/// The player's worn henna dyes (Java `Player._henna[4]`), by slot → dye id:
/// three regular slots and the premium fourth. Loaded from `character_hennas`,
/// persisted in the store transaction. The dyes' base-stat bonuses are folded
/// into [`super::stats::BaseStats`] (recomputed on add/remove); this component
/// holds only the slot assignments. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct HennaSlots(pub [Option<i32>; 4]);

impl HennaSlots {
    /// Filled **regular** slots — what `getHennaEmptySlots` subtracts; the
    /// premium slot is not counted.
    #[must_use]
    pub fn worn(&self) -> usize {
        self.0[..3].iter().filter(|s| s.is_some()).count()
    }

    /// The regular slots' dye ids in slot order — what `HennaInfo` lists
    /// (`getHenna(1..3)`).
    pub fn dye_ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.0[..3].iter().filter_map(|s| *s)
    }

    /// `getHenna(4)` — the premium slot.
    #[must_use]
    pub fn premium(&self) -> Option<i32> {
        self.0[3]
    }

    /// `HennaDuration<slot>` — the character variable holding a timed dye's
    /// expiry, in epoch ms. Keyed by slot alone, not by class index, as in Java.
    #[must_use]
    pub fn duration_var(slot: usize) -> String {
        format!("HennaDuration{slot}")
    }

    /// Java `restoreHenna`'s slot filing, from `character_hennas` rows
    /// `(slot 1-4, dye id)`:
    /// - a slot outside 1-4 or a dye id 0 is skipped;
    /// - a timed dye whose `HennaDuration<slot>` lies in the past is not filed.
    ///   Java calls `removeHenna(slot)` there, but the slot is still empty at that
    ///   point, so it returns at once: the row and the variable stay, and the dye
    ///   is simply not worn. (This port's store rewrites the rows from the slots,
    ///   so the row goes at the next save.)
    /// - a dye id `HennaData` does not know is skipped. Java dereferences it and
    ///   the exception ends the restore, losing the rows after it.
    #[must_use]
    pub fn restore_slots(
        hennas: &crate::henna_data::HennaData,
        rows: &[(i32, i32)],
        variables: &crate::model::components::player::PlayerVariables,
        now_ms: i64,
    ) -> [Option<i32>; 4] {
        let mut slots = [None; 4];
        for &(slot, dye_id) in rows {
            if !(1..=4).contains(&slot) || dye_id == 0 {
                continue;
            }
            let Some(henna) = hennas.get(dye_id) else {
                continue;
            };
            if henna.duration > 0 {
                let expiry = variables.get_long(&Self::duration_var(slot.to_usize()), now_ms);
                if expiry - now_ms < 0 {
                    continue;
                }
            }
            slots[(slot - 1).to_usize()] = Some(dye_id);
        }
        slots
    }
}

/// Live cooldowns (Java `_reuseTimeStampsSkills` + `_disabledSkills`,
/// unified), keyed by `Skill::reuse_key()`. Checked lazily — no expiry tasks.
/// Persisted across relog via `character_skills_save` (Java `storeEffect`/
/// `restoreEffects`, reuse half; gated by `StoreSkillCooltime`) — see
/// `crate::model::rows::SkillReuseRow` + `PlayerData::restore_reuses`. Buff restore (the
/// `restore_type = 0` half) is still deferred.
#[derive(Component, Debug, Clone, Default)]
pub struct Reuses(pub FxHashMap<i32, crate::model::SkillReuse>);

/// What the character's **other** class indexes left in the database, kept in
/// memory so a class switch can read it without a query: Java's
/// `setActiveClass` runs `restoreEffects()` and `restoreRecipeBook(false)`
/// against `character_skills_save` and `character_recipebook`, both keyed by
/// class index. Loaded at login for every index but the active one; the switch
/// banks the outgoing index (which it also flushes) and takes the incoming
/// one. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct ClassBank {
    /// `character_skills_save` per class index: `(buff rows, reuse rows)`.
    pub effects: FxHashMap<
        i32,
        (
            Vec<crate::model::rows::SkillBuffRow>,
            Vec<crate::model::rows::SkillReuseRow>,
        ),
    >,
    /// The dwarven recipe book per class index (`type = 1` rows).
    pub dwarven_recipes: FxHashMap<i32, Vec<i32>>,
}

/// Java `Creature._reuseTimeStampsItems`: an item's own reuse, keyed by the
/// item's object id. Stamped by `UseItem` (and a pet's use) after a
/// successful handler; `getReuseDelayOnGroup` scans it for a shared group.
/// Persisted through `character_item_reuse_save` for players.
#[derive(Component, Debug, Clone, Default)]
pub struct ItemReuses(pub FxHashMap<i32, ItemReuse>);

/// One item stamp (Java `TimeStamp(Item, …)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemReuse {
    pub item_id: i32,
    /// Absolute tick the reuse ends at.
    pub until_tick: u64,
    /// Full reuse in ms (`TimeStamp.getReuse()`).
    pub total_ms: i32,
    /// The template's `shared_reuse_group`.
    pub group: i32,
}

/// Java `Creature._disabledSkills` on its own — what `disableSkill` writes
/// when nothing else does: a trigger cast's `reuseDelay`
/// (`SkillCaster.triggerCast`). Keyed by `Skill::reuse_key()`, value the tick
/// the lock lifts. Unlike [`Reuses`] it is never persisted and never shown in
/// `SkillCoolTime`, which is the whole difference from a timestamp.
#[derive(Component, Debug, Clone, Default)]
pub struct DisabledSkills(pub FxHashMap<i32, u64>);

/// Active buffs/debuffs (Java `EffectList`). Expiry is driven by the
/// `Scheduler` (`ScheduledTask::BuffExpire`), not by anything here.
#[derive(Component, Debug, Clone, Default)]
pub struct Buffs(pub Vec<ActiveBuff>);

/// A buff a cancel switched off for a while: the `BuffInfo` as it was, and the
/// tick it may come back. Its own `expires_at_tick` keeps counting meanwhile.
#[derive(Debug, Clone)]
pub struct SuppressedBuff {
    pub buff: ActiveBuff,
    pub until_tick: u64,
}

impl SuppressedBuff {
    /// Seconds until it works again, rounded up.
    #[must_use]
    pub fn secs_left(&self, now_tick: u64) -> i32 {
        self.until_tick
            .saturating_sub(now_tick)
            .div_ceil(10)
            .to_i32()
    }
}

/// The buffs a creature has but may not use yet — not in Java: on this server
/// a cancel suppresses instead of removing (`skills::effects::suppress`).
#[derive(Component, Debug, Clone, Default)]
pub struct SuppressedBuffs(pub Vec<SuppressedBuff>);

impl SuppressedBuffs {
    /// Whether a cancel keeps this skill's buff off.
    #[must_use]
    pub fn holds(&self, skill_id: i32) -> bool {
        self.0.iter().any(|s| s.buff.skill_id == skill_id)
    }
}
