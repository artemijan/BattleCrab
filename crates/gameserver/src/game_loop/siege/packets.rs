use super::RegisterOutcome;
use super::approve_defender;
use super::broadcast_sm;
use super::can_pick_siege_time;
use super::effective_siege_millis;
use super::is_registration_over;
use super::owner_clan_id_opt;
use super::register;
use super::remove_registration;
use crate::game_loop::clans;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers::player_and_ints;
use crate::game_loop::helpers::send_sm_bare_to_client as send_sm_to;
use crate::game_loop::helpers::send_sm_to_client;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::siege::SiegeClanType;
use db::DbCommand;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
fn outcome_sm(outcome: RegisterOutcome) -> Option<i16> {
    use RegisterOutcome::{
        AllianceWithOwner, AlreadyRegistered, AlreadyRegisteredSameDay, Approved, AttackerSideFull,
        ClanTooLow, DefenderSideFull, DefendingNpcCastle, OwnerAutoRegistered, OwnsAnotherCastle,
        RegistrationOver, SiegeInProgress,
    };
    match outcome {
        ClanTooLow => Some(sm_ids::ONLY_CLANS_OF_LEVEL_5_OR_ABOVE_MAY_REGISTER_FOR_A_CASTLE_SIEGE),
        OwnerAutoRegistered => {
            Some(sm_ids::CASTLE_OWNING_CLANS_ARE_AUTOMATICALLY_REGISTERED_ON_THE_DEFENDING_SIDE)
        }
        AlreadyRegistered => Some(sm_ids::YOU_HAVE_ALREADY_REQUESTED_A_CASTLE_SIEGE),
        OwnsAnotherCastle => {
            Some(sm_ids::A_CLAN_THAT_OWNS_A_CASTLE_CANNOT_PARTICIPATE_IN_ANOTHER_SIEGE)
        }
        AttackerSideFull => {
            Some(sm_ids::NO_MORE_REGISTRATIONS_MAY_BE_ACCEPTED_FOR_THE_ATTACKER_SIDE)
        }
        DefenderSideFull => {
            Some(sm_ids::NO_MORE_REGISTRATIONS_MAY_BE_ACCEPTED_FOR_THE_DEFENDER_SIDE)
        }
        SiegeInProgress => Some(sm_ids::THIS_IS_NOT_THE_TIME_FOR_SIEGE_REGISTRATION_AND_SO_REGISTRATION_AND_CANCELLATION_CANNOT_BE_DONE),
        AllianceWithOwner => Some(
            sm_ids::YOU_CANNOT_REGISTER_AS_AN_ATTACKER_BECAUSE_YOU_ARE_IN_AN_ALLIANCE_WITH_THE_CASTLE_OWNING_CLAN,
        ),
        AlreadyRegisteredSameDay => Some(
            sm_ids::YOUR_APPLICATION_HAS_BEEN_DENIED_BECAUSE_YOU_HAVE_ALREADY_SUBMITTED_A_REQUEST_FOR_ANOTHER_CASTLE_SIEGE,
        ),
        RegistrationOver | DefendingNpcCastle | Approved => None,
    }
}

fn send_register_outcome(world: &World, client_id: u32, castle_id: i32, outcome: RegisterOutcome) {
    use RegisterOutcome::{DefendingNpcCastle, RegistrationOver};
    match outcome {
        RegistrationOver => {
            send_to_client(
                world,
                client_id,
                server_packets::system_message_with(
                    sm_ids::THE_DEADLINE_TO_REGISTER_FOR_THE_SIEGE_OF_S1_HAS_PASSED,
                    &[SmParam::CastleName(castle_id)],
                ),
            );
        }
        DefendingNpcCastle => {
            let name = world
                .castles
                .iter()
                .find(|c| c.id == castle_id)
                .map_or_default(|c| c.name.clone());
            send_sm_to_client(
                world,
                client_id,
                sm_ids::S1_2,
                &[SmParam::Text(format!(
                    "You cannot register as a defender because {name} is owned by NPC."
                ))],
            );
        }
        other => {
            if let Some(sm) = outcome_sm(other) {
                send_sm_to(world, client_id, sm);
            }
        }
    }
}

pub(crate) fn handle_request_join_siege(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, [castle_id, is_attacker, is_joining])) =
        player_and_ints(world, client_id, body)
    else {
        return;
    };

    // The privilege check comes first, so a clanless player is refused with the
    // message.
    let (clan_id, privs) = clans::clan_and_privs(world, player).unwrap_or((0, 0));
    let authorized = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.has_privilege(player, privs, data::model::clan::CS_MANAGE_SIEGE));
    if !authorized {
        send_sm_to(world, client_id, sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT);
        return;
    }
    if !world.castles.iter().any(|c| c.id == castle_id) {
        return;
    }

    let now = commons::util::now_millis();
    if is_joining == 1 {
        let grace = world
            .clans
            .get(&clan_id)
            .map_or(0, |c| c.dissolving_expiry_time);
        if now < grace {
            send_sm_to(
                world,
                client_id,
                sm_ids::YOUR_CLAN_MAY_NOT_REGISTER_TO_PARTICIPATE_IN_A_SIEGE_WHILE_UNDER_A_GRACE_PERIOD_OF_THE_CLAN_S_DISSOLUTION,
            );
            return;
        }
        let outcome = register(world, castle_id, clan_id, is_attacker == 1, now);
        send_register_outcome(world, client_id, castle_id, outcome);
    } else {
        remove_registration(world, castle_id, clan_id);
    }

    send_siege_info(world, client_id, castle_id, clan_id, player, now);
}

pub(crate) fn list_register_clan(world: &World, client_id: u32, player: i32, castle_id: i32) {
    let clan_id = clan_of_or_zero(world, player);
    send_siege_info(
        world,
        client_id,
        castle_id,
        clan_id,
        player,
        commons::util::now_millis(),
    );
}

pub(crate) fn send_siege_info(
    world: &World,
    client_id: u32,
    castle_id: i32,
    my_clan_id: i32,
    player: i32,
    now_millis: i64,
) {
    let owner_id = owner_clan_id_opt(world, castle_id).unwrap_or(0);
    let owner = world.clans.get(&owner_id);
    let owner_name = owner.map_or("", |c| c.name.as_str());
    let owner_leader_id = owner.map_or(0, |c| c.leader_id);
    let owner_leader = owner
        .and_then(|c| c.members.iter().find(|m| m.char_id == owner_leader_id))
        .map_or("", |m| m.name.as_str());
    let owner_ally_id = owner.map_or(0, |c| c.ally_id);
    let owner_ally_name = owner.map_or("", |c| c.ally_name.as_str());

    let can_set_time = owner_id != 0 && owner_id == my_clan_id && owner_leader_id == player;

    let siege_date = effective_siege_millis(world, castle_id, now_millis);
    let hour_options: Vec<i32> = if can_set_time && can_pick_siege_time(world, castle_id) {
        siege_hour_options(world, siege_date)
            .into_iter()
            .map(|at| (at / 1000).to_i32())
            .collect()
    } else {
        Vec::new()
    };
    let siege_date_secs = (siege_date / 1000).to_i32();

    let pkt = server_packets::siege_info(
        castle_id,
        can_set_time,
        owner_id,
        owner_name,
        owner_leader,
        owner_ally_id,
        owner_ally_name,
        (now_millis / 1000).to_i32(),
        siege_date_secs,
        &hour_options,
    );
    send_to_client(world, client_id, pkt);
}

fn siege_clan_kind(world: &World, castle_id: i32, clan_id: i32) -> Option<SiegeClanType> {
    world
        .sieges
        .get(&castle_id)?
        .clans
        .iter()
        .find(|c| c.clan_id == clan_id)
        .map(|c| c.kind)
}

pub(crate) fn handle_request_confirm_siege_waiting_list(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    let Some((player, [castle_id, clan_id, approved])) = player_and_ints(world, client_id, body)
    else {
        return;
    };

    let Some(my_clan) = clans::clan_of(world, player) else {
        return;
    };
    if !world.castles.iter().any(|c| c.id == castle_id) {
        return;
    }
    let owner = owner_clan_id_opt(world, castle_id);
    let is_leader = world
        .clans
        .get(&my_clan)
        .is_some_and(|c| c.leader_id == player);
    if owner != Some(my_clan) || !is_leader {
        return;
    }
    if !world.clans.contains_key(&clan_id) {
        return;
    }

    let now = commons::util::now_millis();
    if !is_registration_over(world, castle_id, now) {
        let kind = siege_clan_kind(world, castle_id, clan_id);
        if approved == 1 {
            if kind == Some(SiegeClanType::DefenderPending) {
                approve_defender(world, castle_id, clan_id);
            } else {
                return;
            }
        } else if matches!(
            kind,
            Some(SiegeClanType::DefenderPending | SiegeClanType::Defender)
        ) {
            remove_registration(world, castle_id, clan_id);
        }
    }

    send_defender_list(world, client_id, castle_id);
}

fn siege_hour_options(world: &World, siege_date: i64) -> Vec<i64> {
    use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR};
    let day = siege_date.div_euclid(MILLIS_PER_DAY) * MILLIS_PER_DAY;
    world
        .cfg
        .feature
        .siege_hour_list
        .iter()
        .map(|&h| day + i64::from(h) * MILLIS_PER_HOUR)
        .collect()
}

pub(crate) fn handle_request_set_castle_siege_time(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, [castle_id, time_secs])) = player_and_ints(world, client_id, body) else {
        return;
    };
    let chosen_millis = i64::from(time_secs) * 1000;

    if !world.castles.iter().any(|c| c.id == castle_id) {
        return;
    }
    let owner_id = owner_clan_id_opt(world, castle_id).unwrap_or(0);
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    let clan_id = p.clan_id;
    let is_leader = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.leader_id == player);
    if (owner_id != 0 && owner_id != clan_id) || !is_leader {
        return;
    }
    if !can_pick_siege_time(world, castle_id) {
        return;
    }

    // Only the listed hours are accepted, on the day of the stored siege date.
    let now = commons::util::now_millis();
    let siege_date = effective_siege_millis(world, castle_id, now);
    if !siege_hour_options(world, siege_date).contains(&chosen_millis) {
        return;
    }

    if let Some(c) = world.castle_mut(castle_id) {
        c.siege_date = chosen_millis;
        c.time_registration_over = true;
    }
    let _ = world.db.send(DbCommand::UpdateCastleSiegeTime {
        castle_id,
        siege_date: chosen_millis,
        time_registration_over: true,
        siege_time_registration_end: None,
    });

    broadcast_sm(
        world,
        sm_ids::S1_HAS_ANNOUNCED_THE_NEXT_CASTLE_SIEGE_TIME,
        castle_id,
    );
    send_siege_info(world, client_id, castle_id, clan_id, player, now);
}

fn send_defender_list(world: &World, client_id: u32, castle_id: i32) {
    let owner_id = owner_clan_id_opt(world, castle_id).unwrap_or(0);
    let mut entries: Vec<server_packets::DefenderEntry> = Vec::new();

    if owner_id != 0
        && let Some(e) = defender_entry(world, owner_id, 1)
    {
        entries.push(e);
    }
    if let Some(siege) = world.sieges.get(&castle_id) {
        for &(kind, type_value) in &[
            (SiegeClanType::Defender, 3),
            (SiegeClanType::DefenderPending, 2),
        ] {
            for c in siege.clans.iter().filter(|c| c.kind == kind) {
                if c.clan_id == owner_id {
                    continue;
                }
                if let Some(e) = defender_entry(world, c.clan_id, type_value) {
                    entries.push(e);
                }
            }
        }
    }

    let pkt = server_packets::siege_defender_list(castle_id, &entries);
    send_to_client(world, client_id, pkt);
}

fn requested_castle(world: &World, body: &[u8]) -> Option<i32> {
    let castle_id = commons::network::PacketReader::new(body).read_i32()?;
    world
        .castles
        .iter()
        .any(|c| c.id == castle_id)
        .then_some(castle_id)
}

pub(crate) fn handle_request_siege_attacker_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(castle_id) = requested_castle(world, body) else {
        return;
    };
    let mut entries: Vec<server_packets::AttackerEntry> = Vec::new();
    if let Some(siege) = world.sieges.get(&castle_id) {
        for c in siege
            .clans
            .iter()
            .filter(|c| c.kind == SiegeClanType::Attacker)
        {
            if let Some(e) = attacker_entry(world, c.clan_id) {
                entries.push(e);
            }
        }
    }
    let pkt = server_packets::siege_attacker_list(castle_id, &entries);
    send_to_client(world, client_id, pkt);
}

pub(crate) fn handle_request_siege_defender_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(castle_id) = requested_castle(world, body) else {
        return;
    };
    send_defender_list(world, client_id, castle_id);
}

fn attacker_entry(world: &World, clan_id: i32) -> Option<server_packets::AttackerEntry> {
    let clan = world.clans.get(&clan_id)?;
    Some(server_packets::AttackerEntry {
        clan_id,
        name: clan.name.clone(),
        leader_name: clan.leader_name().to_string(),
        crest_id: clan.crest_id,
        ally_id: clan.ally_id,
        ally_name: clan.ally_name.clone(),
        ally_crest_id: clan.ally_crest_id,
    })
}

fn defender_entry(
    world: &World,
    clan_id: i32,
    type_value: i32,
) -> Option<server_packets::DefenderEntry> {
    let clan = world.clans.get(&clan_id)?;
    let ally_leader_name = if clan.ally_id != 0 {
        world
            .clans
            .get(&clan.ally_id)
            .map_or_default(|a| a.leader_name().to_string())
    } else {
        String::new()
    };
    Some(server_packets::DefenderEntry {
        clan_id,
        name: clan.name.clone(),
        leader_name: clan.leader_name().to_string(),
        crest_id: clan.crest_id,
        type_value,
        ally_id: clan.ally_id,
        ally_name: clan.ally_name.clone(),
        ally_leader_name,
        ally_crest_id: clan.ally_crest_id,
    })
}
