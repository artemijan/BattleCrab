use super::LOOT_CHANGE_TIMEOUT_TICKS;
use super::broadcast_to_party;
use super::members_within;
use super::party_of;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::social::PartyRef;
use data::model::party::LootChangeRequest;
use data::model::party::LootRule;
use network::client_packets as cp;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
use std::collections::HashSet;
pub(crate) fn handle_request_party_loot_modification(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(rule) = cp::party::read_answer(body).and_then(LootRule::from_id) else {
        return;
    };
    let Some((party_id, party)) = party_of(world, player) else {
        return;
    };
    if !party.is_leader(player) || party.loot_change.is_some() {
        return;
    }
    let seq = world.next_request_seq();
    let leader_name = player_name_or_empty(world, player);
    {
        let party = world.parties.get_mut(&party_id).expect("checked");
        party.loot_change = Some(LootChangeRequest {
            rule,
            answers: HashSet::default(),
        });
        party.seq = seq; // NOTE: shared generation — see handle_loot_change_timeout
    }
    world.scheduler.schedule(
        world.tick + LOOT_CHANGE_TIMEOUT_TICKS,
        ScheduledTask::PartyLootChangeTimeout { party_id, seq },
    );
    let ask = server_packets::ex_ask_modify_party_looting(&leader_name, rule.id());
    broadcast_to_party(world, party_id, &ask, Some(player));
    send_sm_to_player(
        world,
        player,
        sm_ids::REQUESTING_APPROVAL_FOR_CHANGING_PARTY_LOOT_TO_S1,
        &[SmParam::SysString(rule.sys_string_id())],
    );
}

pub(crate) fn handle_answer_party_loot_modification(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let answer = cp::party::read_answer(body).unwrap_or(0);
    let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&player).copied() else {
        return;
    };
    let Some(party) = world.parties.get_mut(&party_id) else {
        return;
    };
    let member_count = party.members.len();
    let Some(change) = party.loot_change.as_mut() else {
        return;
    };
    if change.answers.contains(&player) {
        return;
    }
    if answer != 1 {
        finish_loot_change(world, party_id, false);
        return;
    }
    change.answers.insert(player);
    if change.answers.len() >= member_count - 1 {
        finish_loot_change(world, party_id, true);
    }
}

pub(crate) fn handle_loot_change_timeout(world: &mut World, party_id: u32, seq: u64) {
    let live = world
        .parties
        .get(&party_id)
        .is_some_and(|p| p.seq == seq && p.loot_change.is_some());
    if live {
        finish_loot_change(world, party_id, false);
    }
}

pub(super) fn finish_loot_change(world: &mut World, party_id: u32, success: bool) {
    let Some(party) = world.parties.get_mut(&party_id) else {
        return;
    };
    let Some(change) = party.loot_change.take() else {
        return;
    };
    if success {
        party.distribution = change.rule;
    }
    let rule = if success {
        change.rule
    } else {
        party.distribution
    };
    let set = server_packets::ex_set_party_looting(i32::from(success), rule.id());
    broadcast_to_party(world, party_id, &set, None);
    let sm = if success {
        server_packets::system_message_with(
            sm_ids::PARTY_LOOT_WAS_CHANGED_TO_S1,
            &[SmParam::SysString(rule.sys_string_id())],
        )
    } else {
        server_packets::system_message_with(sm_ids::PARTY_LOOT_CHANGE_WAS_CANCELLED, &[])
    };
    broadcast_to_party(world, party_id, &sm, None);
}

fn has_room_for(world: &World, member: i32, item_id: i32) -> bool {
    let quest = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_quest_item);
    let slots = crate::game_loop::stats::weight::slots_needed(world, member, item_id, 1);
    crate::game_loop::stats::weight::validate_capacity_of(world, member, slots, quest)
}

/// Who receives an item the party loots, `origin` being the corpse or the
/// picker. Random and by-turn rules pick a member with room for it in range
/// (for spoil only the `*_INCLUDING_SPOIL` variants); otherwise it stays with
/// `player`.
pub(crate) fn item_looter(
    world: &mut World,
    player: i32,
    item_id: i32,
    spoil: bool,
    origin: (i32, i32),
) -> i32 {
    let Some(party_id) = world
        .objects
        .get_component::<PartyRef>(&player)
        .map(|r| r.0)
    else {
        return player;
    };
    actual_looter(world, party_id, player, item_id, spoil, origin)
}

fn actual_looter(
    world: &mut World,
    party_id: u32,
    player: i32,
    item_id: i32,
    spoil: bool,
    origin: (i32, i32),
) -> i32 {
    let Some((members, rule, last_loot)) = world
        .parties
        .get(&party_id)
        .map(|p| (p.members.clone(), p.distribution, p.item_last_loot))
    else {
        return player;
    };
    let picks = if spoil {
        rule.includes_spoil()
    } else {
        rule.is_random() || rule.is_by_turn()
    };
    if !picks {
        return player;
    }
    let range = f64::from(world.cfg.character.alt_party_range);
    let eligible: Vec<i32> = members_within(world, &members, origin, range)
        .into_iter()
        .filter(|&m| has_room_for(world, m, item_id))
        .collect();
    if rule.is_random() {
        if eligible.is_empty() {
            return player;
        }
        *world.pick(&eligible)
    } else {
        let mut cursor = last_loot;
        let mut picked = player;
        for _ in 0..members.len() {
            cursor = (cursor + 1) % members.len();
            if eligible.contains(&members[cursor]) {
                picked = members[cursor];
                break;
            }
        }
        if let Some(party) = world.parties.get_mut(&party_id) {
            party.item_last_loot = cursor;
        }
        picked
    }
}

/// Adena is always split, whatever the loot rule, also when swept or picked up
/// from the ground.
pub(crate) fn distribute_item(
    world: &mut World,
    party_id: u32,
    killer: i32,
    item_id: i32,
    count: i64,
    corpse: (i32, i32),
) {
    const ADENA_ID: i32 = data::item_data::ADENA_ID;
    let range = f64::from(world.cfg.character.alt_party_range);
    let Some(members) = world.parties.get(&party_id).map(|p| p.members.clone()) else {
        crate::game_loop::death::give_item(world, killer, item_id, count);
        return;
    };

    if item_id == ADENA_ID {
        let in_range = members_within(world, &members, corpse, range);
        if in_range.is_empty() || count <= 0 {
            return;
        }
        let n = in_range.len();
        let base_share = count / n.to_i64();
        let remainder = (count % n.to_i64()).to_usize();
        let first = if remainder > 0 {
            world.roll_index(n)
        } else {
            0
        };
        for (i, m) in in_range.into_iter().enumerate() {
            let takes_extra = (i + n - first) % n < remainder;
            let amount = base_share + i64::from(takes_extra);
            if amount > 0 {
                crate::game_loop::death::give_item(world, m, item_id, amount);
            }
        }
        return;
    }

    let looter = actual_looter(world, party_id, killer, item_id, false, corpse);

    crate::game_loop::death::give_item(world, looter, item_id, count);

    crate::game_loop::items::ground_items::announce_party_loot(
        world, party_id, looter, item_id, count,
    );
}
