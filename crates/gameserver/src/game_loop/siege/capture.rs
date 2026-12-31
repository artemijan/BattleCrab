use super::mercenaries;
use super::owner_clan_id_opt;
use super::spawn_castle_doors;
use super::update_player_siege_state_flags;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::siege::SiegeClanType;
use db::DbCommand;
pub(super) fn increase_blood_alliance(world: &mut World, clan_id: i32) {
    let reward = world.data.siege_settings.blood_alliance_reward;
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    clan.blood_alliance_count += reward;
    let count = clan.blood_alliance_count;
    let _ = world
        .db
        .send(DbCommand::UpdateClanBloodAlliance { clan_id, count });
}

pub(super) fn reset_castle_ticket_count(world: &mut World, castle_id: i32) {
    let Some(castle) = world.castle_mut(castle_id) else {
        return;
    };
    if castle.ticket_buy_count == 0 {
        return;
    }
    castle.ticket_buy_count = 0;
    let _ = world.db.send(DbCommand::UpdateCastleTicketCount {
        castle_id,
        count: 0,
    });
}

const HERO_ACTION_CASTLE_TAKEN: i32 = 3;

pub(super) fn record_castle_taken_for_nobles(world: &mut World, clan_id: i32, castle_id: i32) {
    let nobles: Vec<i32> = crate::game_loop::clans::online_members(world, clan_id)
        .into_iter()
        .filter(|oid| world.comp_is::<Player>(*oid, |p| p.is_noble))
        .collect();
    for char_id in nobles {
        crate::game_loop::olympiad::record_hero_diary(
            world,
            char_id,
            HERO_ACTION_CASTLE_TAKEN,
            castle_id,
        );
    }
}

pub(crate) fn set_show_npc_crest(world: &mut World, castle_id: i32, show: bool) {
    if let Some(c) = world.castle_mut(castle_id)
        && c.show_npc_crest != show
    {
        c.show_npc_crest = show;
        let _ = world
            .db
            .send(DbCommand::UpdateCastleShowNpcCrest { castle_id, show });
    }
}

pub(crate) fn capture(world: &mut World, castle_id: i32, new_clan_id: i32) {
    if !world.sieges.get(&castle_id).is_some_and(|s| s.in_progress) {
        return;
    }
    set_castle_owner(world, castle_id, new_clan_id);
}

pub(crate) fn set_castle_owner(world: &mut World, castle_id: i32, new_clan_id: i32) {
    let old_owner = owner_clan_id_opt(world, castle_id).filter(|&old| old != new_clan_id);
    if let Some(old) = old_owner {
        super::treasury::remove_circlets_from_clan(world, old, castle_id);
        crate::game_loop::clans::dismount_leader_wyvern(world, old);
        if let Some(c) = world.clans.get_mut(&old) {
            c.castle_id = 0;
        }
        let _ = world.db.send(DbCommand::UpdateClanCastle {
            clan_id: old,
            castle_id: 0,
        });
        crate::game_loop::clans::set_residential_skills_of_clan(world, old, castle_id, false);
    }
    if let Some(c) = world.clans.get_mut(&new_clan_id) {
        c.castle_id = castle_id;
    }
    let _ = world.db.send(DbCommand::UpdateClanCastle {
        clan_id: new_clan_id,
        castle_id,
    });
    crate::game_loop::clans::broadcast_pledge_info(world, new_clan_id);
    crate::game_loop::clans::broadcast_to_clan(
        world,
        new_clan_id,
        &network::server_packets::play_music("Siege_Victory"),
    );
    set_show_npc_crest(world, castle_id, false);
    let fort_id = crate::game_loop::fort::fort_of(world, new_clan_id);
    if fort_id != 0 {
        crate::game_loop::fort::remove_owner(world, fort_id);
    }

    if world.sieges.get(&castle_id).is_some_and(|s| s.in_progress) {
        mid_victory(world, castle_id, new_clan_id);
    }

    crate::game_loop::clans::set_residential_skills_of_clan(world, new_clan_id, castle_id, true);
}

pub(crate) fn remove_castle_owner(world: &mut World, castle_id: i32, clan_id: i32) {
    super::treasury::remove_circlets_from_clan(world, clan_id, castle_id);
    crate::game_loop::clans::set_residential_skills_of_clan(world, clan_id, castle_id, false);
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.castle_id = 0;
    }
    crate::game_loop::clans::broadcast_pledge_info(world, clan_id);
    crate::game_loop::siege::side::set_side(
        world,
        castle_id,
        data::model::castle::CastleSide::Neutral,
    );
    let _ = world.db.send(DbCommand::UpdateClanCastle {
        clan_id,
        castle_id: 0,
    });
    crate::game_loop::manor::reset_manor_data(world, castle_id);
    let functions: Vec<i32> = world
        .castle_functions
        .keys()
        .filter(|(cid, _)| *cid == castle_id)
        .map(|&(_, func_type)| func_type)
        .collect();
    for func_type in functions {
        super::treasury::remove_castle_function(world, castle_id, func_type);
    }
}

fn mid_victory(world: &mut World, castle_id: i32, new_owner: i32) {
    mercenaries::clear_castle(world, castle_id);

    let Some((no_defenders, attackers)) = world.sieges.get(&castle_id).map(|s| {
        let attackers: Vec<i32> = s
            .clans
            .iter()
            .filter(|c| c.kind == SiegeClanType::Attacker)
            .map(|c| c.clan_id)
            .collect();
        (s.defender_count() == 0, attackers)
    }) else {
        return;
    };
    let ally_of = |world: &World, clan_id: i32| world.clans.get(&clan_id).map_or(0, |c| c.ally_id);
    let ally = ally_of(world, new_owner);
    let alone = attackers.len() == 1;
    let all_allied = ally != 0 && attackers.iter().all(|&c| ally_of(world, c) == ally);
    if no_defenders && (alone || all_allied) {
        promote_to_owner(world, castle_id, new_owner);
        super::end_siege(world, castle_id);
        return;
    }

    // The reshuffled roles are in memory only; the whole roster is dropped at
    // the siege's end.
    let allies: Vec<i32> = if ally != 0 {
        attackers
            .iter()
            .copied()
            .filter(|&c| c != new_owner && ally_of(world, c) == ally)
            .collect()
    } else {
        Vec::new()
    };
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        for sc in &mut siege.clans {
            if matches!(sc.kind, SiegeClanType::Owner | SiegeClanType::Defender) {
                sc.kind = SiegeClanType::Attacker;
            }
        }
    }
    promote_to_owner(world, castle_id, new_owner);
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        for sc in &mut siege.clans {
            if allies.contains(&sc.clan_id) {
                sc.kind = SiegeClanType::Defender;
            }
        }
    }

    if let Some(c) = world.castle_mut(castle_id) {
        c.first_mid_victory = true;
    }
    let on_field: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| super::doors::on_battlefield(world, oid, castle_id))
        .filter(|&oid| !super::doors::exempt_from_siege_teleport(world, oid))
        .collect();
    let (participants, spectators): (Vec<i32>, Vec<i32>) = on_field
        .into_iter()
        .partition(|&oid| crate::game_loop::combat::pvp::is_in_siege(world, oid));
    let attackers_in_zone: Vec<i32> = participants
        .into_iter()
        .filter(|&oid| {
            let clan_id = crate::game_loop::clans::clan_of_or_zero(world, oid);
            world
                .sieges
                .get(&castle_id)
                .is_some_and(|s| s.is_attacker(clan_id))
        })
        .collect();
    for oid in attackers_in_zone {
        crate::game_loop::death::teleport_to_siege_flag(world, oid);
    }
    teleport_all_to_town(world, spectators);

    // Run after the reshuffle, so the captor loses its own base camp.
    remove_flags_of_defenders(world, castle_id);

    super::treasury::remove_upgrade(world, castle_id);

    spawn_castle_doors(world, castle_id, true);

    super::battlefield::remove_towers(world, castle_id);
    super::battlefield::unspawn_siege_guards(world, castle_id);
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.control_tower_count = 0;
    }
    super::battlefield::spawn_towers(world, castle_id);

    update_player_siege_state_flags(world, castle_id, false);
}

fn promote_to_owner(world: &mut World, castle_id: i32, clan_id: i32) {
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        match siege.clans.iter_mut().find(|c| c.clan_id == clan_id) {
            Some(sc) => sc.kind = SiegeClanType::Owner,
            None => siege.add_clan(clan_id, SiegeClanType::Owner),
        }
    }
}

fn remove_flags_of_defenders(world: &mut World, castle_id: i32) {
    let doomed: Vec<(i32, i32)> = match world.sieges.get(&castle_id) {
        Some(siege) => siege
            .flags
            .iter()
            .filter(|(clan_id, _)| siege.is_defender(*clan_id))
            .copied()
            .collect(),
        None => Vec::new(),
    };
    for (clan_id, flag_oid) in doomed {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, flag_oid);
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege
                .flags
                .retain(|(owner, oid)| !(*owner == clan_id && *oid == flag_oid));
        }
    }
}

/// Teleporting out of a live siege zone flags the player.
pub(super) fn teleport_all_to_town(world: &mut World, targets: Vec<i32>) {
    for oid in targets {
        crate::game_loop::death::teleport_to_town(world, oid, 0);
        crate::game_loop::space::zones::refresh_siege_zone_flag(world, oid);
    }
}
