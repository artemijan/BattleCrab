//! Port of `Player.refreshExpertisePenalty` (gated on `Config.ExpertisePenalty`).
//!
//! Equipping a weapon or piece of armor whose grade is higher than the grade
//! the character may wear (`Player.getExpertiseLevel`, the level of the
//! `EXPERTISE` skill) applies a grade-penalty debuff — the weapon penalty skill
//! `6209` and/or the armor penalty skill `6213`, each at a level of 1-4 for how
//! many grades over the character is. Those passive skills carry the actual
//! stat malus (accuracy/atk-speed/speed/… down); the penalty level is also sent
//! to the client in `EtcStatusUpdate` so it can draw the penalty icons.

use crate::data::item_data::kinds::{CrystalType, EtcItemType, ItemKind};
use crate::model::components::skills::SkillBook;
use crate::model::components::stats::ExpertisePenalty;
use crate::model::inventory::Inventory;
use crate::model::skill::active_buff::ActiveBuff;
use crate::model::skill::effects::StatModifierEffect;
use crate::world::World;

/// Java `CommonSkill.WEAPON_GRADE_PENALTY`.
pub(crate) const WEAPON_GRADE_PENALTY: i32 = 6209;
/// Java `CommonSkill.ARMOR_GRADE_PENALTY`.
pub(crate) const ARMOR_GRADE_PENALTY: i32 = 6213;
/// Java `CommonSkill.EXPERTISE` — the skill whose level *is* the highest grade
/// the character may wear without penalty (`Player.getExpertiseLevel`).
const EXPERTISE_SKILL: i32 = 239;

/// Java `Player.getExpertiseLevel()`, as a [`CrystalType::level`]: the grade
/// `RemoveEquipPenalty` on the `EXPERTISE` skill sets, whose `<grade>` table
/// runs D…R99 for levels 1…10. That is the same ladder as `level()`, so the
/// skill's level *is* the grade level; 0 (NONE) without the skill.
///
/// [`CrystalType::level`]: crate::data::item_data::kinds::CrystalType::level
pub(crate) fn expertise_level(world: &World, object_id: i32) -> i32 {
    world
        .objects
        .get_component::<SkillBook>(&object_id)
        .and_then(|s| s.0.get(&EXPERTISE_SKILL).copied())
        .unwrap_or(0)
        .max(0)
}

/// `Player._expertisePenaltyBonus`, set by `CrystalGradeModify` (the
/// Expertise Rune passives): grades added to the expertise level before the
/// penalty is worked out.
///
/// F32: Java keeps one int that each carrier's `onStart` overwrites and each
/// `onExit` zeroes, so with two runes held the last one started wins and
/// dropping either leaves no bonus. The port takes the highest started one.
fn expertise_penalty_bonus(world: &World, object_id: i32) -> i32 {
    if !world
        .objects
        .has_component::<crate::model::Player>(&object_id)
    {
        return 0;
    }
    grade_bonus(crate::game_loop::skills::effects::started_skills(world, object_id).iter())
}

/// The highest `CrystalGradeModify` amount among `skills`, 0 without one.
fn grade_bonus<'a>(skills: impl Iterator<Item = &'a crate::model::skill::Skill>) -> i32 {
    use crate::model::skill::effects::SkillEffect;
    skills
        .flat_map(|s| s.effects.iter())
        .filter_map(|e| match e {
            SkillEffect::CrystalGradeModify { amount } => Some(*amount),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

/// Each equipped item's `(isArmor(), grade level)` for the penalty loop:
/// arrows and bolts are skipped.
fn equipped_grades<'a>(
    data: &'a crate::data::GameData,
    inventory: &'a Inventory,
) -> impl Iterator<Item = (bool, i32)> + 'a {
    inventory.equipped_items().into_iter().filter_map(|item| {
        let t = data.item_data.get(item.item_id)?;
        if matches!(t.etc_item_type, EtcItemType::Arrow | EtcItemType::Bolt) {
            return None;
        }
        Some((t.kind == ItemKind::Armor, t.crystal_type.level()))
    })
}

/// `Player.restore`'s `refreshExpertisePenalty()`, at character load: the
/// player has no client yet and is not online, so neither the skill list,
/// the `EtcStatusUpdate` nor `broadcastModifiedStats` goes anywhere. The
/// penalty skills go into the load-time stat maps and the penalty is kept on
/// the bundle, so the `EnterWorld` burst (`UserInfo`, `SkillList`,
/// `EtcStatusUpdate`) already carries them. The bonus is read off the
/// load-time passives: item-granted carriers come with the restore that
/// follows the spawn, and its refresh moves the penalty, still before the
/// burst and with no client to send to, when they do.
pub(crate) fn apply_at_load(world: &World, bundle: &mut crate::model::PlayerData) {
    if !world.cfg.character.expertise_penalty {
        return;
    }
    let bonus = grade_bonus(
        bundle
            .buffs
            .0
            .iter()
            .filter_map(|b| world.data.skill_data.get(b.skill_id, b.skill_level)),
    );
    let expertise = (bundle
        .skills
        .0
        .get(&EXPERTISE_SKILL)
        .copied()
        .unwrap_or(0)
        .max(0)
        + bonus)
        .clamp(0, CrystalType::R99.level());
    let (weapon, armor) =
        compute_penalties(expertise, equipped_grades(&world.data, &bundle.inventory));
    for (skill_id, level) in [(WEAPON_GRADE_PENALTY, weapon), (ARMOR_GRADE_PENALTY, armor)] {
        if let Some((level, effects)) = penalty_effects(world, skill_id, level) {
            bundle.player.apply_buff(
                &world.data,
                &mut bundle.base_stats,
                &mut bundle.stat_modifiers,
                &bundle.inventory,
                &mut bundle.buffs,
                &mut bundle.speeds,
                &mut bundle.combat,
                ActiveBuff::passive_pump(skill_id, level, effects),
            );
        }
    }
    bundle.expertise_penalty = ExpertisePenalty { weapon, armor };
}

/// Port of `Player.refreshExpertisePenalty`. Recomputes the weapon/armor grade
/// penalties from currently-equipped gear versus the character's expertise
/// level, (re)applies the penalty debuff skills and, when the penalty
/// changed, sends what Java's `addSkill` / `removeSkill` →
/// `recalculateStats(true)` sends (`broadcastModifiedStats`: the masked
/// `UserInfo` and `CharInfo`), then the skill list and `EtcStatusUpdate`.
/// No-op when `Config.ExpertisePenalty` is off (Java returns early) or when
/// nothing changed. Call after any equip/unequip; the login's runs at load
/// ([`apply_at_load`]).
pub(crate) fn refresh_expertise_penalty(world: &mut World, object_id: i32) {
    if !world.cfg.character.expertise_penalty {
        return;
    }

    // --- read phase: expertise level + highest over-grade weapon/armor. ---
    let (weapon_penalty, armor_penalty) = {
        // `_expertiseLevel.plusLevel(_expertisePenaltyBonus)`, held to
        // NONE..=R99.
        let expertise = (expertise_level(world, object_id)
            + expertise_penalty_bonus(world, object_id))
        .clamp(0, CrystalType::R99.level());
        let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
            return;
        };
        // `isArmor()` feeds the armor penalty and everything else the weapon
        // one.
        compute_penalties(expertise, equipped_grades(&world.data, inventory))
    };

    let current = world
        .objects
        .get_component::<ExpertisePenalty>(&object_id)
        .copied()
        .unwrap_or_default();
    if current.weapon == weapon_penalty && current.armor == armor_penalty {
        return;
    }

    // Clone the penalty skills' stat effects before borrowing objects mutably.
    let weapon_effects = penalty_effects(world, WEAPON_GRADE_PENALTY, weapon_penalty);
    let armor_effects = penalty_effects(world, ARMOR_GRADE_PENALTY, armor_penalty);

    // `recalculateStats(true)`'s copy of the old maps, for the diff below.
    let before = crate::game_loop::character::player_info::stat_snapshot(world, object_id);
    // --- apply phase: swap the penalty buffs, recompute stats. Scoped so the
    // entity-store borrow ends before the component/packet work below. ---
    {
        let applied = crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| {
            // `remove` rebuilds the modifier maps from the *remaining* buffs,
            // so removing then re-adding at the new level leaves no stale
            // penalty modifiers (a no-op when the penalty wasn't present).
            ctx.remove(WEAPON_GRADE_PENALTY);
            ctx.remove(ARMOR_GRADE_PENALTY);
            if let Some((level, effects)) = weapon_effects {
                ctx.apply(ActiveBuff::passive_pump(
                    WEAPON_GRADE_PENALTY,
                    level,
                    effects,
                ));
            }
            if let Some((level, effects)) = armor_effects {
                ctx.apply(ActiveBuff::passive_pump(
                    ARMOR_GRADE_PENALTY,
                    level,
                    effects,
                ));
            }
        });
        if applied.is_none() {
            return;
        }
    }

    if let Some(ep) = world
        .objects
        .get_component_mut::<ExpertisePenalty>(&object_id)
    {
        ep.weapon = weapon_penalty;
        ep.armor = armor_penalty;
    }

    // `addSkill` / `removeSkill` → `recalculateStats(true)` →
    // `broadcastModifiedStats`: the masked `UserInfo` (Java has no full one
    // here). Its own `refreshExpertisePenalty` finds the penalty just stored
    // and does nothing. Java recalculates once per penalty skill; the port
    // swaps both in one recompute, so a weapon and armor change together send
    // one mask with both changes.
    crate::game_loop::character::player_info::broadcast_modified_stats(world, object_id, before);
    // Then `sendSkillList()` ("Update expertise penalty icon in skill list")
    // and `EtcStatusUpdate`.
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, object_id) {
        if let Some(packet) = crate::game_loop::helpers::skill_list_packet(world, object_id) {
            crate::game_loop::helpers::send_to_client(world, client_id, packet);
            crate::game_loop::character::subclass::send_acquire_skill_list(world, object_id);
        }
        crate::game_loop::helpers::send_etc_status_update(world, client_id, object_id);
    }
}

/// Pure port of the penalty arithmetic in `refreshExpertisePenalty`: given the
/// expertise level (bonus included) and each equipped item's
/// `(is_armor, grade)`, return the `(weapon, armor)` penalty levels. Only
/// over-grade items count. The armor penalty is how many over-grade armor
/// pieces are worn ("depending on amount of penalty armors equipped, not grade
/// level difference"), and the weapon penalty how many grades over the last
/// over-grade non-armor item is, each clamped to 0-4.
fn compute_penalties(
    expertise: i32,
    equipped: impl IntoIterator<Item = (bool, i32)>,
) -> (i32, i32) {
    let mut weapon = 0;
    let mut armor = 0;
    for (is_armor, grade) in equipped {
        if grade <= expertise {
            continue;
        }
        if is_armor {
            armor = (armor + 1).clamp(0, 4);
        } else {
            weapon = (grade - expertise).clamp(0, 4);
        }
    }
    (weapon, armor)
}

/// The penalty skill's continuous stat effects at `level`, paired with the
/// level — or `None` when `level == 0` (no penalty) or the skill level isn't
/// loaded. Cloned out so the caller can drop the `GameData` borrow before
/// mutating the entity store.
fn penalty_effects(
    world: &World,
    skill_id: i32,
    level: i32,
) -> Option<(i32, Vec<StatModifierEffect>)> {
    if level <= 0 {
        return None;
    }
    let skill = world.data.skill_data.get(skill_id, level)?;
    Some((level, skill.stat_modifier_effects()))
}

#[cfg(test)]
mod tests {
    use super::compute_penalties;

    // Grades: D=1, C=2, B=3, A=4, S=5 (CrystalType::level).
    const D: i32 = 1;
    const C: i32 = 2;
    const B: i32 = 3;

    #[test]
    fn no_penalty_when_gear_is_at_or_below_expertise() {
        // Expertise C (2); wearing a C weapon + D armor — nothing over-grade.
        assert_eq!(compute_penalties(C, [(false, C), (true, D)]), (0, 0));
    }

    #[test]
    fn the_weapon_penalty_is_grades_over_expertise() {
        // Expertise D (1); a B weapon (3) is 2 grades over.
        assert_eq!(compute_penalties(D, [(false, B)]), (2, 0));
    }

    #[test]
    fn the_armor_penalty_counts_over_grade_pieces() {
        // Two over-grade armor pieces over a D character → 2, however far over.
        assert_eq!(compute_penalties(D, [(true, C), (true, B)]), (0, 2));
        assert_eq!(compute_penalties(D, [(true, 5)]), (0, 1));
    }

    #[test]
    fn penalty_clamps_to_four() {
        // No expertise (0) wearing an S-grade weapon (5) → clamps at 4.
        assert_eq!(compute_penalties(0, [(false, 5)]), (4, 0));
        assert_eq!(compute_penalties(0, [(true, 1); 6]), (0, 4));
    }
}
