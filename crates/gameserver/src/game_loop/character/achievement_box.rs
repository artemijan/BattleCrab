//! The achievement box: Java `AchievementBoxHolder` and
//! `clientpackets/steadybox`. Kills earn points; `PointsForReward` monster
//! kills, or `PointsForPvpReward` PvP kills, drop a box into the first free
//! slot. A box opens over 2, 6 or 12 hours (or at once for L-Coins), then
//! gives its reward. Slots 2 to 4 are bought.
//!
//! The state is per character, in `achievement_box`, restored at load and
//! stored with every save, with the box on.
//!
//! Java quirks kept:
//! - Nothing ever schedules the opening: a box finishes only when the
//!   window is loaded after its time.
//! - A PvP kill counts toward the box before it is checked, so the box
//!   comes with the kill after the target, and that kill adds nothing.
//!   Points held while every slot is full stay at the target.
//! - Opening marks the slot pending whatever it holds, even an empty one,
//!   and restarts a box ready for its reward. Only one box opens at a time.
//! - Skipping the wait charges the L-Coins the client names, for any owned
//!   slot in any state; skipping another slot than the one opening leaves
//!   that one's timer running.
//! - A reward is read for any slot of the list, owned or not.
//! - `ExSteadyBoxUiInit` casts the time left to `int` before dividing it,
//!   so with nothing opening it carries the wrapped epoch.
//! - The PvP season ends on the 1st at 6 o'clock, keeping the current
//!   minutes and seconds.
//!
//! Not kept:
//! - With the box off and PvP points on, Java throws on every PvP kill; the
//!   port adds nothing.

use commons::network::PacketReader;

use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::db::AchievementBoxRow;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_to_client, send_to_player};
use crate::model::components::player::{AchievementBox, AchievementBoxState, AchievementBoxType};
use crate::network::server_packets as sp;
use crate::world::World;

/// `ACHIEVEMENT_BOX_2H`, `_6H` and `_12H`, in ms.
const BOX_2H: i64 = 7_200_000;
const BOX_6H: i64 = 21_600_000;
const BOX_12H: i64 = 43_200_000;

/// `AchievementBoxHolder.store`'s row: four slots, the missing ones 0.
pub(crate) fn row_of(b: &AchievementBox) -> AchievementBoxRow {
    let mut slots = [(0, 0); 4];
    for (slot, &(state, kind)) in slots.iter_mut().zip(&b.boxes) {
        *slot = (state as i32, kind as i32);
    }
    AchievementBoxRow {
        box_owned: b.owned,
        monster_points: b.monster_points,
        pvp_points: b.pvp_points,
        pending_slot: b.pending_slot,
        open_time: b.open_time,
        slots,
    }
}

/// The row to store; none with the box off.
pub(crate) fn row(world: &World, oid: i32) -> Option<AchievementBoxRow> {
    if !world.cfg.achievement_box.enabled {
        return None;
    }
    world
        .objects
        .get_component::<AchievementBox>(&oid)
        .map(row_of)
}

fn boxes(world: &World, oid: i32) -> Option<&AchievementBox> {
    if !world.cfg.achievement_box.enabled {
        return None;
    }
    world.objects.get_component::<AchievementBox>(&oid)
}

fn boxes_mut(world: &mut World, oid: i32) -> Option<&mut AchievementBox> {
    if !world.cfg.achievement_box.enabled {
        return None;
    }
    world.objects.get_component_mut::<AchievementBox>(&oid)
}

/// `refreshPvpEndDate`: the 1st of this month at 6, the minutes, seconds and
/// milliseconds kept, or of the next month once past; epoch seconds.
pub(crate) fn pvp_end_date(now: i64) -> i32 {
    let (year, month, _, _, minute, second) = commons::util::civil_from_millis(now);
    let ms = now.rem_euclid(1000);
    let at = |year: i64, month: i64| {
        commons::util::days_from_civil(year, month, 1) * 86_400_000
            + (6 * 3600 + minute * 60 + second) * 1000
            + ms
    };
    let mut end = at(year, month);
    if end < now {
        end = if month == 12 {
            at(year + 1, 1)
        } else {
            at(year, month + 1)
        };
    }
    (end / 1000) as i32
}

/// `ExSteadyBoxUiInit`, sent by enter world with the box on.
pub(crate) fn ui_init_packet(world: &World, b: &AchievementBox, now: i64) -> Vec<u8> {
    let cfg = &world.cfg.achievement_box;
    sp::ex_steady_box_ui_init(
        cfg.points_for_reward,
        cfg.pvp_points_for_reward,
        cfg.pvp_enabled,
        pvp_end_date(now),
        LCOIN_ID,
        (b.open_time - now) as i32 / 1000,
    )
}

/// `ExSteadyAllBoxUpdate`; none when the list is shorter than the slots
/// owned, where Java throws.
fn all_box_update(b: &AchievementBox, now: i64) -> Option<Vec<u8>> {
    let owned = usize::try_from(b.owned).unwrap_or(0);
    let slots: Vec<(i32, i32)> = b
        .boxes
        .get(..owned)?
        .iter()
        .map(|&(state, kind)| (state as i32, kind as i32))
        .collect();
    Some(sp::ex_steady_all_box_update(
        b.monster_points,
        b.pvp_points,
        &slots,
        ((b.open_time - now) / 1000) as i32,
    ))
}

/// `sendBoxUpdate`.
fn send_box_update(world: &World, oid: i32) {
    if let Some(packet) =
        boxes(world, oid).and_then(|b| all_box_update(b, commons::util::now_millis()))
    {
        send_to_player(world, oid, packet);
    }
}

/// `addNewBox`: a box of a rolled kind into the first available owned slot.
fn add_new_box(world: &mut World, oid: i32) -> bool {
    let Some(b) = boxes(world, oid) else {
        return false;
    };
    let owned = usize::try_from(b.owned).unwrap_or(0);
    let Some(slot) = b
        .boxes
        .iter()
        .take(owned)
        .position(|&(state, _)| state == AchievementBoxState::Available)
    else {
        return false;
    };
    let rnd = world.roll(101);
    let kind = if rnd < 12 {
        AchievementBoxType::Box12h
    } else if rnd < 40 {
        AchievementBoxType::Box6h
    } else {
        AchievementBoxType::Box2h
    };
    if let Some(b) = boxes_mut(world, oid) {
        b.boxes[slot] = (AchievementBoxState::Open, kind);
    }
    send_box_update(world, oid);
    true
}

/// `addPoints`: a monster kill's points.
pub(crate) fn add_points(world: &mut World, oid: i32, value: i32) {
    let target = world.cfg.achievement_box.points_for_reward;
    let Some(points) = boxes(world, oid).map(|b| b.monster_points) else {
        return;
    };
    if target.min(points + value) >= target {
        let added = add_new_box(world, oid);
        if let Some(b) = boxes_mut(world, oid) {
            b.monster_points = if added { 0 } else { target };
        }
        return;
    }
    if let Some(b) = boxes_mut(world, oid) {
        b.monster_points += value;
    }
}

/// `addPvpPoints`: a PvP kill's points, with `EnabledAchievementPvP`.
pub(crate) fn add_pvp_points(world: &mut World, oid: i32, value: i32) {
    if !world.cfg.achievement_box.pvp_enabled {
        return;
    }
    let target = world.cfg.achievement_box.pvp_points_for_reward;
    let Some(points) = boxes(world, oid).map(|b| b.pvp_points) else {
        return;
    };
    if target.min(points) >= target {
        let added = add_new_box(world, oid);
        if let Some(b) = boxes_mut(world, oid) {
            b.pvp_points = if added { 0 } else { target };
        }
        return;
    }
    if let Some(b) = boxes_mut(world, oid) {
        b.pvp_points += value;
    }
}

/// `finishAndUnlockChest`: the slot's box is ready for its reward.
fn finish(world: &mut World, oid: i32, slot: i32) {
    let Some(b) = boxes_mut(world, oid) else {
        return;
    };
    if slot > b.owned {
        return;
    }
    if b.pending_slot == slot {
        b.open_time = 0;
        b.pending_slot = 0;
    }
    let Some(entry) = usize::try_from(slot - 1)
        .ok()
        .and_then(|i| b.boxes.get_mut(i))
    else {
        return;
    };
    entry.0 = AchievementBoxState::ReceiveReward;
    send_box_update(world, oid);
}

/// `RequestSteadyBoxLoad`: `tryFinishBox`, then the boxes.
pub(crate) fn handle_load(world: &mut World, client_id: u32, _body: &[u8]) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(b) = boxes(world, oid) else {
        return;
    };
    let now = commons::util::now_millis();
    let pending = usize::try_from(b.pending_slot - 1).ok();
    if b.open_time != 0 && b.open_time < now && pending.is_some_and(|i| i < b.boxes.len()) {
        let slot = b.pending_slot;
        finish(world, oid, slot);
    }
    if let Some(packet) = boxes(world, oid).and_then(|b| all_box_update(b, now)) {
        send_to_client(world, client_id, packet);
    }
}

/// `RequestSteadyOpenSlot` (`unlockSlot`): the next slot, for 100,000,000
/// adena, then 2,000 and 8,000 L-Coins.
pub(crate) fn handle_open_slot(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(slot) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(owned) = boxes(world, oid).map(|b| b.owned) else {
        return;
    };
    if slot - 1 != owned || slot > 4 {
        return;
    }
    let (item_id, fee) = match slot {
        2 => (ADENA_ID, 100_000_000),
        3 => (LCOIN_ID, 2_000),
        4 => (LCOIN_ID, 8_000),
        _ => return,
    };
    if !inventory::destroy_item_by_item_id(world, client_id, oid, item_id, fee, true) {
        return;
    }
    let Some(b) = boxes_mut(world, oid) else {
        return;
    };
    b.owned = slot;
    let index = (slot - 1) as usize;
    if index > b.boxes.len() {
        return;
    }
    b.boxes.insert(
        index,
        (AchievementBoxState::Available, AchievementBoxType::Locked),
    );
    send_box_update(world, oid);
}

/// `RequestSteadyOpenBox`: with a fee, `skipBoxOpenTime`; without,
/// `openBox`.
pub(crate) fn handle_open_box(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(slot), Some(fee)) = (r.read_i32(), r.read_i64()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(b) = boxes(world, oid) else {
        return;
    };
    if slot > b.owned {
        return;
    }
    let Some(&(_, kind)) = usize::try_from(slot - 1).ok().and_then(|i| b.boxes.get(i)) else {
        return;
    };
    if fee > 0 {
        if inventory::destroy_item_by_item_id(world, client_id, oid, LCOIN_ID, fee, true) {
            finish(world, oid, slot);
        }
        return;
    }
    if b.open_time != 0 {
        return;
    }
    let time = match kind {
        AchievementBoxType::Box2h => BOX_2H,
        AchievementBoxType::Box6h => BOX_6H,
        AchievementBoxType::Box12h => BOX_12H,
        AchievementBoxType::Locked => 0,
    };
    let Some(b) = boxes_mut(world, oid) else {
        return;
    };
    b.pending_slot = slot;
    if time == 0 {
        return;
    }
    b.open_time = commons::util::now_millis() + time;
    b.boxes[(slot - 1) as usize].0 = AchievementBoxState::UnlockInProgress;
    send_box_update(world, oid);
}

/// `RequestSteadyGetReward` (`getReward`): the opened box's reward, by its
/// kind; the slot empties.
pub(crate) fn handle_get_reward(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(slot) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(index) = usize::try_from(slot - 1).ok() else {
        return;
    };
    let Some(&(state, kind)) = boxes(world, oid).and_then(|b| b.boxes.get(index)) else {
        return;
    };
    if state != AchievementBoxState::ReceiveReward {
        return;
    }
    let rnd = world.roll(100);
    // `(rare chance, cookies, soulshot tickets, spirit ore)`.
    let tier = match kind {
        AchievementBoxType::Box2h => Some((3, 5, 250, 50)),
        AchievementBoxType::Box6h => Some((10, 10, 500, 100)),
        AchievementBoxType::Box12h => Some((20, 20, 1000, 200)),
        AchievementBoxType::Locked => None,
    };
    let reward = tier.map(|(rare, cookies, tickets, ore)| {
        if rnd < rare {
            (72084 + world.roll(19), 1)
        } else if rnd < 30 {
            (93274, cookies) // Sayha Cookie
        } else if rnd < 70 {
            (90907, tickets) // Soulshot Ticket
        } else {
            (3031, ore) // Spirit Ore
        }
    });
    if let Some(b) = boxes_mut(world, oid) {
        b.boxes[index] = (AchievementBoxState::Available, AchievementBoxType::Locked);
    }
    send_box_update(world, oid);
    if let Some((item_id, count)) = reward {
        inventory::give_reward(world, client_id, oid, item_id, count);
        send_to_client(
            world,
            client_id,
            sp::ex_steady_box_reward(slot, item_id, count),
        );
    }
}
