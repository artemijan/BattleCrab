use super::ally_clan_ids;
use super::clan_membership;
use super::clan_skills::sync_members;
use super::online_members;
use super::refuse_if_unauthorized;
use crate::game_loop::helpers::send_sm_to_player as send_sm_with;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{player_and_fields, player_and_ints, player_fields_and_rest};
use crate::game_loop::world::World;
use commons::network::PacketReader;
use commons::number::ToNumber;
use commons::util::now_millis;
use data::model::Player;
use data::model::clan;
use db::DbCommand;
use network::server_packets;
use network::server_packets::sm_ids;

fn create_crest(world: &mut World, data: &[u8], kind: i32) -> i32 {
    let id = world.next_crest_id;
    world.next_crest_id += 1;
    world.crests.insert(
        id,
        clan::Crest {
            id,
            data: data.to_vec(),
            kind,
        },
    );
    let _ = world.db.send(DbCommand::InsertCrest {
        id,
        data: data.to_vec(),
        kind,
    });
    id
}

/// Crests no clan uses are deleted, except the newest id, which is never
/// reused.
pub(crate) fn load_crests(world: &mut World, crests: Vec<clan::Crest>) {
    let in_use: rustc_hash::FxHashSet<i32> = world
        .clans
        .values()
        .flat_map(|c| [c.crest_id, c.crest_large_id, c.ally_crest_id])
        .filter(|&id| id != 0)
        .collect();
    world.crests.clear();
    world.next_crest_id = crests.iter().map(|c| c.id + 1).max().unwrap_or(1).max(1);
    for crest in crests {
        if !in_use.contains(&crest.id) && crest.id != world.next_crest_id - 1 {
            remove_crest(world, crest.id);
            continue;
        }
        if !(clan::CREST_TYPE_PLEDGE..=clan::CREST_TYPE_ALLY).contains(&crest.kind) {
            tracing::warn!("Unknown crest type found in database. Type:{}", crest.kind);
            continue;
        }
        world.crests.insert(crest.id, crest);
    }
    let mut clan_ids: Vec<i32> = world.clans.keys().copied().collect();
    clan_ids.sort_unstable();
    for clan_id in clan_ids {
        let Some(c) = world.clans.get(&clan_id) else {
            continue;
        };
        let (small, large, ally) = (c.crest_id, c.crest_large_id, c.ally_crest_id);
        let missing = |id: i32| id != 0 && !world.crests.contains_key(&id);
        let (small, large, ally) = (missing(small), missing(large), missing(ally));
        if let Some(c) = world.clans.get_mut(&clan_id) {
            if small {
                c.crest_id = 0;
            }
            if large {
                c.crest_large_id = 0;
            }
            if ally {
                c.ally_crest_id = 0;
            }
        }
        if small {
            let _ = world.db.send(DbCommand::UpdateClanCrest {
                clan_id,
                crest_id: 0,
            });
        }
        if large {
            let _ = world.db.send(DbCommand::UpdateClanCrestLarge {
                clan_id,
                crest_large_id: 0,
            });
        }
        if ally {
            let _ = world.db.send(DbCommand::UpdateClanAllyCrestSelf {
                clan_id,
                ally_crest_id: 0,
            });
        }
    }
}

/// Never delete or reuse the most recently allocated id, or a stale client
/// cache shows the wrong image for a new crest.
pub(super) fn remove_crest(world: &mut World, crest_id: i32) {
    world.crests.remove(&crest_id);
    if crest_id == world.next_crest_id - 1 {
        return;
    }
    let _ = world.db.send(DbCommand::DeleteCrest { id: crest_id });
}

fn refresh_clan_crest_on_members(world: &mut World, clan_id: i32) {
    sync_members(world, clan_id, |player, clan| {
        player.clan_crest_id = clan.crest_id;
        player.clan_crest_large_id = clan.crest_large_id;
    });
}

/// A negative length is `None` and the packet is dropped; it must not read as
/// an empty crest, which means delete.
fn read_crest_data(r: &mut PacketReader, length: i32) -> Option<Vec<u8>> {
    match length {
        ..0 => None,
        0 => Some(Vec::new()),
        _ => r.read_bytes(length.to_usize()).map(<[u8]>::to_vec),
    }
}

fn crest_and_clan(
    world: &World,
    player: i32,
    r: &mut PacketReader,
    length: i32,
) -> Option<(Vec<u8>, i32)> {
    let data = read_crest_data(r, length)?;
    let (clan_id, ..) = clan_membership(world, player)?;
    Some((data, clan_id))
}

fn may_edit_crest(world: &mut World, player: i32, clan_id: i32) -> bool {
    let Some(clan) = world.clans.get(&clan_id) else {
        return false;
    };
    if clan.dissolving_expiry_time > now_millis() {
        send_sm_with(
            world,
            player,
            sm_ids::AS_YOU_ARE_CURRENTLY_SCHEDULE_FOR_CLAN_DISSOLUTION_YOU_CANNOT_REGISTER_OR_DELETE_A_CLAN_CREST,
            &[],
        );
        return false;
    }
    !refuse_if_unauthorized(world, player, clan::CL_REGISTER_CREST)
}

pub(crate) fn handle_request_set_pledge_crest(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, length, mut r)) = player_fields_and_rest::<i32>(world, client_id, body)
    else {
        return;
    };
    if length > 256 {
        send_sm_with(
            world,
            player,
            sm_ids::THE_SIZE_OF_THE_IMAGE_FILE_IS_INAPPROPRIATE_PLEASE_ADJUST_TO_16X12_PIXELS,
            &[],
        );
        return;
    }
    let Some((data, clan_id)) = crest_and_clan(world, player, &mut r, length) else {
        return;
    };
    if !may_edit_crest(world, player, clan_id) {
        return;
    }
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if data.is_empty() {
        if clan.crest_id != 0 {
            let old = clan.crest_id;
            remove_crest(world, old);
            if let Some(c) = world.clans.get_mut(&clan_id) {
                c.crest_id = 0;
            }
            let _ = world.db.send(DbCommand::UpdateClanCrest {
                clan_id,
                crest_id: 0,
            });
            refresh_clan_crest_on_members(world, clan_id);
            send_sm_with(world, player, sm_ids::THE_CLAN_MARK_HAS_BEEN_DELETED, &[]);
        }
        return;
    }
    if clan.level < 3 {
        send_sm_with(
            world,
            player,
            sm_ids::A_CLAN_CREST_CAN_ONLY_BE_REGISTERED_WHEN_THE_CLAN_S_SKILL_LEVEL_IS_3_OR_ABOVE,
            &[],
        );
        return;
    }
    let old = clan.crest_id;
    let crest_id = create_crest(world, &data, clan::CREST_TYPE_PLEDGE);
    if old != 0 {
        remove_crest(world, old);
    }
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.crest_id = crest_id;
    }
    let _ = world
        .db
        .send(DbCommand::UpdateClanCrest { clan_id, crest_id });
    refresh_clan_crest_on_members(world, clan_id);
    send_sm_with(
        world,
        player,
        sm_ids::THE_CREST_WAS_SUCCESSFULLY_REGISTERED,
        &[],
    );
}

pub(crate) fn handle_request_pledge_crest(world: &World, client_id: u32, body: &[u8]) {
    answer_crest_query(world, client_id, body, server_packets::pledge_crest);
}

fn answer_crest_query(
    world: &World,
    client_id: u32,
    body: &[u8],
    build: fn(i32, i32, Option<&[u8]>) -> Vec<u8>,
) {
    let Some((_, crest_id)) = player_and_fields::<i32>(world, client_id, body) else {
        return;
    };
    let data = world.crests.get(&crest_id).map(|c| c.data.as_slice());
    send_to_client(world, client_id, build(world.server_id(), crest_id, data));
}

pub(crate) fn handle_request_ex_set_pledge_crest_large(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((player, length, mut r)) = player_fields_and_rest::<i32>(world, client_id, ex_body)
    else {
        return;
    };
    if length > 2176 {
        return;
    }
    let Some((data, clan_id)) = crest_and_clan(world, player, &mut r, length) else {
        return;
    };
    if !(0..=2176).contains(&length) {
        send_sm_with(
            world,
            player,
            sm_ids::THE_SIZE_OF_THE_UPLOADED_SYMBOL_DOES_NOT_MEET_THE_STANDARD_REQUIREMENTS,
            &[],
        );
        return;
    }
    if !may_edit_crest(world, player, clan_id) {
        return;
    }
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let old = clan.crest_large_id;
    if data.is_empty() {
        if clan.crest_large_id != 0 {
            let old = clan.crest_large_id;
            remove_crest(world, old);
            if let Some(c) = world.clans.get_mut(&clan_id) {
                c.crest_large_id = 0;
            }
            let _ = world.db.send(DbCommand::UpdateClanCrestLarge {
                clan_id,
                crest_large_id: 0,
            });
            for oid in online_members(world, clan_id) {
                crate::game_loop::character::player_info::broadcast_user_info(world, oid);
            }
            send_sm_with(world, player, sm_ids::THE_CLAN_MARK_HAS_BEEN_DELETED, &[]);
        }
        return;
    }
    if clan.level < 3 {
        send_sm_with(
            world,
            player,
            sm_ids::A_CLAN_CREST_CAN_ONLY_BE_REGISTERED_WHEN_THE_CLAN_S_SKILL_LEVEL_IS_3_OR_ABOVE,
            &[],
        );
        return;
    }
    let crest_id = create_crest(world, &data, clan::CREST_TYPE_PLEDGE_LARGE);
    if old != 0 {
        remove_crest(world, old);
    }
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.crest_large_id = crest_id;
    }
    let _ = world.db.send(DbCommand::UpdateClanCrestLarge {
        clan_id,
        crest_large_id: crest_id,
    });
    for oid in online_members(world, clan_id) {
        crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    }
    send_sm_with(
        world,
        player,
        sm_ids::THE_CLAN_MARK_WAS_SUCCESSFULLY_REGISTERED_THE_SYMBOL_WILL_APPEAR_ON_THE_CLAN_FLAG_AND_THE_INSIGNIA_IS_ONLY_DISPLAYED_ON_ITEMS_PERTAINING_TO_A_CLAN_THAT_OWNS_A_CLAN_HALL_OR_CASTLE,
        &[],
    );
}

pub(crate) fn handle_request_ex_pledge_crest_large(world: &World, client_id: u32, ex_body: &[u8]) {
    const CHUNK: usize = 14_336;

    let Some((_, [crest_id, clan_id])) = player_and_ints(world, client_id, ex_body) else {
        return;
    };
    let Some(data) = world.crests.get(&crest_id).map(|c| c.data.clone()) else {
        return;
    };
    for i in 0..5 {
        let start = CHUNK * i;
        if start >= data.len() {
            continue;
        }
        let end = (start + CHUNK).min(data.len());
        send_to_client(
            world,
            client_id,
            server_packets::ex_pledge_emblem(
                world.server_id(),
                clan_id,
                crest_id,
                i.to_i32(),
                &data[start..end],
            ),
        );
    }
}

pub(crate) fn handle_request_set_ally_crest(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, length, mut r)) = player_fields_and_rest::<i32>(world, client_id, body)
    else {
        return;
    };
    let data = if length > 192 {
        Vec::new()
    } else {
        let Some(data) = read_crest_data(&mut r, length) else {
            return;
        };
        data
    };

    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    let ally_id = p.ally_id;
    let clan_id = p.clan_id;
    let is_leader = p.clan_leader;
    if length > 192 {
        send_sm_with(
            world,
            player,
            sm_ids::PLEASE_ADJUST_THE_IMAGE_SIZE_TO_8X12,
            &[],
        );
        return;
    }
    if ally_id == 0 || clan_id != ally_id || !is_leader {
        send_sm_with(
            world,
            player,
            sm_ids::THIS_FEATURE_IS_ONLY_AVAILABLE_TO_ALLIANCE_LEADERS,
            &[],
        );
        return;
    }
    if data.is_empty() {
        let old = world.clans.get(&clan_id).map_or(0, |c| c.ally_crest_id);
        if old != 0 {
            remove_crest(world, old);
            set_alliance_crest(world, ally_id, 0);
        }
        return;
    }
    let old = world.clans.get(&clan_id).map_or(0, |c| c.ally_crest_id);
    let crest_id = create_crest(world, &data, clan::CREST_TYPE_ALLY);
    if old != 0 {
        remove_crest(world, old);
    }
    set_alliance_crest(world, ally_id, crest_id);
    send_sm_with(
        world,
        player,
        sm_ids::THE_CREST_WAS_SUCCESSFULLY_REGISTERED,
        &[],
    );
}

fn set_alliance_crest(world: &mut World, ally_id: i32, crest_id: i32) {
    let clan_ids = ally_clan_ids(world, ally_id);
    for cid in &clan_ids {
        if let Some(c) = world.clans.get_mut(cid) {
            c.ally_crest_id = crest_id;
        }
    }
    let _ = world.db.send(DbCommand::UpdateAllyCrestForAlliance {
        ally_id,
        ally_crest_id: crest_id,
    });
    for cid in clan_ids {
        for oid in online_members(world, cid) {
            if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
                p.ally_crest_id = crest_id;
            }
            crate::game_loop::character::player_info::broadcast_user_info(world, oid);
        }
    }
}

pub(crate) fn handle_request_ally_crest(world: &World, client_id: u32, body: &[u8]) {
    answer_crest_query(world, client_id, body, server_packets::ally_crest);
}
