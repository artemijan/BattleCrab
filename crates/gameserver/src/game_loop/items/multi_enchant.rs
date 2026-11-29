//! The multi-enchant window (`ExRequestStartMultiEnchantScroll` 0x22E,
//! `ExRequestViewMultiEnchantResult` 0x22F, `ExRequestFinishMultiEnchantScroll`
//! 0x230, `ExRequestSetMultiEnchantItemList` 0x232 and
//! `ExRequestMultiEnchantItemList` 0x233): one scroll per item, over a list
//! of slots, on the same `EnchantItemRequest` as the single window. 0x231 has
//! no handler in Java.
//!
//! Java quirks kept:
//! - The start opens the request with the scroll before checking it, so a
//!   refused (blessed, blessed-down, safe or giant) scroll stays the
//!   request's scroll, and the enchant can go ahead with it.
//! - A safe scroll's failure sends its "retained" line and result, then
//!   destroys the item like any plain failure.
//! - A blessed failure (or any error) ends the run early: the results so
//!   far are sent, the fail rewards are not stored, and the user info and
//!   challenge points are not refreshed.
//! - The success step is `Rnd.get(randomEnchantMin, randomEnchantMax)`,
//!   capped at the scroll's `maxEnchant`, without the single window's
//!   `randomEnchantChance`; a cursed success, or a blessed-down or cursed
//!   failure, takes a level off.
//! - Nothing is unequipped, and there is no over-enchant (`DisableOverEnchanting`)
//!   or store check; an item above the scroll's `maxEnchant` stops the run.
//! - The rates sent after the run are never written: the request is still
//!   processing when Java builds them.
//! - Every destroyed item stores a `(0, 0)` fail reward, after its crystals
//!   when it had any.
//! - A failed challenge point roll still lists its group with 0 points.
//! - Packets that need the request are not written once it is gone: a
//!   scroll count short of the slots, an item that cannot be enchanted and
//!   an error result send nothing.
//! - An empty failure list writes its 0 count and one more 0.
//! - A slot list naming a slot it does not carry stops at that slot (Java's
//!   `put` of a null throws), after the clear.
//!
//! Differences:
//! - The scroll and items are checked by the scroll's item id, since the
//!   stack can run out mid-run; Java holds the `Item` object.
//! - The inventory is resent whole instead of one `InventoryUpdate`.
//! - Slots are kept in slot order, which is Java's `HashMap` order for the
//!   window's slot numbers.

use commons::network::PacketReader;
use commons::system_messages::SmParam;

use super::enchant::{
    add_failure_points, enchant_rate_stat, item_facts, scroll_chance, send_challenge_info,
    target_valid,
};
use crate::data::item_data::kinds::CrystalType;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{
    player_of, send_sm_bare_to_client, send_sm_to_client, send_to_client as send,
};
use crate::model::components::commerce::{EnchantRequest, MultiEnchant};
use crate::model::components::player::ChallengePoints;
use crate::model::inventory::Inventory;
use crate::network::server_packets::{self as sp, enchant_result, sm_ids};
use crate::world::World;

/// `MultiEnchantResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Success,
    Fail,
    NoCrystal,
    BlessedFail,
    Error,
}

fn multi(world: &World, player: i32) -> Option<&MultiEnchant> {
    world.objects.get_component::<EnchantRequest>(&player)?;
    world.objects.get_component::<MultiEnchant>(&player)
}

fn multi_mut(world: &mut World, player: i32) -> Option<&mut MultiEnchant> {
    world.objects.get_component::<EnchantRequest>(&player)?;
    world.objects.get_component_mut::<MultiEnchant>(&player)
}

/// `player.removeRequest(EnchantItemRequest.class)`.
fn remove_request(world: &mut World, player: i32) {
    world.objects.remove_component::<EnchantRequest>(&player);
    world.objects.remove_component::<MultiEnchant>(&player);
}

fn has_request(world: &World, player: i32) -> bool {
    world.objects.has_component::<EnchantRequest>(&player)
}

/// `readInt()` until `remaining() == 0`, keyed from 1.
fn read_ids(r: &mut PacketReader) -> Vec<i32> {
    let mut ids = Vec::new();
    while let Some(id) = r.read_i32() {
        ids.push(id);
    }
    ids
}

/// `ExRequestStartMultiEnchantScroll`.
pub(crate) fn handle_start(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(scroll_oid) = PacketReader::new(body).read_i32() else {
        return;
    };
    if !has_request(world, player) {
        world.objects.add_components(
            &player,
            (
                EnchantRequest {
                    scroll_oid,
                    item_oid: 0,
                    support_oid: 0,
                    processing: false,
                },
                MultiEnchant::default(),
            ),
        );
    }
    // `getEnchantScroll(null)` throws on a scroll not in the bag.
    let Some((scroll_id, _)) = item_facts(world, player, scroll_oid) else {
        return;
    };
    let refused = world.data.enchant.scroll(scroll_id).is_none()
        || world.data.item_data.get(scroll_id).is_none_or(|t| {
            let e = t.etc_item_type;
            e.is_blessed() || e.is_blessed_down() || e.is_safe() || e.is_giant()
        });
    // `ExResetSelectMultiEnchantScroll` puts the scroll on a request that has
    // none in the bag.
    let request_scroll_gone = world
        .objects
        .get_component::<EnchantRequest>(&player)
        .is_some_and(|q| item_facts(world, player, q.scroll_oid).is_none());
    if (!refused || request_scroll_gone)
        && let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player)
    {
        q.scroll_oid = scroll_oid;
    }
    send(
        world,
        client_id,
        sp::ex_reset_select_multi_enchant_scroll(scroll_oid, i32::from(refused)),
    );
}

/// `ExRequestSetMultiEnchantItemList`: slot id, then the item ids from slot 1.
pub(crate) fn handle_set_item_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let Some(slot_id) = r.read_i32() else {
        return;
    };
    let ids = read_ids(&mut r);
    let id_at = |slot: i32| -> Option<i32> {
        usize::try_from(slot - 1)
            .ok()
            .and_then(|i| ids.get(i).copied())
    };
    let Some(m) = multi_mut(world, player) else {
        // `ExResultSetMultiEnchantItemList` writes nothing without a request.
        return;
    };
    if m.items.contains_key(&slot_id) {
        m.items.clear();
        for i in 1..=slot_id {
            let Some(oid) = id_at(i) else {
                return;
            };
            m.items.insert(i, oid);
        }
    } else {
        let Some(oid) = id_at(slot_id) else {
            return;
        };
        m.items.insert(slot_id, oid);
    }
    send(
        world,
        client_id,
        sp::ex_result_set_multi_enchant_item_list(0),
    );
    send_probability_list(world, client_id, player);
}

/// `ChangedEnchantTargetItemProbabilityList(player, true)`: a row per slot
/// from 1 to the slot count, nothing while processing or without the scroll.
fn send_probability_list(world: &World, client_id: u32, player: i32) {
    let Some(q) = world.objects.get_component::<EnchantRequest>(&player) else {
        return;
    };
    let Some(m) = world.objects.get_component::<MultiEnchant>(&player) else {
        return;
    };
    if q.processing {
        return;
    }
    let Some((scroll_id, _)) = item_facts(world, player, q.scroll_oid) else {
        return;
    };
    let scroll = world.data.enchant.scroll(scroll_id);
    let count = m.items.len() as i32;
    let rows: Vec<(i32, i32, i32, i32, i32)> = (1..=count)
        .map(|i| {
            let oid = m.items.get(&i).copied().unwrap_or(-1);
            let item = item_facts(world, player, oid)
                .and_then(|(id, level)| Some((world.data.item_data.get(id)?, level)));
            let (base, passive) = if oid != 0 {
                // `getChance` is -1 for an item not in the bag.
                let chance = item.map_or(-1.0, |(t, level)| {
                    scroll.map_or(-1.0, |s| scroll_chance(world, s, t, level))
                });
                let base = scroll.map_or(0, |s| (chance + s.bonus_rate).min(100.0) as i32 * 100);
                let passive = item.map_or(0, |(t, _)| {
                    (enchant_rate_stat(world, player, t) * 100.0) as i32
                });
                (base, passive)
            } else {
                (0, 0)
            };
            let passive_base = if passive != 0 {
                f64::from(base) * f64::from(passive) / 10000.0
            } else {
                0.0
            };
            let total = (f64::from(base) + passive_base).min(10000.0);
            (oid, total as i32, base, 0, passive_base as i32)
        })
        .collect();
    send(
        world,
        client_id,
        sp::changed_enchant_target_item_probability_list_multi(&rows),
    );
}

/// `new ExResultMultiEnchantItemList(player, success, failure, cp, true)`:
/// written only with the request up; the stored fail rewards ride along and
/// are cleared, with the kept results.
fn send_result(
    world: &mut World,
    client_id: u32,
    player: i32,
    success: &[(i32, i32)],
    failure: &[i32],
    challenge: &[(i32, i32)],
) {
    let Some(m) = multi_mut(world, player) else {
        return;
    };
    let rewards = if m.fail_rewards.is_empty() {
        None
    } else {
        let rewards = std::mem::take(&mut m.fail_rewards);
        m.success.clear();
        m.failure.clear();
        Some(rewards)
    };
    send(
        world,
        client_id,
        sp::ex_result_multi_enchant_item_list(success, failure, rewards.as_deref(), challenge),
    );
}

fn send_shortcut_init(world: &World, client_id: u32, player: i32) {
    if let Some(pkt) = crate::game_loop::client::shortcuts::init_packet(world, player) {
        send(world, client_id, pkt);
    }
}

/// `ExRequestViewMultiEnchantResult`: the results kept by a late announce.
pub(crate) fn handle_view_result(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(m) = multi(world, player) else {
        return;
    };
    let success: Vec<(i32, i32)> = m.success.values().copied().collect();
    let failure: Vec<i32> = m.failure.values().copied().collect();
    send_result(world, client_id, player, &success, &failure, &[]);
    send_shortcut_init(world, client_id, player);
}

/// `ExRequestFinishMultiEnchantScroll`.
pub(crate) fn handle_finish(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    if !has_request(world, player) {
        return;
    }
    remove_request(world, player);
    disarm_challenge(world, player);
}

/// `getChallengeInfo().setChallengePointsPendingRecharge(-1, -1)`.
fn disarm_challenge(world: &mut World, player: i32) {
    if let Some(cp) = world.objects.get_component_mut::<ChallengePoints>(&player) {
        cp.pending = (-1, -1);
    }
}

/// One run's results, by slot.
#[derive(Default)]
struct Run {
    outcome: std::collections::BTreeMap<i32, Outcome>,
    /// `_failureReward`, in insertion order.
    rewards: Vec<(i32, i64)>,
    /// `failChallengePointInfoList`: group -> points, insertion order.
    challenge: Vec<(i32, i32)>,
}

/// `ExRequestMultiEnchantItemList`: late-announce byte, slot count, item ids.
pub(crate) fn handle_enchant(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(late), Some(slot_id)) = (r.read_u8(), r.read_i32()) else {
        return;
    };
    let ids = read_ids(&mut r);
    disarm_challenge(world, player);
    let Some(q) = world
        .objects
        .get_component::<EnchantRequest>(&player)
        .copied()
    else {
        return;
    };
    let Some((scroll_id, scroll_count)) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(q.scroll_oid))
        .map(|it| (it.item_id, it.count))
    else {
        return;
    };
    if q.processing {
        return;
    }
    if scroll_count < i64::from(slot_id) {
        // The result is not written: the request is already gone.
        remove_request(world, player);
        return;
    }
    let Some(scroll) = world.data.enchant.scroll(scroll_id).cloned() else {
        return;
    };
    let Some(etc) = world.data.item_data.get(scroll_id).map(|t| t.etc_item_type) else {
        return;
    };

    // `getMultiEnchantingSlotByObjectId` for each named item.
    let mut slots = Vec::new();
    for i in 1..=slot_id {
        let items = multi(world, player)
            .map(|m| m.items.clone())
            .unwrap_or_default();
        // `containsValue(null)` throws for an id the packet lacks.
        let Some(oid) = usize::try_from(i - 1)
            .ok()
            .and_then(|k| ids.get(k).copied())
        else {
            return;
        };
        if !items.values().any(|&v| v == oid) {
            remove_request(world, player);
            return;
        }
        let count = items.len() as i32;
        let slot = if oid == 0 {
            -1
        } else {
            (1..=count)
                .find(|s| items.get(s) == Some(&oid))
                .unwrap_or(-1)
        };
        slots.push(slot);
    }
    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.processing = true;
    }
    // The request's slot map as the run starts; Java keeps reading its own
    // object after a mid-run removal.
    let mut items = multi(world, player)
        .map(|m| m.items.clone())
        .unwrap_or_default();

    let mut run = Run::default();
    let finished = enchant_items(
        world, client_id, player, scroll_id, &scroll, etc, &slots, &mut items, &mut run,
    );
    finish(
        world, client_id, player, late, &slots, &mut items, run, finished,
    );
    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.processing = false;
    }
}

/// The tail of `runImpl`, after `enchantItems`.
#[allow(clippy::too_many_arguments)]
fn finish(
    world: &mut World,
    client_id: u32,
    player: i32,
    late: u8,
    slots: &[i32],
    items: &mut std::collections::BTreeMap<i32, i32>,
    run: Run,
    finished: bool,
) {
    if !finished {
        inventory::send_inventory_item_list(world, player);
        return;
    }
    let mut success = std::collections::BTreeMap::new();
    let mut failure = std::collections::BTreeMap::new();
    for &i in slots {
        match run.outcome.get(&i) {
            Some(Outcome::Success) => {
                let oid = items.get(&i).copied().unwrap_or(-1);
                let level = item_facts(world, player, oid).map_or(0, |(_, l)| l);
                success.insert(i, (oid, level));
            }
            Some(Outcome::NoCrystal | Outcome::Fail) => {
                failure.insert(i, items.get(&i).copied().unwrap_or(-1));
                if let Some(v) = items.get_mut(&i) {
                    *v = 0;
                }
                if let Some(m) = multi_mut(world, player)
                    && let Some(v) = m.items.get_mut(&i)
                {
                    *v = 0;
                }
            }
            _ => {
                inventory::send_inventory_item_list(world, player);
                let s: Vec<(i32, i32)> = success.values().copied().collect();
                let f: Vec<i32> = failure.values().copied().collect();
                send_result(world, client_id, player, &s, &f, &run.challenge);
                send_shortcut_init(world, client_id, player);
                return;
            }
        }
    }
    if let Some(m) = multi_mut(world, player) {
        m.fail_rewards.extend(run.rewards.iter().copied());
    }
    inventory::send_inventory_item_list(world, player);
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    // `ChangedEnchantTargetItemProbabilityList` goes here, but the request
    // is still processing, so it writes nothing.
    if late == 1
        && let Some(m) = multi_mut(world, player)
    {
        m.success.extend(success.iter().map(|(&k, &v)| (k, v)));
        m.failure.extend(failure.iter().map(|(&k, &v)| (k, v)));
    }
    let s: Vec<(i32, i32)> = success.values().copied().collect();
    let f: Vec<i32> = failure.values().copied().collect();
    send_result(world, client_id, player, &s, &f, &run.challenge);
    send_shortcut_init(world, client_id, player);
    send_challenge_info(world, client_id, player);
}

/// `enchantItems`: one scroll per slot; `false` when the run stops early.
#[allow(clippy::too_many_arguments)]
fn enchant_items(
    world: &mut World,
    client_id: u32,
    player: i32,
    scroll_id: i32,
    scroll: &crate::data::enchant_data::EnchantScroll,
    etc: crate::data::item_data::kinds::EtcItemType,
    slots: &[i32],
    items: &mut std::collections::BTreeMap<i32, i32>,
    run: &mut Run,
) -> bool {
    for &i in slots {
        let oid = items.get(&i).copied().unwrap_or(-1);
        if i == -1 || oid == -1 {
            if has_request(world, player) {
                send(
                    world,
                    client_id,
                    sp::ex_result_multi_enchant_item_list_error(),
                );
            }
            remove_request(world, player);
            return false;
        }
        let Some((item_id, current)) = item_facts(world, player, oid) else {
            remove_request(world, player);
            return false;
        };
        if scroll.max_enchant < current {
            remove_request(world, player);
            return false;
        }
        // `destroyItemByItemId(scroll.getId(), 1)`.
        let scroll_oid = world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.first_of_item(scroll_id))
            .map(|it| it.object_id);
        if scroll_oid
            .and_then(|s| inventory::remove_inventory_item_change(world, player, s, 1))
            .is_none()
        {
            remove_request(world, player);
            return false;
        }
        let Some(target) = world.data.item_data.get(item_id).cloned() else {
            remove_request(world, player);
            return false;
        };
        if !target.is_enchantable() {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::AUGMENTATION_REQUIREMENTS_ARE_NOT_FULFILLED,
            );
            remove_request(world, player);
            // The error result is not written: the request is gone.
            return false;
        }

        // `calculateSuccess(player, item, null)`.
        let chance = scroll_chance(world, scroll, &target, current);
        let outcome = if !target_valid(world, scroll_id, item_id, current) || chance == -1.0 {
            None
        } else {
            let final_chance =
                (chance + scroll.bonus_rate + enchant_rate_stat(world, player, &target)).min(100.0);
            Some(world.roll_f64() * 100.0 < final_chance)
        };
        match outcome {
            None => {
                send_sm_bare_to_client(
                    world,
                    client_id,
                    sm_ids::AUGMENTATION_REQUIREMENTS_ARE_NOT_FULFILLED,
                );
                remove_request(world, player);
                run.outcome.insert(i, Outcome::Error);
            }
            Some(true) => {
                if etc.is_cursed() {
                    send_sm_bare_to_client(
                        world,
                        client_id,
                        sm_ids::THE_ENCHANT_VALUE_IS_DECREASED_BY_1,
                    );
                    super::agathion::set_item_enchant(world, player, oid, current - 1);
                } else if chance > 0.0 {
                    let step = if scroll.random_max > scroll.random_min {
                        scroll.random_min + world.roll(scroll.random_max - scroll.random_min + 1)
                    } else {
                        scroll.random_min
                    };
                    let level = current + step.min(scroll.max_enchant);
                    super::agathion::set_item_enchant(world, player, oid, level);
                }
                run.outcome.insert(i, Outcome::Success);
            }
            Some(false) => {
                if !fail(world, client_id, player, i, oid, current, etc, &target, run) {
                    return false;
                }
            }
        }
    }
    true
}

/// The `FAILURE` arm; `false` when the item cannot be destroyed.
#[allow(clippy::too_many_arguments)]
fn fail(
    world: &mut World,
    client_id: u32,
    player: i32,
    slot: i32,
    oid: i32,
    current: i32,
    etc: crate::data::item_data::kinds::EtcItemType,
    target: &crate::data::item_data::template::ItemTemplate,
    run: &mut Run,
) -> bool {
    let item_id = target.item_id;
    if etc.is_safe() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ENCHANT_FAILED_THE_ENCHANT_SKILL_FOR_THE_CORRESPONDING_ITEM_WILL_BE_EXACTLY_RETAINED,
        );
        send(
            world,
            client_id,
            sp::enchant_result(enchant_result::SAFE_FAIL, (item_id, 1), (0, 0), 0),
        );
    }
    if etc.is_blessed() || etc.is_blessed_down() || etc.is_cursed() {
        let level = if etc.is_blessed_down() || etc.is_cursed() {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::THE_ENCHANT_VALUE_IS_DECREASED_BY_1,
            );
            current - 1
        } else {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::THE_BLESSED_ENCHANT_FAILED_THE_ENCHANT_VALUE_OF_THE_ITEM_BECAME_0,
            );
            0
        };
        super::agathion::set_item_enchant(world, player, oid, level);
        run.outcome.insert(slot, Outcome::BlessedFail);
        return true;
    }

    let (group, points) = add_failure_points(world, player, item_id, current);
    if group != -1 && points != -1 {
        match run.challenge.iter_mut().find(|(g, _)| *g == group) {
            Some((_, p)) => *p += points,
            None => run.challenge.push((group, points)),
        }
    }
    crate::game_loop::events::black_coupon::create_new_record(
        world,
        player,
        item_id,
        current,
        commons::util::now_millis(),
    );
    let destroyed = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .and_then(|inv| inv.remove_by_object_id(oid, 1))
        .is_some();
    if !destroyed {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player,
            &format!("Unable to delete item on enchant failure from {player}, possible cheater !"),
        );
        remove_request(world, player);
        run.outcome.insert(slot, Outcome::Error);
        return false;
    }
    let crystallizable = target.crystal_type != CrystalType::None && target.crystal_count > 0;
    let count = if crystallizable {
        (target.crystal_count_at(current) - (target.crystal_count + 1) / 2).max(0)
    } else {
        0
    };
    let crystal_id = target.crystal_type.crystal_item_id().unwrap_or(0);
    if count > 0 && crystal_id != 0 {
        inventory::add_inventory_item(world, player, crystal_id, i64::from(count));
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_OBTAINED_S1_X_S2,
            &[
                SmParam::ItemName(crystal_id),
                SmParam::Long(i64::from(count)),
            ],
        );
        run.rewards.push((crystal_id, i64::from(count)));
    }
    run.rewards.push((0, 0));
    let outcome = if crystal_id == 0 || count == 0 {
        Outcome::NoCrystal
    } else {
        Outcome::Fail
    };
    run.outcome.insert(slot, outcome);
    // No destroy rewards on this dist: the crystals alone.
    send(
        world,
        client_id,
        sp::enchant_result(
            enchant_result::FAIL,
            (crystal_id, i64::from(count)),
            (0, 0),
            0,
        ),
    );
    true
}
