use crate::model::skill::active_buff::ActiveBuff;
use bevy_ecs::component::Component;
use commons::number::ToNumber;
use rustc_hash::FxHashMap;

#[derive(Component, Debug, Clone, Default)]
pub struct SkillBook(pub FxHashMap<i32, i32>);

/// Skills the current transform put into the [`SkillBook`], with the level held
/// before (`None`: not known). Untransforming restores it, and a save writes it
/// instead of the transform's.
#[derive(Component, Debug, Clone, Default)]
pub struct TransformGrantedSkills(pub Vec<(i32, Option<i32>)>);

impl TransformGrantedSkills {
    pub fn grant(&mut self, book: &mut SkillBook, id: i32, level: i32) {
        if !self.0.iter().any(|&(granted, _)| granted == id) {
            self.0.push((id, book.0.get(&id).copied()));
        }
        book.0.insert(id, level);
    }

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

    /// Learning a skill a transform shadows changes only the level `restore`
    /// hands back. Returns whether `id` was a transform grant; the book is left
    /// alone.
    pub fn learn_under(&mut self, id: i32, level: i32) -> bool {
        match self.0.iter_mut().find(|(granted, _)| *granted == id) {
            Some((_, previous)) => {
                *previous = Some(level);
                true
            }
            None => false,
        }
    }

    /// `None`: write no row.
    #[must_use]
    pub fn stored_level(&self, id: i32, level: i32) -> Option<i32> {
        self.0
            .iter()
            .find(|&&(granted, _)| granted == id)
            .map_or(Some(level), |&(_, previous)| previous)
    }
}

/// `//setskill` grants last the session only: id → (the GM's level, the level
/// before). A save writes the earlier one while the book still holds the GM's
/// level.
#[derive(Component, Debug, Clone, Default)]
pub struct AdminSessionSkills(pub FxHashMap<i32, (i32, Option<i32>)>);

impl AdminSessionSkills {
    #[must_use]
    pub fn saved_level(&self, id: i32, level: i32) -> Option<i32> {
        match self.0.get(&id) {
            Some(&(set, before)) if set == level => before,
            _ => Some(level),
        }
    }
}

#[derive(Component, Debug, Clone, Copy)]
pub struct AbilityLearnRequest;

/// 0 or absent = unenchanted.
#[derive(Component, Debug, Clone, Default)]
pub struct SkillEnchants(pub FxHashMap<i32, i32>);

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AbsorbDamagePools {
    pub diff: f64,
    pub per: f64,
}

/// Never written to `character_skills`; kept apart from [`SkillBook`] so that
/// leaving the clan strips exactly these.
#[derive(Component, Debug, Clone, Default)]
pub struct ClanSkills(pub FxHashMap<i32, i32>);

/// While a swap is on, the replacement sits in the [`SkillBook`] instead of the
/// original, and the save writes the original back.
#[derive(Component, Debug, Clone, Default)]
pub struct ReplacedSkills {
    pub replaced: FxHashMap<i32, i32>,
    pub original: FxHashMap<i32, i32>,
}

impl ReplacedSkills {
    #[must_use]
    pub fn original_of(&self, skill_id: i32) -> i32 {
        self.original.get(&skill_id).copied().unwrap_or(skill_id)
    }
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct GiveItemByExpProgress(pub i64);

/// Each keeps the level held before (`None`: not known), which the save writes
/// and the carrier's exit restores.
#[derive(Component, Debug, Clone, Default)]
pub struct SkillsAddedBySkill(pub Vec<AddedSkill>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddedSkill {
    pub carrier: i32,
    pub skill_id: i32,
    pub level: i32,
    pub previous: Option<i32>,
}

/// Granted by equipped items' augment and soul crystal options. Keep them out
/// of [`SkillBook`]: it is saved, so they would outlive the item. The second
/// map is the sub-level, absent = 0.
#[derive(Component, Debug, Clone, Default)]
pub struct OptionSkills(pub FxHashMap<i32, i32>, pub FxHashMap<i32, i32>);

impl OptionSkills {
    pub fn grant(&mut self, skill_id: i32, level: i32, sub_level: i32) {
        self.0.insert(skill_id, level);
        if sub_level > 0 {
            self.1.insert(skill_id, sub_level);
        } else {
            self.1.remove(&skill_id);
        }
    }

    #[must_use]
    pub fn sub_level(&self, skill_id: i32) -> i32 {
        if self.0.contains_key(&skill_id) {
            self.1.get(&skill_id).copied().unwrap_or(0)
        } else {
            0
        }
    }
}

/// Each landing of a buff takes a fresh value, and a tick armed under an older
/// one ends itself, so a re-landed buff never runs two chains.
#[derive(Component, Debug, Clone, Default)]
pub struct TickChains {
    pub next: u64,
    pub live: FxHashMap<(i32, i32), u64>,
}

#[derive(Component, Debug, Clone, Default)]
pub struct RuneSkills(pub FxHashMap<i32, i32>);

/// Keyed by the triggered skill's id: adding it again replaces, and removing
/// one option takes one entry.
#[derive(Component, Debug, Clone, Default)]
pub struct OptionTriggers(pub FxHashMap<i32, crate::option_data::OptionTrigger>);

/// Slots 0–2 are regular, 3 is premium.
#[derive(Component, Debug, Clone, Default)]
pub struct HennaSlots(pub [Option<i32>; 4]);

impl HennaSlots {
    #[must_use]
    pub fn worn(&self) -> usize {
        self.0[..3].iter().filter(|s| s.is_some()).count()
    }

    pub fn dye_ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.0[..3].iter().filter_map(|s| *s)
    }

    #[must_use]
    pub fn premium(&self) -> Option<i32> {
        self.0[3]
    }

    /// Holds epoch ms. Keyed by slot alone, not by class index.
    #[must_use]
    pub fn duration_var(slot: usize) -> String {
        format!("HennaDuration{slot}")
    }

    /// Rows are `(slot 1-4, dye id)`. Bad slots, id 0, unknown dyes and expired
    /// dyes are skipped.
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

/// Keyed by `Skill::reuse_key()`; expiry is checked on read.
#[derive(Component, Debug, Clone, Default)]
pub struct Reuses(pub FxHashMap<i32, crate::model::SkillReuse>);

#[derive(Component, Debug, Clone, Default)]
pub struct ClassBank {
    pub effects: FxHashMap<
        i32,
        (
            Vec<crate::model::rows::SkillBuffRow>,
            Vec<crate::model::rows::SkillReuseRow>,
        ),
    >,
    pub dwarven_recipes: FxHashMap<i32, Vec<i32>>,
}

#[derive(Component, Debug, Clone, Default)]
pub struct ItemReuses(pub FxHashMap<i32, ItemReuse>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemReuse {
    pub item_id: i32,
    pub until_tick: u64,
    pub total_ms: i32,
    pub group: i32,
}

/// Unlike [`Reuses`], never persisted and never shown in `SkillCoolTime`.
#[derive(Component, Debug, Clone, Default)]
pub struct DisabledSkills(pub FxHashMap<i32, u64>);

#[derive(Component, Debug, Clone, Default)]
pub struct Buffs(pub Vec<ActiveBuff>);

/// Its `expires_at_tick` keeps counting while it is off.
#[derive(Debug, Clone)]
pub struct SuppressedBuff {
    pub buff: ActiveBuff,
    pub until_tick: u64,
}

impl SuppressedBuff {
    #[must_use]
    pub fn secs_left(&self, now_tick: u64) -> i32 {
        self.until_tick
            .saturating_sub(now_tick)
            .div_ceil(10)
            .to_i32()
    }
}

/// On this server a cancel suppresses a buff instead of removing it.
#[derive(Component, Debug, Clone, Default)]
pub struct SuppressedBuffs(pub Vec<SuppressedBuff>);

impl SuppressedBuffs {
    #[must_use]
    pub fn holds(&self, skill_id: i32) -> bool {
        self.0.iter().any(|s| s.buff.skill_id == skill_id)
    }
}
