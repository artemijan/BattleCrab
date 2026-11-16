//! Loot: the loot-rule voting flow, the spoil looter pick and item/adena
//! distribution.

// ---------------------------------------------------------------------------
// Loot-rule voting (`requestLootChange` / `answerLootChangeRequest`)
// ---------------------------------------------------------------------------

use super::LOOT_CHANGE_TIMEOUT_TICKS;
use super::broadcast_to_party;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_sm_to_player;
use crate::model::components::social::PartyRef;
use crate::model::party::LootChangeRequest;
use crate::model::party::LootRule;
use crate::model::party::Party;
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
    // `(partyDistributionType == party.getDistributionType())` is a no-op too.
    if !party.is_leader(player) || party.distribution == rule || party.loot_change.is_some() {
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

/// The member-change path already holds `&mut Party` — just void the vote;
/// the verdict packets follow from the caller when needed. Java cancels with
/// the full `finishLootRequest(false)` broadcast on member add; on removal
/// the vote silently dies with the member set. We void silently in both
/// spots and let `add_party_member` do the broadcast variant.
pub(super) fn finish_loot_change_inline(party: &mut Party) {
    party.loot_change = None;
}

/// `Party.getActualLooter(player, itemId, spoil, target)`: the random and
/// by-turn rules pick among the members with room for the item and within
/// `AltPartyRange` of `origin` (3D, collision radii included); spoil only
/// under the `*_INCLUDING_SPOIL` rules. Nobody eligible, or finders keepers:
/// `player`.
fn actual_looter(
    world: &mut World,
    party_id: u32,
    player: i32,
    item_id: i32,
    spoil: bool,
    origin: i32,
) -> i32 {
    let Some((members, rule)) = world
        .parties
        .get(&party_id)
        .map(|p| (p.members.clone(), p.distribution))
    else {
        return player;
    };
    let range = world.cfg.character.alt_party_range as f64;
    let eligible = |world: &World, m: i32| {
        crate::game_loop::stats::weight::validate_capacity_by_item_id(world, m, item_id)
            && crate::geo::distance::within_3d_collision(world, origin, m, range)
    };
    let looter = if rule.is_random() && (!spoil || rule.includes_spoil()) {
        // `getCheckedRandomMember`.
        let available: Vec<i32> = members
            .iter()
            .copied()
            .filter(|&m| eligible(world, m))
            .collect();
        (!available.is_empty()).then(|| available[world.roll(available.len() as i32) as usize])
    } else if rule.is_by_turn() && (!spoil || rule.includes_spoil()) {
        // `getCheckedNextLooter`: advance `_itemLastLoot` once per member,
        // wrapping to 0, and take the first eligible one.
        let mut cursor = world.parties.get(&party_id).map_or(0, |p| p.item_last_loot);
        let mut picked = None;
        for _ in 0..members.len() {
            cursor += 1;
            if cursor >= members.len() {
                cursor = 0;
            }
            if eligible(world, members[cursor]) {
                picked = Some(members[cursor]);
                break;
            }
        }
        if let Some(party) = world.parties.get_mut(&party_id) {
            party.item_last_loot = cursor;
        }
        picked
    } else {
        None
    };
    looter.unwrap_or(player)
}

/// `Party.distributeAdena(player, adena, target)`: an even split over the
/// members within `AltPartyRange` of `origin`, the remainder handed out one
/// adena each from a random member onwards, each share through `addAdena`.
pub(crate) fn distribute_adena(world: &mut World, party_id: u32, adena: i64, origin: i32) {
    let Some(members) = world.parties.get(&party_id).map(|p| p.members.clone()) else {
        return;
    };
    let range = world.cfg.character.alt_party_range as f64;
    let to_reward: Vec<i32> = members
        .into_iter()
        .filter(|&m| crate::geo::distance::within_3d_collision(world, origin, m, range))
        .collect();
    if to_reward.is_empty() || adena <= 0 {
        return;
    }
    let n = to_reward.len() as i64;
    let mut shares = vec![adena / n; to_reward.len()];
    let remainder = adena % n;
    if remainder > 0 {
        let start = world.roll(to_reward.len() as i32) as usize;
        for i in 0..remainder as usize {
            shares[(start + i) % to_reward.len()] += 1;
        }
    }
    for (m, amount) in to_reward.into_iter().zip(shares) {
        if amount > 0 {
            crate::game_loop::character::inventory::add_adena(world, m, amount, true);
        }
    }
}

/// "C1 has obtained …" to the rest of the party.
fn announce_obtained(world: &World, party_id: u32, looter: i32, item_id: i32, count: i64) {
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

/// `Party.distributeItem(player, itemId, count, spoil, target)` for an
/// auto-looted drop or a sweep; `origin` is the dead NPC. The looter gets it
/// through `addItem(SWEEP or LOOT)`, and the rest of the party hears of it
/// (the sweeper lines for spoil).
pub(crate) fn distribute_item(
    world: &mut World,
    party_id: u32,
    killer: i32,
    item_id: i32,
    count: i64,
    spoil: bool,
    origin: i32,
) {
    if item_id == crate::data::item_data::ADENA_ID {
        distribute_adena(world, party_id, count, origin);
        return;
    }
    let looter = actual_looter(world, party_id, killer, item_id, spoil, origin);
    crate::game_loop::character::inventory::add_item_by_id(
        world, looter, item_id, count, -1, spoil, true,
    );
    if spoil {
        let looter_name = player_name_or_empty(world, looter);
        let sm = if count > 1 {
            server_packets::system_message_with(
                sm_ids::C1_HAS_OBTAINED_S3_S2_S_BY_USING_SWEEPER,
                &[
                    SmParam::Text(looter_name),
                    SmParam::ItemName(item_id),
                    SmParam::Long(count),
                ],
            )
        } else {
            server_packets::system_message_with(
                sm_ids::C1_HAS_OBTAINED_S2_BY_USING_SWEEPER,
                &[SmParam::Text(looter_name), SmParam::ItemName(item_id)],
            )
        };
        broadcast_to_party(world, party_id, &sm, Some(looter));
    } else {
        announce_obtained(world, party_id, looter, item_id, count);
    }
}

/// `Party.distributeItem(player, Item)` for an item lifted off the ground:
/// adena is split around the picker; anything else goes to the actual looter
/// through `addItem(LOOT, item, player, true)`, and the party hears of it.
pub(crate) fn distribute_picked_item(
    world: &mut World,
    party_id: u32,
    player: i32,
    item_id: i32,
    count: i64,
    enchant: i32,
) {
    if item_id == crate::data::item_data::ADENA_ID {
        distribute_adena(world, party_id, count, player);
        return;
    }
    let looter = actual_looter(world, party_id, player, item_id, false, player);
    crate::game_loop::character::inventory::add_picked_item(
        world, looter, item_id, count, enchant, true,
    );
    announce_obtained(world, party_id, looter, item_id, count);
}
