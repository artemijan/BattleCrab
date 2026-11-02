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
/// (`Item.applySpecialAbilities`, [`crate::game_loop::items::ensoul`]).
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
/// `HennaPoten` (E9) is not ported.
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

/// Live cooldowns (Java `_reuseTimeStampsSkills` + `_disabledSkills`,
/// unified), keyed by `Skill::reuse_key()`. Checked lazily — no expiry tasks.
/// Persisted across relog via `character_skills_save` (Java `storeEffect`/
/// `restoreEffects`, reuse half; gated by `StoreSkillCooltime`) — see
/// `db::SkillReuseRow` + `PlayerData::restore_reuses`. Buff restore (the
/// `restore_type = 0` half) is still deferred.
#[derive(Component, Debug, Clone, Default)]
pub struct Reuses(pub HashMap<i32, crate::model::SkillReuse>);

/// Java `Creature._disabledSkills` on its own — what `disableSkill` writes
/// when nothing else does: a trigger cast's `reuseDelay`
/// (`SkillCaster.triggerCast`). Keyed by `Skill::reuse_key()`, value the tick
/// the lock lifts. Unlike [`Reuses`] it is never persisted and never shown in
/// `SkillCoolTime`, which is the whole difference from a timestamp.
#[derive(Component, Debug, Clone, Default)]
pub struct DisabledSkills(pub HashMap<i32, u64>);

/// Active buffs/debuffs (Java `EffectList`). Expiry is driven by the
/// `Scheduler` (`ScheduledTask::BuffExpire`), not by anything here.
#[derive(Component, Debug, Clone, Default)]
pub struct Buffs(pub Vec<crate::model::skill::active_buff::ActiveBuff>);
