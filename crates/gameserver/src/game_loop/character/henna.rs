//! Henna / dye symbols (G16) — port of the `RequestHenna*` packet family +
//! `Player.addHenna`/`removeHenna`/`getHennaEmptySlots` + the SymbolMaker NPC
//! bypass. A worn dye's six base-stat bonuses are folded into `BaseStats` (see
//! `Player::from_char`), so drawing/removing one recomputes `BaseStats =
//! template + henna` and re-runs the stat finalizers.
//!
//! Interlude hennas are permanent (`duration = -1`), so the timed-henna
//! scheduler + `HennaDuration` character variables are out of scope; dye
//! `<skill>` grants (none on Interlude dyes) are likewise skipped.

use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::character::inventory::{adena, send_inventory_item_list};
use crate::game_loop::helpers::class_level;
use crate::game_loop::helpers::{player_of, send_to_client as send};
use crate::model::Player;
use crate::model::components;

use crate::model::inventory::Inventory;
use crate::network::server_packets::{self as sp, HENNA_STAT_ORDER, SmParam, StatPreview, sm_ids};
use crate::world::World;

/// `Player.getHennaEmptySlots`: 2 slots at class level 1, 3 at level ≥ 2, 0 at
/// base class — minus the worn dyes.
fn empty_slots(world: &World, oid: i32) -> i32 {
    let Some(class_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.class_id)
    else {
        return 0;
    };
    let total = match class_level(world, class_id) {
        1 => 2,
        n if n > 1 => 3,
        _ => 0,
    };
    let worn = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .map(|h| h.worn() as i32)
        .unwrap_or(0);
    (total - worn).max(0)
}

/// `player.getPlayerClass().level()`, the key `Henna.isAllowedClass` matches.
fn class_level_of(world: &World, oid: i32) -> i32 {
    let class_id = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.class_id)
        .unwrap_or(0);
    class_level(world, class_id)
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

/// `RequestHennaRemoveList` / SymbolMaker "Remove" → `HennaRemoveList`: the
/// worn dyes.
pub(crate) fn handle_remove_list(world: &mut World, client_id: u32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let worn = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .map(|h| h.0)
        .unwrap_or_default();
    let lines: Vec<sp::HennaRemoveLine> = worn
        .iter()
        .filter_map(|d| *d)
        .filter_map(|dye_id| world.data.hennas.get(dye_id))
        .map(|h| (h.dye_id, h.dye_item_id, h.cancel_count, h.cancel_fee))
        .collect();
    send(
        world,
        client_id,
        sp::henna_remove_list(adena(world, oid), lines.len() as i32, &lines),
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
        return;
    };
    let class_level = class_level_of(world, oid);
    let Some(stats) = stat_preview(world, oid, 1) else {
        return;
    };
    send(
        world,
        client_id,
        sp::henna_item_draw_info(
            &henna,
            henna.is_allowed_class(class_level),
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
        return;
    };
    let class_level = class_level_of(world, oid);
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
            henna.is_allowed_class(class_level),
            adena(world, oid),
            &stats,
        ),
    );
}

// --- draw / remove --------------------------------------------------------

/// `RequestHennaEquip`: draw the dye onto the first empty slot (class / count /
/// adena / free-slot gates), consuming the dyes + fee.
pub(crate) fn handle_equip(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    if empty_slots(world, oid) == 0 {
        send(
            world,
            client_id,
            sp::system_message_with(sm_ids::NO_SLOT_EXISTS_TO_DRAW_THE_SYMBOL, &[]),
        );
        return;
    }
    let Some(henna) = world.data.hennas.get(symbol_id).cloned() else {
        return;
    };
    let class_level = class_level_of(world, oid);
    let count = world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|i| i.count_of(henna.dye_item_id))
        .unwrap_or(0);
    let class_allowed = henna.is_allowed_class(class_level);
    let ok = class_allowed && count >= henna.wear_count && adena(world, oid) >= henna.wear_fee;
    if !ok {
        send(
            world,
            client_id,
            sp::system_message_with(sm_ids::THE_SYMBOL_CANNOT_BE_DRAWN, &[]),
        );
        // Java: a dye the class can't wear at all is an exploit attempt (the
        // client never offers it), on top of the cannot-draw notice.
        if !class_allowed {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                oid,
                &format!("Exploit attempt: player {oid} tryed to add a forbidden henna."),
            );
        }
        return;
    }

    // Assign the first empty slot.
    let Some(slot) = world
        .objects
        .get_component_mut::<components::skills::HennaSlots>(&oid)
        .and_then(|h| {
            let idx = h.0.iter().position(|s| s.is_none())?;
            h.0[idx] = Some(henna.dye_id);
            Some(idx)
        })
    else {
        return;
    };
    let _ = slot;

    // Consume dyes + adena.
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&oid) {
        inv.remove_item(henna.dye_item_id, henna.wear_count);
        inv.remove_item(ADENA_ID, henna.wear_fee);
    }

    apply_henna_change(world, client_id, oid);
    send_inventory_item_list(world, oid);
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

/// `RequestHennaRemove`: erase the worn dye with this id (adena-fee gated),
/// refunding its cancel count of dyes.
pub(crate) fn handle_remove(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    // Find the slot holding this dye.
    let slot = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .and_then(|h| h.0.iter().position(|s| *s == Some(symbol_id)));
    let Some(slot) = slot else { return };
    let Some(henna) = world.data.hennas.get(symbol_id).cloned() else {
        return;
    };

    if adena(world, oid) < henna.cancel_fee {
        send(
            world,
            client_id,
            sp::system_message_with(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]),
        );
        return;
    }

    // Clear the slot.
    if let Some(h) = world
        .objects
        .get_component_mut::<components::skills::HennaSlots>(&oid)
    {
        h.0[slot] = None;
    }
    // Charge the cancel fee, refund the cancel count of dyes.
    if henna.cancel_fee > 0
        && let Some(inv) = world.objects.get_component_mut::<Inventory>(&oid)
    {
        inv.remove_item(ADENA_ID, henna.cancel_fee);
    }
    if henna.cancel_count > 0 {
        inventory::add_inventory_item(world, oid, henna.dye_item_id, henna.cancel_count);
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

    apply_henna_change(world, client_id, oid);
    send_inventory_item_list(world, oid);
    send(
        world,
        client_id,
        sp::system_message_with(sm_ids::THE_SYMBOL_HAS_BEEN_DELETED, &[]),
    );
}

// --- shared -----------------------------------------------------------------

/// Build the `HennaInfo` payload from a slot set. Split out from
/// [`send_henna_info`] so the enter-world burst can send the *real* panel
/// straight from the `Entering` bundle, before the player is in the world store
/// (Java sends `HennaInfo` inside the burst, ahead of the welcome message).
pub(crate) fn henna_info_packet(
    data: &crate::data::GameData,
    class_level: i32,
    slots: &components::skills::HennaSlots,
) -> Vec<u8> {
    let sums = data.hennas.stat_sums(&slots.0);
    let wire = HENNA_STAT_ORDER.map(|s| sums.get(s) as i16);
    let dyes: Vec<(i32, bool)> = slots
        .dye_ids()
        .map(|id| {
            (
                id,
                data.hennas
                    .get(id)
                    .is_some_and(|hn| hn.is_allowed_class(class_level)),
            )
        })
        .collect();
    sp::henna_info(wire, slots.worn() as i32, &dyes)
}

/// `HennaInfo` — the worn-dye panel. Sent after any dye change (the
/// enter-world copy goes out through [`henna_info_packet`]).
pub(crate) fn send_henna_info(world: &World, client_id: u32, oid: i32) {
    let class_level = class_level_of(world, oid);
    let slots = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .cloned()
        .unwrap_or_default();
    let pkt = henna_info_packet(&world.data, class_level, &slots);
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

    super::player_info::send_user_info(world, oid);
    send_henna_info(world, client_id, oid);
}

fn equip_henna_lines(world: &World, oid: i32) -> Vec<sp::HennaLine> {
    let class_level = class_level_of(world, oid);
    world
        .data
        .hennas
        .list_for_class(class_level)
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

/// Java `Player.setClassId`'s "Remove class permitted hennas" block: a dye the
/// **new** class may not wear comes off on a class change.
///
/// Java drops it outright — no refund, no `removeHenna` fee path — because the
/// character never chose to remove it. Returns whether anything was taken off,
/// so the caller can skip a redundant stat recompute.
pub(crate) fn drop_hennas_the_class_cannot_wear(world: &mut World, oid: i32) -> bool {
    let Some(class_level) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| class_level(world, p.class_id))
    else {
        return false;
    };
    let slots = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .map(|h| h.0)
        .unwrap_or_default();
    let mut removed = false;
    for (i, dye) in slots.iter().enumerate() {
        let Some(dye_id) = *dye else { continue };
        let allowed = world
            .data
            .hennas
            .get(dye_id)
            .is_some_and(|h| h.is_allowed_class(class_level));
        if !allowed
            && let Some(h) = world
                .objects
                .get_component_mut::<components::skills::HennaSlots>(&oid)
        {
            h.0[i] = None;
            removed = true;
        }
    }
    removed
}
