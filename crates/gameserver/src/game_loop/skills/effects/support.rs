use super::caster_display_name;
use super::charges::arm_charge_decay;
use super::creature_level;
use super::creature_name;
use super::player_or_npc_level;
use crate::game_loop::character::inventory;
pub(crate) use crate::game_loop::helpers::{
    send_sm_bare_to_player as send_sm, send_sm_to_player as send_sm_with,
};
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::components::stats::CombatStats;
use data::model::skill::Skill;
use data::model::skill::effects::{RestorationGroup, SkillEffect};
use data::model::{Player, formulas};
use network::server_packets;

pub(crate) fn give_item(
    world: &mut World,
    target_oid: i32,
    item_id: i32,
    item_count: i64,
    item_enchant_level: i32,
) {
    use server_packets::sm_ids;

    if item_id <= 0 || item_count <= 0 {
        send_sm(world, target_oid, sm_ids::THERE_WAS_NOTHING_FOUND_INSIDE);
        return;
    }
    grant_and_notify(
        world,
        target_oid,
        &[(item_id, item_count, item_enchant_level.max(0))],
    );
}

/// All carriers share one tally; reaching `exp` resets it and pays one item.
pub(crate) fn on_exp_gained(world: &mut World, player_oid: i32, exp: i64) {
    use data::model::components::skills::GiveItemByExpProgress;
    if exp < 1 {
        return;
    }
    let listeners: Vec<(i64, i32)> = super::triggers::started_skills(world, player_oid)
        .into_iter()
        .flat_map(|s| s.effects)
        .filter_map(|e| match e {
            SkillEffect::GiveItemByExp { exp, item_id } => Some((exp, item_id)),
            _ => None,
        })
        .collect();
    for (threshold, item_id) in listeners {
        let sum = world
            .objects
            .get_component::<GiveItemByExpProgress>(&player_oid)
            .map_or(0, |p| p.0)
            .saturating_add(exp);
        if sum >= threshold {
            world
                .objects
                .remove_component::<GiveItemByExpProgress>(&player_oid);
            grant_and_notify(world, player_oid, &[(item_id, 1, 0)]);
        } else {
            world
                .objects
                .add_components(&player_oid, GiveItemByExpProgress(sum));
        }
    }
}

pub(crate) fn give_item_random(world: &mut World, target_oid: i32, groups: &[RestorationGroup]) {
    use server_packets::sm_ids;

    let rnd_num = 100.0 * world.roll_f64();
    let mut chance_from = 0.0;
    let mut picked = None;
    for group in groups {
        if rnd_num >= chance_from && rnd_num <= chance_from + group.chance {
            picked = Some(&group.items);
            break;
        }
        chance_from += group.chance;
    }
    let Some(items) = picked else {
        send_sm(world, target_oid, sm_ids::THERE_WAS_NOTHING_FOUND_INSIDE);
        return;
    };
    let rate = world.cfg.rates.rate_extractable;
    let grants: Vec<(i32, i64, i32)> = items
        .iter()
        .filter(|i| i.item_id > 0 && i.count > 0)
        .map(|i| {
            let enchant = if i.max_enchant > 0 {
                i.min_enchant + world.roll(i.max_enchant - i.min_enchant + 1)
            } else {
                0
            };
            (i.item_id, (i.count.to_f64() * rate).to_i64(), enchant)
        })
        .collect();
    grant_and_notify(world, target_oid, &grants);
}

pub(crate) fn grant_and_notify(world: &mut World, target_oid: i32, grants: &[(i32, i64, i32)]) {
    use data::model::inventory::Inventory;
    use server_packets::{SmParam, sm_ids};

    for &(item_id, amount, enchant) in grants {
        let Some(added) = inventory::add_inventory_item_tracked(world, target_oid, item_id, amount)
        else {
            continue;
        };
        // A stackable grant returns an existing stack's oid, which must not be
        // enchanted.
        if enchant > 0
            && !world
                .data
                .item_data
                .get(item_id)
                .is_some_and(|t| t.is_stackable)
            && let Some(inv) = world.objects.get_component_mut::<Inventory>(&target_oid)
        {
            for &(oid, _) in &added {
                inv.set_item_enchant(oid, enchant);
            }
        }
        // Snapshot after the enchant stamp, so that the packet carries the
        // `+N`.
        let changes = inventory::added_changes(world, target_oid, &added);
        if let Some(client_id) = helpers::client_for_player(world, target_oid) {
            let sm = if amount <= 1 && enchant > 0 {
                server_packets::system_message_with(
                    sm_ids::YOU_HAVE_OBTAINED_A_S1_S2,
                    &[SmParam::Int(enchant), SmParam::ItemName(item_id)],
                )
            } else {
                server_packets::obtained_item_sm(item_id, amount)
            };
            helpers::send_to_client(world, client_id, sm);
            inventory::send_inventory_update(world, target_oid, &changes);
        }
    }
}

pub(crate) fn broadcast_social_action(world: &mut World, oid: i32, action_id: i32) {
    let pkt = server_packets::social_action(oid, action_id);
    broadcast::broadcast_from(world, oid, &pkt);
}

fn magic_success_input<'a>(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    penalty: &'a [f64],
) -> formulas::magic::MagicSuccess<'a> {
    // This is the `Attackable` class test, not auto-attackability: a peaceful
    // NPC on either side takes the `PvP` branch.
    let is_attackable = |oid: i32| {
        crate::game_loop::combat::is_npc_oid(oid)
            && npc::npc_template(world, oid)
                .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
    };

    let caster_player_level = world
        .objects
        .get_component::<data::model::Player>(&caster_oid)
        .map(|p| p.level);

    let target_is_raid = npc::is_raid_npc(world, target_oid)
        || world
            .objects
            .get_component::<npc::minions::MinionOf>(&target_oid)
            .is_some_and(|leader| npc::is_raid_npc(world, leader.0));

    formulas::magic::MagicSuccess {
        pve: is_attackable(caster_oid) || is_attackable(target_oid),
        target_level: creature_level(world, target_oid),
        effective_level: if world
            .cfg
            .character
            .calculate_magic_success_by_skill_magic_level
            && skill.magic_level > 0
        {
            skill.magic_level
        } else {
            player_or_npc_level(world, caster_oid)
        },
        caster_player_level,
        target_is_raid,
        min_npc_level_for_magic_penalty: world.cfg.npc.min_npc_level_for_magic_penalty,
        skill_chance_penalty: penalty,
        res_modifier: helpers::stat_mul(
            world,
            target_oid,
            data::model::stats::Stat::MagicSuccessRes,
        ),
        magic_accuracy: world
            .objects
            .get_component::<CombatStats>(&caster_oid)
            .map_or(0, |c| c.magic_accuracy),
        magic_evasion: world
            .objects
            .get_component::<CombatStats>(&target_oid)
            .map_or(0, |c| c.magic_evasion),
    }
}

pub(super) fn magic_succeeds(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    let penalty = world
        .cfg
        .npc
        .skill_chance_penalty_for_lvl_differences
        .clone();
    let input = magic_success_input(world, caster_oid, target_oid, skill, &penalty);
    formulas::magic::calc_magic_success(&input, world.roll(100))
}

/// A failed roll is rolled a second time to pick half damage or a flat 1. Only
/// a player attacker gets the reduction: an NPC caster that fails still deals
/// full damage.
pub(crate) fn roll_magic_failure(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    is_drain: bool,
) -> formulas::magic::MagicFailure {
    use server_packets::{SmParam, sm_ids};

    if !world.cfg.character.magic_failures || magic_succeeds(world, caster_oid, target_oid, skill) {
        return formulas::magic::MagicFailure::None;
    }

    let caster_is_player = world
        .objects
        .get_component::<data::model::Player>(&caster_oid)
        .is_some();
    let target_is_player = world
        .objects
        .get_component::<data::model::Player>(&target_oid)
        .is_some();

    let outcome = if caster_is_player {
        if magic_succeeds(world, caster_oid, target_oid, skill) {
            send_sm(
                world,
                caster_oid,
                if is_drain {
                    sm_ids::DRAIN_WAS_ONLY_50_PERCENT_SUCCESSFUL
                } else {
                    sm_ids::YOUR_ATTACK_HAS_FAILED
                },
            );
            formulas::magic::MagicFailure::Half
        } else {
            let target_name = creature_name(world, target_oid);
            send_sm_with(
                world,
                caster_oid,
                sm_ids::C1_HAS_RESISTED_YOUR_S2,
                &[SmParam::Text(target_name), skill.name_param()],
            );
            formulas::magic::MagicFailure::Resisted
        }
    } else {
        formulas::magic::MagicFailure::None
    };

    if target_is_player {
        let caster_name = caster_display_name(world, caster_oid);
        send_sm_with(
            world,
            target_oid,
            if is_drain {
                sm_ids::YOU_RESISTED_C1_S_DRAIN
            } else {
                sm_ids::YOU_RESISTED_C1_S_MAGIC
            },
            &[SmParam::Text(caster_name)],
        );
    }

    outcome
}

/// Unlike [`roll_magic_failure`]: one roll and no flat-1 branch, and only a
/// player attacker's drain is halved.
pub(crate) fn roll_mana_failure(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> formulas::magic::MagicFailure {
    use commons::system_messages::generated::{
        C1_WEAKLY_RESISTED_C2_S_MAGIC, DAMAGE_IS_DECREASED_BECAUSE_C1_RESISTED_C2_S_MAGIC,
    };
    if !world.cfg.character.magic_failures || magic_succeeds(world, caster_oid, target_oid, skill) {
        return formulas::magic::MagicFailure::None;
    }
    let is_player = |oid: i32| world.objects.has_component::<data::model::Player>(&oid);
    let (caster_is_player, target_is_player) = (is_player(caster_oid), is_player(target_oid));
    let (target_name, caster_name) = (
        creature_name(world, target_oid),
        creature_name(world, caster_oid),
    );
    if caster_is_player {
        let message = DAMAGE_IS_DECREASED_BECAUSE_C1_RESISTED_C2_S_MAGIC::new(
            target_name.clone(),
            caster_name.clone(),
        );
        helpers::send_to_player(world, caster_oid, server_packets::system_message(&message));
    }
    if target_is_player {
        let message = C1_WEAKLY_RESISTED_C2_S_MAGIC::new(target_name, caster_name);
        helpers::send_to_player(world, target_oid, server_packets::system_message(&message));
    }
    if caster_is_player {
        formulas::magic::MagicFailure::Half
    } else {
        formulas::magic::MagicFailure::None
    }
}

/// The SP goes to the effector, with no vitality or rate bonus.
pub(crate) fn give_sp(world: &mut World, caster_oid: i32, target_oid: i32, sp: i64) {
    if players_and_effected_alive(world, caster_oid, target_oid) {
        crate::game_loop::death::add_exp_and_sp(world, caster_oid, 0.0, sp.to_f64(), false);
    }
}

fn players_and_effected_alive(world: &World, caster_oid: i32, target_oid: i32) -> bool {
    world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
        && world
            .objects
            .has_component::<data::model::Player>(&target_oid)
        && !helpers::is_alike_dead(world, target_oid)
}

/// Below `level` the scroll pays `xp / 100 * percentage`, otherwise `xp`.
pub(crate) fn give_xp(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    xp: i64,
    level: i32,
    percentage: f64,
) {
    if !players_and_effected_alive(world, caster_oid, target_oid) {
        return;
    }
    let player_level = helpers::level_of(world, caster_oid).unwrap_or(0);
    let amount = if player_level < level {
        (xp.to_f64() / 100.0) * percentage
    } else {
        xp.to_f64()
    };
    crate::game_loop::death::add_exp_and_sp(world, caster_oid, amount, 0.0, false);
}

pub(crate) fn pk_count(world: &mut World, target_oid: i32, amount: i32) {
    let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&target_oid)
    else {
        return;
    };
    if p.pk_kills > 0 {
        p.pk_kills = p.pk_kills.saturating_add(amount).max(0);
        crate::game_loop::character::player_info::send_user_info(world, target_oid);
    }
}

pub(crate) fn karma_count(world: &mut World, target_oid: i32, amount: i32, reset: bool) {
    let Some(reputation) = world
        .objects
        .get_component::<data::model::Player>(&target_oid)
        .map(|p| p.reputation)
    else {
        return;
    };
    if reputation >= 0 {
        return;
    }
    let value = if reset {
        0
    } else {
        reputation.saturating_add(amount).min(0)
    };
    crate::game_loop::combat::pvp::set_reputation(world, target_oid, value);
}

pub(crate) fn open_recipe_book(world: &mut World, caster_oid: i32, dwarven: bool) {
    if world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
    {
        crate::game_loop::commerce::crafting::open_book_by_skill(world, caster_oid, dwarven);
    }
}

fn max_momentum(world: &World, player_oid: i32) -> i32 {
    let stat = data::model::stats::Stat::MaxMomentum;
    crate::game_loop::helpers::stat_value(world, player_oid, stat, 0.0).to_i32()
}

fn set_charges(world: &mut World, player_oid: i32, charges: i32) {
    world.comp_edit(player_oid, |p: &mut Player| p.charges = charges);
    arm_charge_decay(world, player_oid, true);
}

fn send_force_level(world: &World, player_oid: i32, new_charge: i32, max: i32) {
    use server_packets::{SmParam, sm_ids};
    let Some(client_id) = helpers::client_for_player(world, player_oid) else {
        return;
    };
    if new_charge == max {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_FORCE_HAS_REACHED_MAXIMUM_CAPACITY,
        );
    } else {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::YOUR_FORCE_HAS_INCREASED_TO_LEVEL_S1,
            &[SmParam::Int(new_charge)],
        );
    }
    helpers::send_etc_status_update(world, player_oid);
}

pub(crate) fn focus_momentum(
    world: &mut World,
    target_oid: i32,
    skill: &Skill,
    amount: i32,
    max_charges: i32,
) {
    let Some(current) = world
        .objects
        .get_component::<data::model::Player>(&target_oid)
        .map(|p| p.charges)
    else {
        return;
    };
    let max = max_charges.min(max_momentum(world, target_oid));
    if current >= max {
        if !skill.is_triggered_skill
            && let Some(client_id) = helpers::client_for_player(world, target_oid)
        {
            helpers::send_sm_bare_to_client(
                world,
                client_id,
                server_packets::sm_ids::YOUR_FORCE_HAS_REACHED_MAXIMUM_CAPACITY,
            );
        }
        return;
    }
    let new_charge = (current + amount).min(max);
    set_charges(world, target_oid, new_charge);
    send_force_level(world, target_oid, new_charge, max);
}

pub(crate) fn focus_max_momentum(world: &mut World, target_oid: i32) {
    use server_packets::{SmParam, sm_ids};
    if !world
        .objects
        .has_component::<data::model::Player>(&target_oid)
    {
        return;
    }
    let count = max_momentum(world, target_oid);
    set_charges(world, target_oid, count);
    if let Some(client_id) = helpers::client_for_player(world, target_oid) {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::YOUR_FORCE_HAS_INCREASED_TO_LEVEL_S1,
            &[SmParam::Int(count)],
        );
        helpers::send_etc_status_update(world, target_oid);
    }
}

pub(crate) fn get_momentum(world: &mut World, target_oid: i32) {
    let Some(current) = world
        .objects
        .get_component::<data::model::Player>(&target_oid)
        .map(|p| p.charges)
    else {
        return;
    };
    let max = max_momentum(world, target_oid);
    let new_charge = (current + 1).min(max);
    set_charges(world, target_oid, new_charge);
    send_force_level(world, target_oid, new_charge, max);
}

pub(crate) fn change_appearance(
    world: &mut World,
    target_oid: i32,
    part: data::model::skill::effects::AppearancePart,
    value: i32,
) {
    use data::model::skill::effects::AppearancePart;
    let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&target_oid)
    else {
        return;
    };
    match part {
        AppearancePart::Face => p.face = value,
        AppearancePart::HairStyle => p.hair_style = value,
        AppearancePart::HairColor => p.hair_color = value,
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target_oid);
}

pub(crate) fn send_system_message_to_clan(world: &mut World, target_oid: i32, message_id: i16) {
    let clan_id = world
        .objects
        .get_component::<data::model::Player>(&target_oid)
        .map(|p| p.clan_id)
        .filter(|id| *id != 0);
    let Some(clan_id) = clan_id else {
        return;
    };
    for member in crate::game_loop::clans::online_members(world, clan_id) {
        helpers::send_sm_bare_to_player(world, member, message_id);
    }
}

pub(crate) fn random_damage_multiplier_of(world: &mut World, oid: i32) -> f64 {
    let r = world
        .objects
        .get_component::<data::model::components::stats::CombatStats>(&oid)
        .map_or(0, |c| c.random_dmg);
    if r <= 0 {
        return 1.0;
    }
    let roll = world.roll(2 * r + 1) - r;
    data::model::formulas::physical::random_damage_multiplier(roll)
}

pub(crate) fn vitality_point_up(world: &mut World, target_oid: i32, value: i32) {
    if !world
        .objects
        .has_component::<data::model::Player>(&target_oid)
    {
        return;
    }
    crate::game_loop::character::vitality::update_vitality_points(
        world, target_oid, value, false, false,
    );
    crate::game_loop::character::player_info::send_user_info(world, target_oid);
}

pub(crate) fn reset_instance_entry(world: &mut World, caster_oid: i32, instance_ids: &[i32]) {
    if !world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
    {
        return;
    }
    for &id in instance_ids {
        crate::game_loop::space::instances::delete_instance_time(world, caster_oid, id);
        let Some(client_id) = helpers::client_for_player(world, caster_oid) else {
            continue;
        };
        let name = world
            .data
            .instance_templates
            .instance_name(id)
            .unwrap_or("null")
            .to_string();
        helpers::send_message(world, client_id, &format!("{name} entry has been reset."));
    }
}
