use crate::game_loop::world::World;
use data::item_data::kinds::{CrystalType, EtcItemType, ItemKind};
use data::model::components::skills::SkillBook;
use data::model::components::stats::ExpertisePenalty;
use data::model::inventory::Inventory;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effects::StatModifierEffect;

pub(crate) const WEAPON_GRADE_PENALTY: i32 = 6209;
pub(crate) const ARMOR_GRADE_PENALTY: i32 = 6213;
const EXPERTISE_SKILL: i32 = 239;

/// The `EXPERTISE` skill's level is the grade level the character may wear; 0
/// (none) without the skill.
pub(crate) fn expertise_level(world: &World, object_id: i32) -> i32 {
    world
        .objects
        .get_component::<SkillBook>(&object_id)
        .and_then(|s| s.0.get(&EXPERTISE_SKILL).copied())
        .unwrap_or(0)
        .max(0)
}

fn expertise_penalty_bonus(world: &World, object_id: i32) -> i32 {
    if !world
        .objects
        .has_component::<data::model::Player>(&object_id)
    {
        return 0;
    }
    grade_bonus(crate::game_loop::skills::effects::started_skills(world, object_id).iter())
}

fn grade_bonus<'a>(skills: impl Iterator<Item = &'a data::model::skill::Skill>) -> i32 {
    use data::model::skill::effects::SkillEffect;
    skills
        .flat_map(|s| s.effects.iter())
        .filter_map(|e| match e {
            SkillEffect::CrystalGradeModify { amount } => Some(*amount),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

/// (is armor, grade level) for each equipped item; arrows and bolts are
/// skipped.
fn equipped_grades<'a>(
    data: &'a data::GameData,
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

/// At load the player has no client yet: the penalty goes into the stat maps
/// and the bundle, and the `EnterWorld` packets carry it.
pub(crate) fn apply_at_load(world: &World, bundle: &mut data::model::PlayerData) {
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

/// Call after every equip or unequip; login uses [`apply_at_load`] instead.
pub(crate) fn refresh_expertise_penalty(world: &mut World, object_id: i32) {
    if !world.cfg.character.expertise_penalty {
        return;
    }

    let (weapon_penalty, armor_penalty) = {
        let expertise = (expertise_level(world, object_id)
            + expertise_penalty_bonus(world, object_id))
        .clamp(0, CrystalType::R99.level());
        let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
            return;
        };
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

    let weapon_effects = penalty_effects(world, WEAPON_GRADE_PENALTY, weapon_penalty);
    let armor_effects = penalty_effects(world, ARMOR_GRADE_PENALTY, armor_penalty);

    let before = crate::game_loop::character::player_info::stat_snapshot(world, object_id);
    {
        let applied = crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| {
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

    // Call only after the new penalty is stored: this calls back into the
    // refresh, which then does nothing.
    crate::game_loop::character::player_info::broadcast_modified_stats(world, object_id, before);
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, object_id) {
        if let Some(packet) = crate::game_loop::helpers::skill_list_packet(world, object_id) {
            crate::game_loop::helpers::send_to_client(world, client_id, packet);
            crate::game_loop::character::subclass::send_acquire_skill_list(world, object_id);
        }
        crate::game_loop::helpers::send_etc_status_update(world, object_id);
    }
}

/// Armor penalty: the number of over-grade armor pieces. Weapon penalty: how
/// many grades over the last over-grade non-armor item is. Each is clamped to
/// 0-4.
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

    const D: i32 = 1;
    const C: i32 = 2;
    const B: i32 = 3;
    const S: i32 = 5;

    #[test]
    fn penalties_count_only_what_is_over_the_expertise() {
        let weapon = |grade| (false, grade);
        let armor = |grade| (true, grade);
        for (label, expertise, equipped, penalties) in [
            ("nothing over grade", C, vec![weapon(C), armor(D)], (0, 0)),
            ("a weapon: by how many grades", D, vec![weapon(B)], (2, 0)),
            ("armor: by the piece", D, vec![armor(C), armor(B)], (0, 2)),
            ("armor: however far over", D, vec![armor(S)], (0, 1)),
            ("a weapon stops at 4", 0, vec![weapon(S)], (4, 0)),
            ("armor stops at 4", 0, vec![armor(D); 6], (0, 4)),
        ] {
            assert_eq!(compute_penalties(expertise, equipped), penalties, "{label}");
        }
    }
}
