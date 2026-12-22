//! Loot: the loot-rule voting flow, the spoil looter pick and item/adena
//! distribution.

// ---------------------------------------------------------------------------
// Loot-rule voting (`requestLootChange` / `answerLootChangeRequest`)
// ---------------------------------------------------------------------------

use super::LOOT_CHANGE_TIMEOUT_TICKS;
use super::broadcast_to_party;
use super::members_within;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_sm_to_player;
use crate::model::components::social::PartyRef;
use crate::model::party::LootChangeRequest;
use crate::model::party::LootRule;
use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::scheduler::ScheduledTask;
use crate::world::World;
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
    let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&player).copied() else {
        return;
    };
    let Some(party) = world.parties.get(&party_id) else {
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
            answers: Default::default(),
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

/// `finishLootRequest`.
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
    let set = server_packets::ex_set_party_looting(success as i32, rule.id());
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

/// `PlayerInventory.validateCapacityByItemId(itemId)`: room for one more
/// stack of it — a slot is needed unless the item stacks and is already held.
/// Java validates a quest item against the quest inventory's own limit, which
/// the port's slot check does not count, so a quest item always fits.
fn has_room_for(world: &World, member: i32, item_id: i32) -> bool {
    if world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_quest_item)
    {
        return true;
    }
    let slots = crate::game_loop::stats::weight::slots_needed(world, member, item_id, 1);
    crate::game_loop::stats::weight::validate_capacity(world, member, slots)
}

/// `Party.getActualLooter(player, itemId, spoil, target)` — who receives an
/// item the party loots: a drop, an item picked up from the ground
/// (`spoil = false`) or a Sweeper item (`spoil = true`). `origin` is where
/// `target` stands: the corpse, or the player who picked the item up.
///
/// Finders-keepers leaves it with `player`. The random and by-turn rules pick
/// a member for drops, and only their `*_INCLUDING_SPOIL` variants for spoil.
/// `getCheckedRandomMember`/`getCheckedNextLooter` take only a member with
/// **room for the item** (`validateCapacityByItemId`) within
/// `ALT_PARTY_RANGE` of the target; when nobody qualifies it stays with
/// `player`.
///
/// Solo, this is `player`. The name is the one `party` exports; the function
/// has served every loot path since ground pickups and drops started asking
/// it too.
pub(crate) fn spoil_looter(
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

/// [`spoil_looter`] for a party already looked up.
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
        return player; // FINDERS_KEEPERS, or spoil under a rule that keeps it
    }
    let range = world.cfg.character.alt_party_range as f64;
    let eligible: Vec<i32> = members_within(world, &members, origin, range)
        .into_iter()
        .filter(|&m| has_room_for(world, m, item_id))
        .collect();
    if rule.is_random() {
        // `getCheckedRandomMember`.
        if eligible.is_empty() {
            return player;
        }
        eligible[world.roll(eligible.len() as i32) as usize]
    } else {
        // `getCheckedNextLooter`: advance the cursor over the member list,
        // skipping members out of range or out of room.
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

/// `Party.distributeItem`/`distributeAdena` for an auto-looted drop. The
/// corpse position gates the in-range member set (`ALT_PARTY_RANGE`).
///
/// Adena is always split, whatever the loot rule — and whoever asks: a
/// sweeper's adena and adena picked up from the ground come here too, with
/// the sweeper's corpse or the picker's own position as `corpse`.
pub(crate) fn distribute_item(
    world: &mut World,
    party_id: u32,
    killer: i32,
    item_id: i32,
    count: i64,
    corpse: (i32, i32),
) {
    const ADENA_ID: i32 = crate::data::item_data::ADENA_ID;
    let range = world.cfg.character.alt_party_range as f64;
    let Some(members) = world.parties.get(&party_id).map(|p| p.members.clone()) else {
        crate::game_loop::death::give_item(world, killer, item_id, count);
        return;
    };

    if item_id == ADENA_ID {
        // `distributeAdena`: an even split over the in-range members, and the
        // remainder handed out one adena each from a random member on, so no
        // coin is lost and a pile smaller than the party still pays someone.
        let in_range = members_within(world, &members, corpse, range);
        if in_range.is_empty() || count <= 0 {
            return;
        }
        let n = in_range.len();
        let base_share = count / n as i64;
        let remainder = (count % n as i64) as usize;
        let first = if remainder > 0 {
            world.roll(n as i32) as usize
        } else {
            0
        };
        for (i, m) in in_range.into_iter().enumerate() {
            // Members `first`, `first + 1`, … (wrapping) take the remainder.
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

    // "C1 has obtained …" to the rest of the party.
    let looter_name = player_name_or_empty(world, looter);
    let sm = if count > 1 {
        server_packets::system_message_with(
            sm_ids::C1_HAS_OBTAINED_S3_S2,
            &[
                SmParam::Text(looter_name),
                SmParam::ItemName(item_id),
                SmParam::Long(count),
            ],
        )
    } else {
        server_packets::system_message_with(
            sm_ids::C1_HAS_OBTAINED_S2,
            &[SmParam::Text(looter_name), SmParam::ItemName(item_id)],
        )
    };
    broadcast_to_party(world, party_id, &sm, Some(looter));
}
