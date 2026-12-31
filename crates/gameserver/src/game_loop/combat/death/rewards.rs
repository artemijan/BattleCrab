use super::add_exp_and_sp;
use super::award_raid_points;
use super::consume_kill_vitality;
use super::overhit_bonus;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::{send_sm_to_client, send_to_client};
use crate::game_loop::items::ground_items::drop_item_from_npc;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::model::formulas;
use data::model::region::regions_adjacent;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

use network::server_packets::sm_ids::C1_DIED_AND_DROPPED_S3_S2_S;

pub(crate) mod death_drop;
pub(crate) mod drops;
use drops::{auto_loots, chest_drop_template, event_drops, is_herb, roll_drops, roll_spoil_drops};

pub(crate) fn calculate_rewards(world: &mut World, npc_oid: i32, killer_oid: i32) {
    let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
    else {
        return;
    };
    let Some(t) = npc.template(&world.data).cloned() else {
        return;
    };
    let Some(npc_region) = region_cell_of(world, npc_oid) else {
        return;
    };
    let (nx, ny, nz) = {
        let Some(pos) = world.objects.get_component::<Position>(&npc_oid) else {
            return;
        };
        (pos.x, pos.y, pos.z)
    };
    let is_champion = world.cfg.champion.enable
        && world
            .objects
            .get_component::<data::model::npc::Npc>(&npc_oid)
            .is_some_and(|n| n.champion);
    let is_raid = t.is_raid() || crate::game_loop::npc::minions::is_raid_minion(world, npc_oid);
    // The two boss classes never use vitality or the exp bonus; a raid minion
    // keeps the champion rule.
    let use_vitality_rate = match t.type_name.as_str() {
        "RaidBoss" => world.cfg.character.raidboss_use_vitality,
        "GrandBoss" => false,
        _ => world.cfg.champion.uses_vitality_rate(is_champion),
    };

    let reward_range = f64::from(world.cfg.character.alt_party_range);
    // Every damage dealer resolves to the player behind it, so a summon's
    // damage counts for its owner.
    let entries: Vec<(i32, f64)> = {
        let Some(aggro) = world
            .objects
            .get_component::<data::model::npc::AggroList>(&npc_oid)
        else {
            return;
        };
        aggro
            .0
            .iter()
            .map(|(&oid, info)| (oid, info.damage))
            .collect()
    };
    let (shares, total_damage, max_dealer) =
        damage_shares(world, &entries, (nx, ny, nz), reward_range);

    let max_damage = max_dealer.map_or(0.0, |(_, d)| d);
    let top_party_leader = top_party_leader(world, &entries, max_damage);

    let killer_oid = crate::game_loop::combat::pvp::acting_player(world, killer_oid);

    if let Some(earner) = max_dealer.map(|(id, _)| id).or(Some(killer_oid)) {
        award_raid_points(world, npc_oid, earner);
    }
    let looter = top_party_leader
        .or(max_dealer.map(|(id, _)| id))
        .or_else(|| {
            world
                .objects
                .has_component::<Player>(&killer_oid)
                .then_some(killer_oid)
        });
    if let Some(looter) = looter {
        drop_loot(
            world,
            npc_oid,
            &t,
            looter,
            killer_oid,
            top_party_leader,
            is_champion,
            (nx, ny),
        );
    }
    if looter.is_none()
        && world.cfg.custom_misc.fake_player_can_drop_items
        && crate::game_loop::npc::fake_player::is_fake(world, killer_oid)
    {
        let drop_template = chest_drop_template(world, npc_oid, &t);
        let drops = roll_drops(
            world,
            drop_template.as_ref().unwrap_or(&t),
            killer_oid,
            is_champion,
        );
        crate::game_loop::npc::fake_player::drop_loot(world, npc_oid, killer_oid, drops);
    }
    if total_damage <= 0.0 {
        return;
    }
    if world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .is_some_and(|n| !n.must_reward_exp_sp)
        || crate::game_loop::npc::fake_player::is_fake(world, npc_oid)
    {
        return;
    }
    let (rate_xp, skill_point_rate) = (world.cfg.rates.rate_xp, world.cfg.rates.rate_sp);
    let max_level_diff = world.cfg.rates.monster_exp_max_level_difference;
    let champion_exp_sp = if is_champion {
        world.cfg.champion.rewards_exp_sp
    } else {
        1.0
    };
    let mut processed: rustc_hash::FxHashSet<i32> = rustc_hash::FxHashSet::default();
    for &(player_oid, damage) in &shares {
        if processed.contains(&player_oid) {
            continue;
        }
        let party_id = world
            .objects
            .get_component::<data::model::components::social::PartyRef>(&player_oid)
            .map(|r| r.0);
        let Some(party_id) = party_id else {
            let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
                continue;
            };
            let Some(pregion) = region_cell_of(world, player_oid) else {
                continue;
            };
            if !regions_adjacent(npc_region, pregion) {
                continue;
            }
            let player_level = p.level;
            let gap = formulas::progression::exp_sp_level_gap_multiplier(
                player_level,
                t.level,
                max_level_diff,
            );
            let mut exp = (t.exp * rate_xp * damage / total_damage * gap).max(0.0);
            let mut sp = (t.sp * skill_point_rate * damage / total_damage * gap).max(0.0);
            exp *= champion_exp_sp;
            sp *= champion_exp_sp;
            exp += overhit_bonus(world, npc_oid, player_oid, exp);
            let dead = world
                .objects
                .get_component::<Vitals>(&player_oid)
                .is_none_or(|v| v.dead);
            if dead {
                continue;
            }
            if crate::game_loop::admin::premium::has_premium_status(world, player_oid) {
                exp *= world.cfg.premium.rate_xp;
                sp *= world.cfg.premium.rate_sp;
            }
            add_exp_and_sp(world, player_oid, exp, sp, use_vitality_rate);
            // Vitality is charged on the pre-bonus exp.
            if exp > 0.0 && use_vitality_rate {
                consume_kill_vitality(world, player_oid, player_level, &t, exp, is_raid);
                // PA points are not behind `ENABLE_VITALITY`, so they sit
                // outside the vitality call.
                crate::game_loop::character::pc_cafe::give_point(world, player_oid, exp);
            }
            continue;
        };

        let cc_id = crate::game_loop::party::command_channel::cc_id_of_party(world, party_id);
        let members =
            crate::game_loop::party::command_channel::cc_or_party_members(world, party_id);
        let share_of: rustc_hash::FxHashMap<i32, f64> = shares.iter().copied().collect();
        let npc_instance = crate::game_loop::helpers::instance_of(world, npc_oid);
        let mut party_dmg = 0.0;
        let mut rewarded: Vec<(i32, i32)> = Vec::new();
        let mut party_lvl = 0;
        for &m in &members {
            let dead = world
                .objects
                .get_component::<Vitals>(&m)
                .is_none_or(|v| v.dead);
            if dead {
                continue;
            }
            // 3D and strict, unlike the inclusive damage-share range.
            let in_range = world
                .objects
                .get_component::<Position>(&m)
                .is_some_and(|p| {
                    crate::game_loop::space::distance::dist3d_xyz(p.x, p.y, p.z, nx, ny, nz)
                        < reward_range
                });
            // `remove`: a share is pooled once, or a dead damage dealer's party
            // is paid twice.
            if let Some(&share) = share_of.get(&m)
                && processed.insert(m)
                && in_range
            {
                party_dmg += share;
            }
            if !in_range {
                continue;
            }
            let level = world
                .objects
                .get_component::<Player>(&m)
                .map_or(0, |p| p.level);
            party_lvl = party_lvl.max(level);
            if crate::game_loop::helpers::instance_of(world, m) == npc_instance {
                rewarded.push((m, level));
            }
        }
        if let Some(id) = cc_id
            && let Some(cc) = world.command_channels.get(&id)
        {
            party_lvl = cc.level;
        }
        processed.insert(player_oid);
        if party_dmg <= 0.0 || rewarded.is_empty() {
            continue;
        }
        // The party's damage share is applied once, inside
        // `calculate_exp_and_sp`; do not multiply by it again.
        let gap =
            formulas::progression::exp_sp_level_gap_multiplier(party_lvl, t.level, max_level_diff);
        let mut exp = (t.exp * rate_xp * party_dmg / total_damage * gap).max(0.0) * champion_exp_sp;
        let sp =
            (t.sp * skill_point_rate * party_dmg / total_damage * gap).max(0.0) * champion_exp_sp;
        let over_hitter = world
            .objects
            .get_component::<data::model::components::combat::Overhit>(&npc_oid)
            .map(|oh| {
                crate::game_loop::servitor::owner_of(world, oh.attacker).unwrap_or(oh.attacker)
            });
        if let Some(over_hitter) = over_hitter
            && members.contains(&over_hitter)
        {
            exp += overhit_bonus(world, npc_oid, over_hitter, exp);
        }
        crate::game_loop::party::distribute_xp_and_sp(
            world,
            &rewarded,
            party_lvl,
            exp,
            sp,
            &t,
            is_raid,
            use_vitality_rate,
        );
    }
}

fn damage_shares(
    world: &World,
    entries: &[(i32, f64)],
    (nx, ny, nz): (i32, i32, i32),
    reward_range: f64,
) -> (Vec<(i32, f64)>, f64, Option<(i32, f64)>) {
    let mut shares: Vec<(i32, f64)> = Vec::new();
    let mut total_damage = 0.0;
    let mut max_dealer: Option<(i32, f64)> = None;
    for &(dealer_oid, damage) in entries {
        let player_oid = crate::game_loop::combat::pvp::acting_player(world, dealer_oid);
        if !world.objects.has_component::<Player>(&player_oid) {
            continue;
        }
        // Range is measured from the owner, not the pet.
        let Some(ppos) = world.objects.get_component::<Position>(&player_oid) else {
            continue;
        };
        if damage <= 1.0 {
            continue;
        }
        let dist =
            crate::game_loop::space::distance::dist3d_xyz(ppos.x, ppos.y, ppos.z, nx, ny, nz);
        if dist > reward_range {
            continue;
        }
        total_damage += damage;
        if let Some(existing) = shares.iter_mut().find(|(id, _)| *id == player_oid) {
            existing.1 += damage;
        } else {
            shares.push((player_oid, damage));
        }
        let merged = shares
            .iter()
            .find(|(id, _)| *id == player_oid)
            .map_or(damage, |(_, d)| *d);
        if max_dealer.is_none_or(|(_, d)| merged > d) {
            max_dealer = Some((player_oid, merged));
        }
    }
    (shares, total_damage, max_dealer)
}

/// A party's damage counts only its members' own entries, not their summons',
/// with no range test.
fn top_party_leader(world: &World, entries: &[(i32, f64)], max_damage: f64) -> Option<i32> {
    let mut party_damage: Vec<(u32, f64)> = Vec::new();
    for &(dealer_oid, damage) in entries {
        if damage <= 1.0 || !world.objects.has_component::<Player>(&dealer_oid) {
            continue;
        }
        let Some(pid) = world
            .objects
            .get_component::<data::model::components::social::PartyRef>(&dealer_oid)
            .map(|r| r.0)
        else {
            continue;
        };
        match party_damage.iter_mut().find(|(id, _)| *id == pid) {
            Some(entry) => entry.1 += damage,
            None => party_damage.push((pid, damage)),
        }
    }
    let mut most_damage_party: Option<(u32, f64)> = None;
    for &(pid, damage) in &party_damage {
        if most_damage_party.is_none_or(|(_, d)| damage > d) {
            most_damage_party = Some((pid, damage));
        }
    }
    most_damage_party
        .filter(|&(_, damage)| damage > max_damage)
        .and_then(|(pid, _)| {
            world
                .parties
                .get(&pid)
                .map(data::model::party::Party::leader)
        })
}

fn drop_loot(
    world: &mut World,
    npc_oid: i32,
    t: &data::npc_data::NpcTemplate,
    looter: i32,
    killer_oid: i32,
    top_party_leader: Option<i32>,
    is_champion: bool,
    (nx, ny): (i32, i32),
) {
    crate::game_loop::items::cursed_weapon::on_monster_killed(world, npc_oid, looter);
    let spoiled = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .is_some_and(|n| n.spoiler_object_id != 0 && !n.plundered);
    if spoiled {
        let sweep = roll_spoil_drops(world, t, looter);
        if let Some(npc) = world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&npc_oid)
        {
            npc.sweep_items = if sweep.is_empty() { None } else { Some(sweep) };
        }
    }

    // A chest killed without being unlocked drops from another NPC id's list.
    let drop_template = chest_drop_template(world, npc_oid, t);
    let mut drops = roll_drops(
        world,
        drop_template.as_ref().unwrap_or(t),
        looter,
        is_champion,
    );
    let death_drop_count = drops.len();
    // Event drops go to the killer (or top party leader), not the top damage
    // dealer.
    let event_looter = top_party_leader.unwrap_or(killer_oid);
    drops.extend(event_drops(world, t, event_looter));
    let is_raid = crate::game_loop::npc::bosses::raid_curse::gives_raid_curse(world, npc_oid);
    let announces = t.is_raid();
    for (index, (item_id, count)) in drops.into_iter().enumerate() {
        let looter = if index >= death_drop_count {
            event_looter
        } else {
            looter
        };
        let party_id = world
            .objects
            .get_component::<data::model::components::social::PartyRef>(&looter)
            .map(|r| r.0);
        // A flying mob's drops never touch the ground. Event drops follow plain
        // `AutoLoot`, even for raids and herbs.
        let auto = if index >= death_drop_count {
            let cfg = &world.cfg.character;
            cfg.auto_loot_item_ids.contains(&item_id) || cfg.auto_loot
        } else {
            auto_loots(world, item_id, is_raid)
        };
        if t.flying || auto {
            match party_id {
                Some(pid) if !is_herb(world, item_id) => crate::game_loop::party::distribute_item(
                    world,
                    pid,
                    looter,
                    item_id,
                    count,
                    (nx, ny),
                ),
                _ => give_item(world, looter, item_id, count),
            }
        } else {
            drop_item_from_npc(world, npc_oid, item_id, count, looter);
        }
        if announces && index < death_drop_count {
            let sm = server_packets::system_message_with(
                C1_DIED_AND_DROPPED_S3_S2_S,
                &[
                    SmParam::Text(t.name.clone()),
                    SmParam::ItemName(item_id),
                    SmParam::Long(count),
                ],
            );
            crate::game_loop::net::broadcast::broadcast_from(world, npc_oid, &sm);
        }
    }
}

/// With `AutoLoot` off the listed ids still come here; [`auto_loots`] is the
/// caller's test.
pub(crate) fn give_item(world: &mut World, player_oid: i32, item_id: i32, count: i64) {
    let Some(changes) = inventory::add_inventory_item_changes(world, player_oid, item_id, count)
    else {
        tracing::warn!("give_item: object-id pool exhausted, dropping loot {item_id}×{count}");
        return;
    };

    let Some(client_id) = client_for_player(world, player_oid) else {
        return;
    };
    if item_id == ADENA_ID {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_OBTAINED_S1_ADENA,
            &[SmParam::Long(count)],
        );
    } else {
        send_to_client(
            world,
            client_id,
            server_packets::obtained_item_sm(item_id, count),
        );
    }
    inventory::send_inventory_update(world, player_oid, &changes);
}
