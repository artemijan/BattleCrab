//! Henna / dye symbols (G16) — port of the `RequestHenna*` packet family +
//! `Player.addHenna`/`removeHenna`/`getHennaEmptySlots` + the SymbolMaker NPC
//! bypass. A worn dye's six base-stat bonuses are folded into `BaseStats` (see
//! `Player::from_char`), so drawing/removing one recomputes `BaseStats =
//! template + henna` and re-runs the stat finalizers.
//!
//! Salvation adds the premium 4th slot (`isPremium` dyes, `PremiumSystem.ini`'s
//! henna keys), timed dyes and dye skills:
//! - A timed dye's expiry is the `HennaDuration<slot>` character variable,
//!   and a `HennaDurationTask` takes the dye off when it runs out (drawn, at
//!   login, on a class switch). Java schedules that task with the absolute
//!   expiry time as its *delay*, which `ThreadPool` clamps to 100 years, so in
//!   Java a dye never comes off online; the port uses the time left. Java's
//!   `getDuration() * 60000` is `int` arithmetic that sends a dye longer than
//!   35791 minutes (the 28-day ones) to a past expiry; the port computes it
//!   in `i64`.
//! - Dye skills are granted with `addSkill(skill, false)` — never stored — so
//!   they go into the transient `OptionSkills`, like the item-granted skills.
//!   Java sends no `SkillList` for them on a draw or a removal; neither does
//!   this port. At enter-world they are in place before the list goes out.

use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::character::inventory::{adena, send_inventory_item_list};
use crate::game_loop::helpers::{is_gm, player_of, send_action_failed, send_to_client as send};
use crate::model::Player;
use crate::model::class_names::class_level;
use crate::model::components;

use crate::model::inventory::Inventory;
use crate::network::server_packets::{self as sp, HENNA_STAT_ORDER, SmParam, StatPreview, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `HennaDuration<slot>` — the character variable holding a timed dye's
/// expiry, in epoch ms. Keyed by slot alone, not by class index, as in Java.
pub(crate) fn duration_var(slot: usize) -> String {
    format!("HennaDuration{slot}")
}

/// Java `restoreHenna`'s slot filing, from `character_hennas` rows
/// `(slot 1-4, dye id)`:
/// - a slot outside 1-4 or a dye id 0 is skipped;
/// - a timed dye whose `HennaDuration<slot>` lies in the past is not filed.
///   Java calls `removeHenna(slot)` there, but the slot is still empty at that
///   point, so it returns at once: the row and the variable stay, and the dye
///   is simply not worn. (This port's store rewrites the rows from the slots,
///   so the row goes at the next save.)
/// - a dye id `HennaData` does not know is skipped. Java dereferences it and
///   the exception ends the restore, losing the rows after it.
pub(crate) fn restore_slots(
    hennas: &crate::data::henna_data::HennaData,
    rows: &[(i32, i32)],
    variables: &components::player::PlayerVariables,
    now_ms: i64,
) -> [Option<i32>; 4] {
    let mut slots = [None; 4];
    for &(slot, dye_id) in rows {
        if !(1..=4).contains(&slot) || dye_id == 0 {
            continue;
        }
        let Some(henna) = hennas.get(dye_id) else {
            continue;
        };
        if henna.duration > 0 {
            let expiry = variables.get_long(&duration_var(slot as usize), now_ms);
            if expiry - now_ms < 0 {
                continue;
            }
        }
        slots[(slot - 1) as usize] = Some(dye_id);
    }
    slots
}

/// `Player.getHennaEmptySlots`: 2 slots at class level 1, 3 at level ≥ 2, 0 at
/// base class — minus the dyes in the three regular slots.
fn empty_slots(world: &World, oid: i32) -> i32 {
    let Some(class_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.class_id)
    else {
        return 0;
    };
    let slots = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .cloned()
        .unwrap_or_default();
    empty_slots_for(class_id, &slots)
}

fn empty_slots_for(class_id: i32, slots: &components::skills::HennaSlots) -> i32 {
    let total = match class_level(class_id) {
        1 => 2,
        n if n > 1 => 3,
        _ => 0,
    };
    (total - slots.worn() as i32).max(0)
}

fn slots_of(world: &World, oid: i32) -> [Option<i32>; 4] {
    world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .map(|h| h.0)
        .unwrap_or_default()
}

fn class_id_of(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.class_id)
        .unwrap_or(0)
}

// --- windows (SymbolMaker "Draw"/"Remove") --------------------------------

/// `RequestHennaItemList` / SymbolMaker "Draw" → `HennaEquipList`: the dyes the
/// player's class may wear and currently holds the item for.
pub(crate) fn handle_item_list(world: &mut World, client_id: u32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    send(
        world,
        client_id,
        sp::henna_equip_list(adena(world, oid), &equip_henna_lines(world, oid)),
    );
}

/// `RequestHennaRemoveList` / SymbolMaker "Remove" → `HennaRemoveList`: every
/// worn dye, the premium slot's included. Java's two counts: the "max" is 4
/// while the premium slot holds a dye and 3 otherwise, and the "used" is that
/// max minus `getHennaEmptySlots()`.
pub(crate) fn handle_remove_list(world: &mut World, client_id: u32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let slots = slots_of(world, oid);
    let lines: Vec<sp::HennaRemoveLine> = slots
        .iter()
        .filter_map(|d| *d)
        .filter_map(|dye_id| world.data.hennas.get(dye_id))
        .map(|h| (h.dye_id, h.dye_item_id, h.cancel_count, h.cancel_fee))
        .collect();
    let max = if slots[3].is_some() { 4 } else { 3 };
    send(
        world,
        client_id,
        sp::henna_remove_list(
            adena(world, oid),
            max,
            max - empty_slots(world, oid),
            &lines,
        ),
    );
}

// --- per-dye previews -----------------------------------------------------

/// `RequestHennaItemInfo` → `HennaItemDrawInfo`: the current and "equip"
/// stat columns. Java's equip column is `getX() + getHennaValue(X)`, the
/// stat plus the **worn** dyes' total, not this candidate dye's bonus.
pub(crate) fn handle_item_info(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let Some(henna) = world.data.hennas.get(symbol_id).cloned() else {
        send_action_failed(world, client_id);
        return;
    };
    let class_id = class_id_of(world, oid);
    let Some(stats) = stat_preview(world, oid, 1) else {
        return;
    };
    send(
        world,
        client_id,
        sp::henna_item_draw_info(
            &henna,
            henna.is_allowed_class(class_id),
            adena(world, oid),
            &stats,
        ),
    );
}

/// `RequestHennaItemRemoveInfo` → `HennaItemRemoveInfo`: Java's equip column
/// is `getX() - getHennaValue(X)`, the stat minus **all** worn dyes.
pub(crate) fn handle_item_remove_info(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    if symbol_id == 0 {
        return;
    }
    let Some(henna) = world.data.hennas.get(symbol_id).cloned() else {
        send_action_failed(world, client_id);
        return;
    };
    let class_id = class_id_of(world, oid);
    let Some(stats) = stat_preview(world, oid, -1) else {
        return;
    };
    send(
        world,
        client_id,
        sp::henna_item_remove_info(
            henna.dye_id,
            henna.dye_item_id,
            henna.cancel_count,
            henna.cancel_fee,
            henna.is_allowed_class(class_id),
            adena(world, oid),
            &stats,
        ),
    );
}

// --- draw / remove --------------------------------------------------------

/// `RequestHennaEquip`: the slot gates, then the class / dye count / adena
/// checks and [`add_henna`]; on success the dyes and the fee are taken.
pub(crate) fn handle_equip(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let Some(henna) = world.data.hennas.get(symbol_id).cloned() else {
        send_action_failed(world, client_id);
        return;
    };
    let class_id = class_id_of(world, oid);
    if henna.is_premium {
        let premium = &world.cfg.premium;
        let open = (premium.henna_slot_for_all
            || crate::game_loop::admin::premium::has_premium_status(world, oid))
            && premium.henna_slot_enabled
            && class_level(class_id) > 1;
        if !open {
            send_action_failed(world, client_id);
            return;
        }
        if slots_of(world, oid)[3].is_some() {
            send(
                world,
                client_id,
                sp::system_message_with(sm_ids::NO_SLOT_EXISTS_TO_DRAW_THE_SYMBOL, &[]),
            );
            send_action_failed(world, client_id);
            return;
        }
    } else if empty_slots(world, oid) == 0 {
        send(
            world,
            client_id,
            sp::system_message_with(sm_ids::NO_SLOT_EXISTS_TO_DRAW_THE_SYMBOL, &[]),
        );
        send_action_failed(world, client_id);
        return;
    }
    let count = world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|i| i.count_of(henna.dye_item_id))
        .unwrap_or(0);
    let class_allowed = henna.is_allowed_class(class_id);
    let ok = class_allowed
        && count >= henna.wear_count
        && adena(world, oid) >= henna.wear_fee
        && add_henna(world, client_id, oid, &henna);
    if !ok {
        send(
            world,
            client_id,
            sp::system_message_with(sm_ids::THE_SYMBOL_CANNOT_BE_DRAWN, &[]),
        );
        // Java: a dye the class can't wear at all is an exploit attempt (the
        // client never offers it), on top of the cannot-draw notice.
        if !class_allowed && !is_gm(world, oid) {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                oid,
                &format!("Exploit attempt: player {oid} tryed to add a forbidden henna."),
            );
        }
        send_action_failed(world, client_id);
        return;
    }

    // Consume dyes + adena.
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&oid) {
        inv.remove_item(henna.dye_item_id, henna.wear_count);
        inv.remove_item(ADENA_ID, henna.wear_fee);
    }
    send_inventory_item_list(world, oid);
    // `destroyItemByItemId(…, sendMessage = true)` for the dyes; the fee
    // goes through `reduceAdena` on the inventory, which says nothing.
    if henna.wear_count > 0 {
        inventory::send_disappeared(world, client_id, henna.dye_item_id, henna.wear_count);
    }
    send(
        world,
        client_id,
        sp::henna_equip_list(adena(world, oid), &equip_henna_lines(world, oid)),
    );
    send(
        world,
        client_id,
        sp::system_message_with(sm_ids::THE_SYMBOL_HAS_BEEN_ADDED, &[]),
    );
}

/// `RequestHennaRemove`: the first slot (1-4) wearing this dye comes off
/// through [`remove_henna`] if the player holds the cancel fee — even where
/// `removeHenna` will not charge it.
pub(crate) fn handle_remove(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let slots = slots_of(world, oid);
    let Some(idx) = slots.iter().position(|s| *s == Some(symbol_id)) else {
        send_action_failed(world, client_id);
        return;
    };
    let fee = world.data.hennas.get(symbol_id).map_or(0, |h| h.cancel_fee);
    if adena(world, oid) >= fee {
        remove_henna(world, client_id, oid, idx + 1);
    } else {
        send(
            world,
            client_id,
            sp::system_message_with(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]),
        );
        send_action_failed(world, client_id);
    }
}

/// Java `Player.addHenna`: file the dye in the first slot it may take, start
/// its duration, grant its skills, and refresh `HennaInfo` + `UserInfo`.
///
/// Slot choice, unless `EnableAnyHennaAtPremiumSlot`: a premium dye skips
/// slots 1-3; slot 4 takes only a premium dye, and only while empty; a regular
/// dye that finds 1-3 full fails there.
pub(crate) fn add_henna(
    world: &mut World,
    client_id: u32,
    oid: i32,
    henna: &crate::data::henna_data::Henna,
) -> bool {
    let all_dyes = world.cfg.premium.henna_slot_all_dyes;
    let slots = slots_of(world, oid);
    let mut target = None;
    for i in 1..=4usize {
        if !all_dyes {
            if i == 4 {
                if slots[3].is_some() || !henna.is_premium {
                    return false;
                }
            } else if henna.is_premium {
                continue;
            }
        }
        if slots[i - 1].is_none() {
            target = Some(i);
            break;
        }
    }
    let Some(slot) = target else {
        return false;
    };
    if let Some(h) = world
        .objects
        .get_component_mut::<components::skills::HennaSlots>(&oid)
    {
        h.0[slot - 1] = Some(henna.dye_id);
    }
    if henna.duration > 0 {
        let now = commons::util::now_millis();
        let expiry = now + i64::from(henna.duration) * 60_000;
        if let Some(vars) = world
            .objects
            .get_component_mut::<components::player::PlayerVariables>(&oid)
        {
            vars.set_long(&duration_var(slot), expiry);
        }
        schedule_expiry(world, oid, slot, henna.dye_id, expiry, now);
    }
    grant_skills(world, oid, henna);
    apply_henna_change(world, client_id, oid);
    true
}

/// Arm the `HennaDurationTask` of the dye in `slot`, due at `expiry_ms`.
fn schedule_expiry(
    world: &mut World,
    oid: i32,
    slot: usize,
    dye_id: i32,
    expiry_ms: i64,
    now: i64,
) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(expiry_ms - now),
        ScheduledTask::HennaExpire {
            object_id: oid,
            slot,
            dye_id,
            expiry_ms,
        },
    );
}

/// `restoreHenna`'s tasks: one `HennaDurationTask` per worn timed dye, due
/// when its `HennaDuration<slot>` runs out (at once when the variable is
/// missing, as Java reads it as "now").
pub(crate) fn schedule_worn_expiries(world: &mut World, oid: i32, now: i64) {
    for (i, dye_id) in slots_of(world, oid).into_iter().enumerate() {
        let slot = i + 1;
        let Some(dye_id) = dye_id else {
            continue;
        };
        if world
            .data
            .hennas
            .get(dye_id)
            .is_none_or(|h| h.duration <= 0)
        {
            continue;
        }
        let expiry = world
            .objects
            .get_component::<components::player::PlayerVariables>(&oid)
            .map_or(now, |v| v.get_long(&duration_var(slot), now));
        schedule_expiry(world, oid, slot, dye_id, expiry, now);
    }
}

/// `HennaDurationTask.run`: `removeHenna(slot)`. A task whose draw is gone —
/// removed, replaced, or another class's set worn since — does nothing, as
/// Java cancels it.
pub(crate) fn henna_expired(world: &mut World, oid: i32, slot: usize, dye_id: i32, expiry_ms: i64) {
    if !(1..=4).contains(&slot) || slots_of(world, oid)[slot - 1] != Some(dye_id) {
        return;
    }
    let same_draw = world
        .objects
        .get_component::<components::player::PlayerVariables>(&oid)
        .is_some_and(|v| v.get_long(&duration_var(slot), expiry_ms) == expiry_ms);
    if !same_draw {
        return;
    }
    // The task fires on the tick, which `ms_to_ticks` may round a little
    // ahead of the wall clock `remove_henna` reads; Java's task runs at the
    // expiry itself, so its time left is never positive. Drop the variable
    // first, so the removal always counts as run out (no fee, no dyes back).
    if let Some(vars) = world
        .objects
        .get_component_mut::<components::player::PlayerVariables>(&oid)
    {
        vars.remove(&duration_var(slot));
    }
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, oid) {
        remove_henna(world, client_id, oid, slot);
    }
}

/// Java `Player.removeHenna(slot)`, slot 1-4:
/// - the slot empties and `HennaInfo` + `UserInfo` go out;
/// - unless it was a timed dye whose time ran out: the cancel fee is charged
///   (not for the premium slot of a non-premium account, and only if the
///   adena is there — `reduceAdena` refuses otherwise) and the cancel count of
///   dyes comes back;
/// - "The symbol has been deleted", the duration variable goes, and the
///   dye's skills come off.
pub(crate) fn remove_henna(world: &mut World, client_id: u32, oid: i32, slot: usize) -> bool {
    if !(1..=4).contains(&slot) {
        return false;
    }
    let Some(dye_id) = slots_of(world, oid)[slot - 1] else {
        return false;
    };
    if let Some(h) = world
        .objects
        .get_component_mut::<components::skills::HennaSlots>(&oid)
    {
        h.0[slot - 1] = None;
    }
    apply_henna_change(world, client_id, oid);
    let Some(henna) = world.data.hennas.get(dye_id).cloned() else {
        return true;
    };

    let now = commons::util::now_millis();
    let time_left = world
        .objects
        .get_component::<components::player::PlayerVariables>(&oid)
        .map_or(now, |v| v.get_long(&duration_var(slot), now))
        - now;
    let mut bag_changed = false;
    if henna.duration < 0 || time_left > 0 {
        let charges = henna.cancel_fee > 0
            && (crate::game_loop::admin::premium::has_premium_status(world, oid) || slot != 4);
        if charges
            && adena(world, oid) >= henna.cancel_fee
            && let Some(inv) = world.objects.get_component_mut::<Inventory>(&oid)
        {
            inv.remove_item(ADENA_ID, henna.cancel_fee);
            bag_changed = true;
        }
        if henna.cancel_count > 0 {
            inventory::add_inventory_item(world, oid, henna.dye_item_id, henna.cancel_count);
            bag_changed = true;
            send(
                world,
                client_id,
                sp::system_message_with(
                    sm_ids::YOU_HAVE_EARNED_S2_S1_S,
                    &[
                        SmParam::ItemName(henna.dye_item_id),
                        SmParam::Long(henna.cancel_count),
                    ],
                ),
            );
        }
    }
    if bag_changed {
        send_inventory_item_list(world, oid);
    }
    send(
        world,
        client_id,
        sp::system_message_with(sm_ids::THE_SYMBOL_HAS_BEEN_DELETED, &[]),
    );
    if henna.duration > 0
        && let Some(vars) = world
            .objects
            .get_component_mut::<components::player::PlayerVariables>(&oid)
    {
        vars.remove(&duration_var(slot));
    }
    revoke_skills(world, oid, &henna);
    true
}

/// The `(id, level)`s a dye grants that `SkillData` knows.
fn dye_skills(world: &World, henna: &crate::data::henna_data::Henna) -> Vec<(i32, i32)> {
    henna
        .skills
        .iter()
        .copied()
        .filter(|&(id, level)| world.data.skill_data.get(id, level).is_some())
        .collect()
}

/// `addSkill(skill, false)` for each of the dye's skills; their passive
/// stats come with the pump.
fn grant_skills(world: &mut World, oid: i32, henna: &crate::data::henna_data::Henna) {
    let skills = dye_skills(world, henna);
    if skills.is_empty() {
        return;
    }
    if let Some(o) = world
        .objects
        .get_component_mut::<components::skills::OptionSkills>(&oid)
    {
        o.0.extend(skills);
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
}

/// `removeSkill(skill, false)` for each of the dye's skills, its pump buff
/// included (the pump only manages buffs whose skill is still known).
fn revoke_skills(world: &mut World, oid: i32, henna: &crate::data::henna_data::Henna) {
    let ids: Vec<i32> = henna.skills.iter().map(|&(id, _)| id).collect();
    if ids.is_empty() {
        return;
    }
    if let Some(o) = world
        .objects
        .get_component_mut::<components::skills::OptionSkills>(&oid)
    {
        for id in &ids {
            o.0.remove(id);
        }
    }
    // `recalculateStats(true)`'s copy of the old maps, from before the pump
    // buffs go, so `broadcastModifiedStats` sees their stats leave.
    let before = crate::game_loop::character::player_info::stat_snapshot(world, oid);
    crate::game_loop::stats::context::with_stat_ctx(world, oid, |ctx| {
        for &id in &ids {
            ctx.remove(id);
        }
    });
    crate::game_loop::skills::effects::recompute_max_vitals(world, oid);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives_since(world, oid, before);
}

/// `restoreHenna`'s `addSkill` for every worn dye — enter-world, before the
/// skill list is re-sent.
pub(crate) fn grant_worn_skills(world: &mut World, oid: i32) {
    for dye_id in slots_of(world, oid).into_iter().flatten() {
        if let Some(henna) = world.data.hennas.get(dye_id).cloned() {
            grant_skills(world, oid, &henna);
        }
    }
}

/// The class switch: the outgoing set's skills come off (`setActiveClass`
/// drops every skill) and the incoming set's go on (`restoreHenna`).
pub(crate) fn swap_worn_skills(world: &mut World, oid: i32, outgoing: &[(i32, i32)]) {
    for &(_, dye_id) in outgoing {
        if let Some(henna) = world.data.hennas.get(dye_id).cloned() {
            revoke_skills(world, oid, &henna);
        }
    }
    grant_worn_skills(world, oid);
}

// --- shared -----------------------------------------------------------------

/// Build the `HennaInfo` payload. Split out from [`send_henna_info`] so the
/// enter-world burst can send the *real* panel straight from the `Entering`
/// bundle, before the player is in the world store (Java sends `HennaInfo`
/// inside the burst, ahead of the welcome message).
///
/// Java's fields: the slot count is `3 - getHennaEmptySlots()`; the list holds
/// slots 1-3; the premium slot follows with its time left in seconds (see
/// [`seconds_left`]).
pub(crate) fn henna_info_packet(
    world: &World,
    class_id: i32,
    slots: &components::skills::HennaSlots,
    variables: &components::player::PlayerVariables,
) -> Vec<u8> {
    let data = &world.data;
    let sums = data.hennas.stat_sums(&slots.0);
    let wire = HENNA_STAT_ORDER.map(|s| sums.get(s) as i16);
    let allowed = |id: i32| {
        data.hennas
            .get(id)
            .is_some_and(|hn| hn.is_allowed_class(class_id))
    };
    let dyes: Vec<(i32, bool)> = slots.dye_ids().map(|id| (id, allowed(id))).collect();
    let premium = slots.premium().map(|id| {
        let mut time_left = data.hennas.get(id).map_or(-1, |h| h.duration);
        if time_left > 0 {
            let now = commons::util::now_millis();
            time_left = seconds_left(variables.get_long(&duration_var(4), now), now);
        }
        (id, time_left, allowed(id))
    });
    sp::henna_info(wire, 3 - empty_slots_for(class_id, slots), &dyes, premium)
}

/// The premium dye's time left in whole seconds, never negative. Java casts
/// the milliseconds to `int` before dividing, so past ~24.8 days it wraps;
/// the port divides first.
pub(crate) fn seconds_left(expiry_ms: i64, now: i64) -> i32 {
    i32::try_from((expiry_ms - now).max(0) / 1000).unwrap_or(i32::MAX)
}

/// `HennaInfo` — the worn-dye panel. Sent after any dye change (the
/// enter-world copy goes out through [`henna_info_packet`]).
pub(crate) fn send_henna_info(world: &World, client_id: u32, oid: i32) {
    let class_id = class_id_of(world, oid);
    let slots = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .cloned()
        .unwrap_or_default();
    let empty = components::player::PlayerVariables::default();
    let variables = world
        .objects
        .get_component::<components::player::PlayerVariables>(&oid)
        .unwrap_or(&empty);
    let pkt = henna_info_packet(world, class_id, &slots, variables);
    send(world, client_id, pkt);
}

/// Recompute `BaseStats` through [`crate::model::stat_finalize::compose_base_stats`],
/// re-run the finalizers + max-HP/MP, then push `UserInfo` + `HennaInfo` to the
/// owner (Java `addHenna`/`removeHenna`'s `recalcHennaStats` +
/// `broadcastUserInfo(BASE_STATS, …)`).
pub(crate) fn apply_henna_change(world: &mut World, client_id: u32, oid: i32) {
    let (class_id, base_class_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| (p.class_id, p.base_class_id))
        .unwrap_or((0, 0));
    let t = world
        .data
        .player_templates
        .get_or_base(class_id, base_class_id)
        .cloned()
        .unwrap_or_default();
    // Through the shared composition, so a worn armor set's flat bonus is not
    // dropped by a dye redraw (this path used to sum template + hennas only).
    let composed = crate::model::stat_finalize::compose_base_stats(world, oid);

    if let Some((player, mut base, mods, inventory, mut vitals, mut speeds, mut combat)) =
        world.objects.get_many_mut::<(
            &Player,
            &mut components::stats::BaseStats,
            &components::stats::StatModifiers,
            &Inventory,
            &mut components::stats::Vitals,
            &mut components::stats::Speeds,
            &mut components::stats::CombatStats,
        )>(&oid)
    {
        if let Some(composed) = composed {
            *base = composed;
        }
        player.recalculate_stats(
            &world.data,
            &base,
            mods,
            inventory,
            &mut speeds,
            &mut combat,
        );
        vitals.max_hp = crate::model::max_vitals::calc_max_hp(
            &world.data,
            &t,
            &base,
            player.level,
            Some(inventory),
            mods,
        ) as i32;
        vitals.max_mp = crate::model::max_vitals::calc_max_mp(
            &world.data,
            &t,
            &base,
            player.level,
            Some(inventory),
            mods,
        ) as i32;
        vitals.cur_hp = vitals.cur_hp.min(vitals.max_hp as f64);
        vitals.cur_mp = vitals.cur_mp.min(vitals.max_mp as f64);
    }

    // `HennaInfo` first, then `broadcastUserInfo`, as `addHenna`/`removeHenna`
    // send them.
    send_henna_info(world, client_id, oid);
    super::player_info::broadcast_user_info_of(
        world,
        oid,
        &[
            crate::enums::UserInfoType::BaseStats,
            crate::enums::UserInfoType::MaxHpCpMp,
            crate::enums::UserInfoType::Stats,
            crate::enums::UserInfoType::Speed,
        ],
    );
}

fn equip_henna_lines(world: &World, oid: i32) -> Vec<sp::HennaLine> {
    let class_id = class_id_of(world, oid);
    world
        .data
        .hennas
        .list_for_class(class_id)
        .iter()
        .filter(|h| {
            world
                .objects
                .get_component::<Inventory>(&oid)
                .is_some_and(|inv| inv.count_of(h.dye_item_id) > 0)
        })
        .map(|h| {
            (
                h.dye_id,
                h.dye_item_id,
                h.wear_count,
                h.wear_fee,
                true,
                h.duration,
            )
        })
        .collect()
}

/// The eight `(getX(), getX() + sign · getHennaValue(X))` pairs in
/// [`HENNA_STAT_ORDER`]. `getX()` (`BaseStats`) already includes worn henna.
fn stat_preview(world: &World, oid: i32, sign: i32) -> Option<StatPreview> {
    let base = world
        .objects
        .get_component::<components::stats::BaseStats>(&oid)
        .copied()?;
    let slots = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .map(|h| h.0)
        .unwrap_or_default();
    let worn = world.data.hennas.stat_sums(&slots);
    Some(HENNA_STAT_ORDER.map(|s| (base.get(s), (base.get(s) + sign * worn.get(s)) as i16)))
}

/// Java `Player.setClassId`'s "Remove class permitted hennas" block: slots 1-4,
/// each dye the **new** class may not wear goes through the full
/// [`remove_henna`] — refund, fee and messages included. Returns whether
/// anything came off.
pub(crate) fn drop_hennas_the_class_cannot_wear(world: &mut World, oid: i32) -> bool {
    let class_id = class_id_of(world, oid);
    let client_id = crate::game_loop::helpers::client_for_player(world, oid).unwrap_or(0);
    let mut removed = false;
    for slot in 1..=4usize {
        let Some(dye_id) = slots_of(world, oid)[slot - 1] else {
            continue;
        };
        let allowed = world
            .data
            .hennas
            .get(dye_id)
            .is_some_and(|h| h.is_allowed_class(class_id));
        if !allowed {
            removed |= remove_henna(world, client_id, oid, slot);
        }
    }
    removed
}
