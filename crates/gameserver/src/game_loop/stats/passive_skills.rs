use crate::game_loop::world::World;
use data::model::components::skills::{ClanSkills, OptionSkills, SkillBook};
use data::model::inventory::Inventory;
use data::model::skill::condition::SkillCondition;
use data::model::skill::effects::StatModifierEffect;

/// Re-applies the conditioned passives and broadcasts only the stats that
/// moved. Call after any equip or unequip.
pub(crate) fn refresh_conditioned_passives(world: &mut World, object_id: i32) {
    let before = crate::game_loop::character::player_info::stat_snapshot(world, object_id);
    if recompute_conditioned_passives(world, object_id) {
        crate::game_loop::character::player_info::broadcast_modified_stats(
            world, object_id, before,
        );
    }
    crate::game_loop::skills::expertise::refresh_expertise_penalty(world, object_id);
}

pub(crate) fn refresh_conditioned_passives_since(
    world: &mut World,
    object_id: i32,
    before: Option<crate::game_loop::character::player_info::StatSnapshot>,
) {
    recompute_conditioned_passives(world, object_id);
    crate::game_loop::character::player_info::broadcast_modified_stats(world, object_id, before);
    crate::game_loop::skills::expertise::refresh_expertise_penalty(world, object_id);
}

/// Call from the paths that move a player's HP, so HP-conditioned passives and
/// buffs switch on and off.
pub(crate) fn refresh_on_hp_change(world: &mut World, object_id: i32) {
    use data::model::skill::effects::SkillEffect;
    crate::game_loop::skills::effects::fire_hp_change_triggers(world, object_id);
    let carries = world
        .objects
        .get_component::<SkillBook>(&object_id)
        .is_some_and(|book| {
            book.0.iter().any(|(&id, &level)| {
                world.data.skill_data.get(id, level).is_some_and(|s| {
                    s.effects
                        .iter()
                        .any(|e| matches!(e, SkillEffect::StatModifier(m) if m.hp_percent > 0))
                })
            })
        })
        || holds_passive_where(world, object_id, |s| {
            s.passive_conditions.iter().any(|c| {
                matches!(
                    c,
                    SkillCondition::RemainVital {
                        vital: data::model::skill::Vital::Hp,
                        ..
                    }
                )
            })
        })
        || holds_buff_where(world, object_id, |m| m.hp_percent > 0);
    if !carries {
        return;
    }
    refresh_conditioned_passives(world, object_id);
}

pub(crate) fn refresh_world_gated_passives(world: &mut World, object_id: i32) {
    if holds_passive_where(world, object_id, |s| {
        s.passive_conditions.iter().any(needs_world)
    }) {
        refresh_conditioned_passives(world, object_id);
    }
}

fn needs_world(c: &SkillCondition) -> bool {
    !matches!(
        c,
        SkillCondition::EquipWeapon { .. }
            | SkillCondition::HandedWeapon { .. }
            | SkillCondition::EquipShield
            | SkillCondition::EquipArmor { .. }
            | SkillCondition::EquipSigil
            | SkillCondition::TargetMyParty { .. }
    )
}

pub(crate) fn holds_passive_where(
    world: &World,
    object_id: i32,
    pred: impl Fn(&data::model::skill::Skill) -> bool,
) -> bool {
    let book = world
        .objects
        .get_component::<SkillBook>(&object_id)
        .into_iter()
        .flat_map(|b| b.0.iter().map(|(&id, &level)| (id, level, 0)));
    let options = world
        .objects
        .get_component::<OptionSkills>(&object_id)
        .into_iter()
        .flat_map(|o| o.0.iter().map(|(&id, &level)| (id, level, o.sub_level(id))));
    let clan = world
        .objects
        .get_component::<ClanSkills>(&object_id)
        .into_iter()
        .flat_map(|c| c.0.iter().map(|(&id, &level)| (id, level, 0)));
    book.chain(options)
        .chain(clan)
        .filter_map(|(id, level, sub)| {
            crate::game_loop::skills::skill_variant(world, id, level, sub)
        })
        .any(pred)
}

/// Same, without sending packets; returns whether the applied set changed.
pub(crate) fn recompute_conditioned_passives(world: &mut World, object_id: i32) -> bool {
    let book_changed = crate::game_loop::skills::added::refresh(world, object_id);
    // Rebuild the skill rate tables here: the buff diff below returns early
    // when stats are unchanged and would skip them.
    crate::game_loop::skills::effects::refresh_passive_skill_rates(world, object_id);

    let Some(book) = world.objects.get_component::<SkillBook>(&object_id) else {
        return false;
    };
    let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
        return false;
    };
    let no_options = OptionSkills::default();
    let options = world
        .objects
        .get_component::<OptionSkills>(&object_id)
        .unwrap_or(&no_options);
    let no_clan = ClanSkills::default();
    let clan = world
        .objects
        .get_component::<ClanSkills>(&object_id)
        .unwrap_or(&no_clan);
    let night = data::model::game_time::is_night_at(world.now_millis());
    let hp_percent = crate::game_loop::combat::hp_percent_of(world, object_id);
    let target = crate::game_loop::skills::conditions::passive_target(world, object_id);
    let desired = data::model::equip_conditions::conditioned_passive_buffs(
        &world.data,
        book,
        &[(&options.0, Some(&options.1)), (&clan.0, None)],
        inventory,
        hp_percent,
        night,
        |skill| {
            crate::game_loop::skills::conditions::passive_stat_gate(world, object_id, target, skill)
        },
    );
    let desired_pairs: Vec<(i32, Vec<StatModifierEffect>)> = desired
        .iter()
        .map(|b| (b.skill_id, b.effects.clone()))
        .collect();

    let current: Vec<(i32, Vec<StatModifierEffect>)> =
        crate::game_loop::skills::effects::buffs_snapshot(world, object_id, |buff| {
            (buff.passive
                && (book.0.contains_key(&buff.skill_id)
                    || options.0.contains_key(&buff.skill_id)
                    || clan.0.contains_key(&buff.skill_id)))
            .then(|| (buff.skill_id, buff.effects.clone()))
        });
    if same_buff_set(&current, &desired_pairs) {
        return refold_conditioned_buffs(world, object_id) || book_changed;
    }

    let mut managed_ids: Vec<i32> = current.iter().map(|(id, _)| *id).collect();
    for b in &desired {
        if !managed_ids.contains(&b.skill_id) {
            managed_ids.push(b.skill_id);
        }
    }

    let swapped = crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| {
        for &skill_id in &managed_ids {
            ctx.remove(skill_id);
        }
        for buff in desired {
            ctx.apply(buff);
        }
    });
    if swapped.is_none() {
        return false;
    }
    // Max HP/MP/CP are cached, so without this a passive's max bonus does not
    // show until another recompute.
    crate::game_loop::skills::effects::recompute_max_vitals(world, object_id);
    true
}

fn refold_conditioned_buffs(world: &mut World, object_id: i32) -> bool {
    if !holds_buff_where(world, object_id, |m| {
        m.armor_condition != 0 || m.weapon_condition != 0 || m.two_handed || m.hp_percent > 0
    }) {
        return false;
    }
    crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| {
        ctx.rebuild();
    });
    crate::game_loop::skills::effects::recompute_max_vitals(world, object_id);
    true
}

fn holds_buff_where(
    world: &World,
    object_id: i32,
    pred: impl Fn(&StatModifierEffect) -> bool,
) -> bool {
    world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&object_id)
        .is_some_and(|buffs| {
            buffs
                .0
                .iter()
                .any(|b| b.in_use && !b.passive && b.effects.iter().any(&pred))
        })
}

fn same_buff_set(
    a: &[(i32, Vec<StatModifierEffect>)],
    b: &[(i32, Vec<StatModifierEffect>)],
) -> bool {
    a.len() == b.len() && a.iter().all(|entry| b.contains(entry))
}
