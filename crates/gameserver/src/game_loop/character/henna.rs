//! Henna / dye patterns (G16) — port of the Essence `RequestNewHenna*` and
//! `RequestHenna*` packet families + `Player.addHenna`/`removeHenna`/
//! `getHennaEmptySlots` + the SymbolMaker NPC bypass. A worn dye's six
//! base-stat bonuses are folded into `BaseStats` (see `Player::from_char`), so
//! drawing/removing one recomputes `BaseStats = template + henna` and re-runs
//! the stat finalizers.
//!
//! Essence draws and removes through the four-slot `NewHenna` window (the old
//! 0x6F/0x72 draw/remove requests are null handlers), paying the fee in adena
//! or L-Coin. A dye's `<skill>` grants ride along while it is worn, session
//! only, like armor-set skills. Every dye on this dist is permanent (no
//! `<duration>`), so the timed-henna scheduler + `HennaDuration` variables
//! stay out of scope.
//!
//! The dye potentials (`HennaPoten`, `RequestNewHennaPoten*`) are per
//! character, not per class: each slot picks one of its four potentials,
//! whose skill applies at the slot's active step. Enchanting fills exp toward
//! the next level, paid per try and capped by a daily count that the daily
//! reset refills and an item can refill early; unlocking a step is free.
//! Ported as written, quirks included:
//! - Unlocking a step charges nothing and always succeeds; the client's fee
//!   item is read and ignored.
//! - With the dist's one fee step the daily step never moves. With more,
//!   Java advances the step for the reply only (the setter is commented
//!   out) and zeroes the count.
//! - The daily reset refills the count but never clears the resets bought,
//!   so the reset counter the panel shows only grows.
//! - At level 30 the exp tops out at the table's 2500, which makes the
//!   active step the full level — but the skills are re-applied only on a
//!   level-up, so that last step lands at the next select, unlock or login.
//!
//! A worn dye also composes (`RequestNewHennaCompose`) into the next one of
//! its line, for adena and a material, at the combination's chance; a
//! failure leaves the failure dye, on this dist always the same one. The
//! swap is Java's `removeHenna(slot, false)` + `addHenna`, so a composed dye
//! keeps its slot, refunds nothing and announces the deletion.

use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::game_loop::character::inventory::{self, adena};
use crate::game_loop::helpers::{
    class_level, player_of, player_var_int, send_action_failed, send_sm_bare_to_client,
    send_sm_to_client, send_to_client as send, send_to_player, set_player_var_int,
    skill_list_packet, unset_player_var,
};
use crate::model::Player;
use crate::model::components;
use crate::model::components::player::{
    DYE_POTENTIAL_DAILY_COUNT, DYE_POTENTIAL_DAILY_COUNT_ENCHANT_RESET, DYE_POTENTIAL_DAILY_STEP,
};
use crate::model::components::skills::{HENNA_SLOT_COUNT, HennaPotentials, HennaSlots, SkillBook};
use crate::model::components::stats::StatModifiers;
use crate::model::inventory::Inventory;
use crate::model::stats::Stat;
use crate::network::server_packets::{self as sp, HENNA_STAT_ORDER, SmParam, StatPreview, sm_ids};
use crate::world::World;
use commons::network::PacketReader;

/// `Player.getAvailableHennaSlots`: the `HENNA_SLOTS_AVAILABLE` stat over a
/// base of 4. Expanded Potential of Dyes (45269) makes it 5, one more than
/// Java's slot array holds.
pub(crate) fn available_slots_for(mods: Option<&StatModifiers>) -> i32 {
    let base = HENNA_SLOT_COUNT as f64;
    mods.map_or(base, |m| {
        crate::model::stat_finalize::finalize(m, Stat::HennaSlotsAvailable, base)
    }) as i32
}

fn available_slots(world: &World, oid: i32) -> i32 {
    available_slots_for(world.objects.get_component::<StatModifiers>(&oid))
}

/// `Player.getHennaEmptySlots`: 2 slots at class level 1, every available slot
/// past it, 0 at base class — minus the worn dyes.
fn empty_slots_for(class_level: i32, available: i32, slots: &HennaSlots) -> i32 {
    let total = match class_level {
        1 => 2,
        n if n > 1 => available,
        _ => 0,
    };
    (total - slots.worn() as i32).max(0)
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

fn slots_of(world: &World, oid: i32) -> HennaSlots {
    world
        .objects
        .get_component::<HennaSlots>(&oid)
        .cloned()
        .unwrap_or_default()
}

// --- windows (SymbolMaker "Draw"/"Remove", the NewHenna panel) -------------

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

/// `RequestHennaRemoveList` / SymbolMaker "Remove" → the empty
/// `HennaRemoveList`.
pub(crate) fn handle_remove_list(world: &mut World, client_id: u32) {
    if player_of(world, client_id).is_none() {
        return;
    }
    send(world, client_id, sp::henna_remove_list());
}

/// `RequestNewHennaList` → `NewHennaList(sendType 0)`.
pub(crate) fn handle_new_henna_list(world: &mut World, client_id: u32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    send_new_henna_list(world, client_id, oid, 0);
}

/// `NewHennaList(player, sendType)`. The dye column is the slot's own,
/// unlike `getHenna(slot)` it ignores the available-slot count.
fn send_new_henna_list(world: &mut World, client_id: u32, oid: i32, send_type: u8) {
    let slots = slots_of(world, oid);
    let potentials = potentials_of(world, oid);
    let max_exp = world.data.henna_potential.max_poten_exp;
    let lines: Vec<sp::HennaPotenLine> = slots
        .0
        .iter()
        .zip(&potentials.0)
        .map(|(dye, p)| poten_line(dye.unwrap_or(0), p, max_exp))
        .collect();
    let pkt = sp::new_henna_list(
        send_type,
        daily_of(world, oid),
        &world.data.henna_potential.enchant_reset,
        &lines,
        available_slots(world, oid),
    );
    send(world, client_id, pkt);
}

// --- per-dye previews -----------------------------------------------------

/// `RequestHennaItemInfo` → `HennaItemDrawInfo`: the current stats and the
/// stats with this dye's bonus added.
pub(crate) fn handle_item_info(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let Some(henna) = world.data.hennas.get(symbol_id).cloned() else {
        send_action_failed(world, client_id);
        return;
    };
    let Some(stats) = stat_preview(world, oid, &henna, 1) else {
        return;
    };
    let allowed = henna.is_allowed_class(class_level_of(world, oid));
    send(
        world,
        client_id,
        sp::henna_item_draw_info(&henna, allowed, adena(world, oid), &stats),
    );
}

/// `RequestHennaItemRemoveInfo` → `HennaItemRemoveInfo` for any dye id.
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
    send_remove_info(world, client_id, oid, &henna);
}

/// `RequestNewHennaUnequipInfo` → `HennaItemRemoveInfo`, but only for a dye
/// the player wears.
pub(crate) fn handle_new_henna_unequip_info(world: &mut World, client_id: u32, dye_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    if dye_id == 0 {
        return;
    }
    let worn = slots_of(world, oid).0.contains(&Some(dye_id));
    let Some(henna) = worn
        .then(|| world.data.hennas.get(dye_id).cloned())
        .flatten()
    else {
        send_action_failed(world, client_id);
        return;
    };
    send_remove_info(world, client_id, oid, &henna);
}

/// `HennaItemRemoveInfo`: the current stats and the stats with this dye's
/// bonus taken off.
fn send_remove_info(
    world: &World,
    client_id: u32,
    oid: i32,
    henna: &crate::data::henna_data::Henna,
) {
    let Some(stats) = stat_preview(world, oid, henna, -1) else {
        return;
    };
    let allowed = henna.is_allowed_class(class_level_of(world, oid));
    send(
        world,
        client_id,
        sp::henna_item_remove_info(henna, allowed, adena(world, oid), &stats),
    );
}

// --- draw / remove --------------------------------------------------------

/// `RequestNewHennaEquip`: draw the dye item `item_oid` into `slot`, paying
/// with `cost_item_id` (adena or L-Coin).
///
/// Java's gate accepts either currency — `adena ≥ fee || L-Coin ≥ L-Coin
/// fee` — and then charges whichever the client named, ignoring a failed
/// charge; that is ported as is. Java's L-Coin read NPEs (and drops the
/// packet) for a player holding none whose adena falls short; here such a
/// player gets the ordinary refusal.
pub(crate) fn handle_new_henna_equip(
    world: &mut World,
    client_id: u32,
    slot: i32,
    item_oid: i32,
    cost_item_id: i32,
) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let wire_slot = slot as u8;
    if empty_slots_for(
        class_level_of(world, oid),
        available_slots(world, oid),
        &slots_of(world, oid),
    ) == 0
    {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_MAKE_A_PATTERN);
        send_action_failed(world, client_id);
        return;
    }
    let Some(item_id) = inventory::item_id_of(world, oid, item_oid) else {
        send_action_failed(world, client_id);
        send(world, client_id, sp::new_henna_equip(wire_slot, 0, false));
        return;
    };
    let Some(henna) = world.data.hennas.by_item_id(item_id).cloned() else {
        send_action_failed(world, client_id);
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_MAKE_A_PATTERN);
        return;
    };
    let allowed = henna.is_allowed_class(class_level_of(world, oid));
    let dyes = inventory::count_of(world, oid, henna.dye_item_id);
    let can_pay = adena(world, oid) >= henna.wear_fee
        || inventory::count_of(world, oid, LCOIN_ID) >= henna.l2coin_fee;
    if allowed && dyes >= henna.wear_count && can_pay && add_henna(world, oid, slot, &henna) {
        let fee = match cost_item_id {
            ADENA_ID => henna.wear_fee,
            LCOIN_ID => henna.l2coin_fee,
            _ => 0,
        };
        inventory::destroy_item_by_item_id(
            world,
            client_id,
            oid,
            henna.dye_item_id,
            henna.wear_count,
            true,
        );
        inventory::destroy_item_by_item_id(world, client_id, oid, cost_item_id, fee, true);
        send(
            world,
            client_id,
            sp::new_henna_equip(wire_slot, henna.dye_id, true),
        );
        super::player_info::send_user_info(world, oid);
        return;
    }
    send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_MAKE_A_PATTERN);
    let is_gm = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.is_gm(&world.data));
    if !is_gm && !allowed {
        // Java: a dye the class can't wear at all is an exploit attempt (the
        // client never offers it), on top of the cannot-draw notice.
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            oid,
            &format!("Exploit attempt: player {oid} tryed to add a forbidden henna."),
        );
    }
    send_action_failed(world, client_id);
    send(
        world,
        client_id,
        sp::new_henna_equip(wire_slot, henna.dye_id, false),
    );
}

/// `RequestNewHennaUnequip`: erase the dye in `slot`, paying the cancel fee in
/// `cost_item_id` (adena or L-Coin). Java's `destroyItemByItemId` refuses a
/// count of 0 for anything but adena, so another cost item never succeeds.
pub(crate) fn handle_new_henna_unequip(
    world: &mut World,
    client_id: u32,
    slot: i32,
    cost_item_id: i32,
) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    if slot > HENNA_SLOT_COUNT as i32 {
        return;
    }
    let wire_slot = slot as u8;
    let henna = (slot >= 1)
        .then(|| slots_of(world, oid).0[(slot - 1) as usize])
        .flatten()
        .and_then(|dye| world.data.hennas.get(dye).cloned());
    let Some(henna) = henna else {
        send_action_failed(world, client_id);
        send(world, client_id, sp::new_henna_unequip(wire_slot, false));
        return;
    };
    let fee = match cost_item_id {
        ADENA_ID => henna.cancel_fee,
        LCOIN_ID => henna.cancel_l2coin_fee,
        _ => 0,
    };
    if inventory::destroy_item_by_item_id(world, client_id, oid, cost_item_id, fee, false) {
        remove_henna(world, oid, slot, true);
        send(world, client_id, sp::new_henna_unequip(wire_slot, true));
        super::player_info::send_user_info(world, oid);
        return;
    }
    match cost_item_id {
        ADENA_ID => send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA_TO_REGISTER_THE_ITEM,
        ),
        LCOIN_ID => send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_L2_COINS_ADD_MORE_L2_COINS_AND_TRY_AGAIN,
        ),
        _ => {}
    }
    send_action_failed(world, client_id);
    send(world, client_id, sp::new_henna_unequip(wire_slot, false));
}

/// `Player.addHenna(slotId, henna)`: fill an empty slot, recompute, grant the
/// dye's skills above the level already held. Java indexes the slot array
/// unchecked; a slot below 1 is refused here, and so is a fifth slot that
/// `getAvailableHennaSlots` allows but the four-slot array throws on.
fn add_henna(
    world: &mut World,
    oid: i32,
    slot: i32,
    henna: &crate::data::henna_data::Henna,
) -> bool {
    if !(1..=available_slots(world, oid)).contains(&slot) {
        return false;
    }
    let filled = world
        .objects
        .get_component_mut::<HennaSlots>(&oid)
        .is_some_and(|h| {
            h.0.get_mut((slot - 1) as usize)
                .is_some_and(|cell| cell.is_none() && cell.replace(henna.dye_id).is_none())
        });
    if !filled {
        return false;
    }
    refresh_henna_skills(world, oid);
    recalc_henna_stats(world, oid);
    true
}

/// `Player.removeHenna(slot, restoreDye)`: clear the slot, recompute, refund
/// the cancel count of dyes, announce the deletion, and drop the dye's skills.
///
/// Java's refund goes straight into the inventory with no `InventoryUpdate`;
/// one is sent here so the client's bag matches.
fn remove_henna(world: &mut World, oid: i32, slot: i32, restore_dye: bool) -> bool {
    if !(1..=HENNA_SLOT_COUNT as i32).contains(&slot) {
        return false;
    }
    let Some(dye_id) = world
        .objects
        .get_component_mut::<HennaSlots>(&oid)
        .and_then(|h| h.0[(slot - 1) as usize].take())
    else {
        return false;
    };
    recalc_henna_stats(world, oid);
    let client_id = crate::game_loop::helpers::client_for_player(world, oid).unwrap_or(0);
    if let Some(henna) = world.data.hennas.get(dye_id).cloned()
        && henna.cancel_count > 0
        && restore_dye
        && let Some(changes) =
            inventory::add_inventory_item_changes(world, oid, henna.dye_item_id, henna.cancel_count)
    {
        inventory::send_inventory_update(world, oid, changes);
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_OBTAINED_S1_X_S2,
            &[
                SmParam::ItemName(henna.dye_item_id),
                SmParam::Long(henna.cancel_count),
            ],
        );
    }
    send_sm_bare_to_client(world, client_id, sm_ids::PATTERN_WAS_DELETED);
    refresh_henna_skills(world, oid);
    true
}

// --- shared -----------------------------------------------------------------

/// Build the `HennaInfo` payload from a slot set. Split out from
/// [`send_henna_info`] so the enter-world burst can send the *real* panel
/// straight from the `Entering` bundle, before the player is in the world store
/// (Java sends `HennaInfo` inside the burst, ahead of the welcome message).
pub(crate) fn henna_info_packet(
    data: &crate::data::GameData,
    class_level: i32,
    available: i32,
    slots: &HennaSlots,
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
    // Java writes `3 - getHennaEmptySlots()`, which goes negative once the
    // fourth slot is open and empty.
    sp::henna_info(
        wire,
        3 - empty_slots_for(class_level, available, slots),
        &dyes,
    )
}

/// `HennaInfo` — the worn-dye panel (the enter-world copy goes out through
/// [`henna_info_packet`]).
pub(crate) fn send_henna_info(world: &World, client_id: u32, oid: i32) {
    let pkt = henna_info_packet(
        &world.data,
        class_level_of(world, oid),
        available_slots(world, oid),
        &slots_of(world, oid),
    );
    send(world, client_id, pkt);
}

/// Java `setActiveClass`'s `restoreHenna(); sendPacket(HennaInfo)`: the new
/// class index's dyes are already in [`HennaSlots`]; re-grant their skills,
/// re-fold their stats, and show the panel.
pub(crate) fn restore_henna(world: &mut World, client_id: u32, oid: i32) {
    refresh_henna_skills(world, oid);
    // `restoreHenna`'s `restoreDyePoten`: the potentials are the character's,
    // so only their skills need putting back on the new class's book.
    apply_dye_poten_skills(world, oid);
    recalc_henna_stats(world, oid);
    send_henna_info(world, client_id, oid);
}

/// Re-derive the dye skills on `oid` from the worn dyes, applying the
/// difference and re-pumping the passives when it moved. Java's `removeHenna`
/// drops the removed dye's skills outright even when another worn dye grants
/// the same id; here the other dye keeps it, as a relog would restore it.
fn refresh_henna_skills(world: &mut World, oid: i32) {
    let desired = world.data.hennas.granted_skills(&slots_of(world, oid).0);
    let Some(book) = world.objects.get_component_mut::<SkillBook>(&oid) else {
        return;
    };
    let hennas = &world.data.hennas;
    let mut current: Vec<(i32, i32)> = book
        .0
        .iter()
        .filter(|(id, _)| hennas.is_henna_skill(**id))
        .map(|(&id, &lvl)| (id, lvl))
        .collect();
    current.sort_unstable();
    if current == desired {
        return;
    }
    for (id, _) in &current {
        book.0.remove(id);
    }
    book.0.extend(desired);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
}

/// Recompute `BaseStats` through [`crate::model::stat_finalize::compose_base_stats`],
/// re-run the finalizers + max-HP/MP, then push `UserInfo` to the owner (Java
/// `addHenna`/`removeHenna`'s `recalcHennaStats` + `broadcastUserInfo(BASE_STATS,
/// …)`).
fn recalc_henna_stats(world: &mut World, oid: i32) {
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
    crate::game_loop::stats::stat_pump::request(world, oid);

    super::player_info::send_user_info(world, oid);
}

fn equip_henna_lines(world: &World, oid: i32) -> Vec<sp::HennaLine> {
    let class_level = class_level_of(world, oid);
    world
        .data
        .hennas
        .list_for_class(class_level)
        .iter()
        .filter(|h| inventory::count_of(world, oid, h.dye_item_id) > 0)
        .map(|h| (h.dye_id, h.dye_item_id, h.wear_count as i32, h.wear_fee))
        .collect()
}

/// The six `(getX(), getX() + sign · henna.getBaseStats(X))` pairs in
/// [`HENNA_STAT_ORDER`]. `getX()` (`BaseStats`) already includes worn henna.
fn stat_preview(
    world: &World,
    oid: i32,
    henna: &crate::data::henna_data::Henna,
    sign: i32,
) -> Option<StatPreview> {
    let base = world
        .objects
        .get_component::<components::stats::BaseStats>(&oid)
        .copied()?;
    let dye = world.data.hennas.stat_sums(&[Some(henna.dye_id)]);
    Some(HENNA_STAT_ORDER.map(|s| (base.get(s), (base.get(s) + sign * dye.get(s)) as i16)))
}

/// Java `Player.setClassId`'s "Remove class permitted hennas" block: a dye in
/// slots 1–3 the **new** class may not wear comes off through `removeHenna`,
/// refund and all. Returns whether anything was taken off.
pub(crate) fn drop_hennas_the_class_cannot_wear(world: &mut World, oid: i32) -> bool {
    let class_level = class_level_of(world, oid);
    let slots = slots_of(world, oid);
    let mut removed = false;
    for slot in 1..4 {
        let Some(dye_id) = slots.0[slot - 1] else {
            continue;
        };
        let allowed = world
            .data
            .hennas
            .get(dye_id)
            .is_some_and(|h| h.is_allowed_class(class_level));
        if !allowed {
            removed |= remove_henna(world, oid, slot as i32, true);
        }
    }
    removed
}

// --- composition -------------------------------------------------------------

/// `Player.getHenna(slot)`: the dye of a slot within both the four-slot
/// array and the available count.
fn henna_at(world: &World, oid: i32, slot: i32) -> Option<i32> {
    if slot < 1 || slot > HENNA_SLOT_COUNT as i32 || slot > available_slots(world, oid) {
        return None;
    }
    slots_of(world, oid).0[slot as usize - 1]
}

/// `RequestNewHennaComposeProbList` → `NewHennaComposeProbList`: each dye
/// within the available slots, with its compositions' second items and
/// chances. The count leading it is `available - empty`, which at base
/// class (no empty slots counted) is the whole available count however few
/// dyes follow.
pub(crate) fn handle_compose_prob_list(world: &mut World, client_id: u32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let available = available_slots(world, oid);
    let empty = empty_slots_for(class_level_of(world, oid), available, &slots_of(world, oid));
    let dyes: Vec<(i32, Vec<(i32, i32)>)> = (1..=available)
        .filter_map(|slot| henna_at(world, oid, slot))
        .map(|dye_id| {
            let rows = world
                .data
                .henna_combination
                .of(dye_id)
                .map(|c| (c.item_two, (c.chance * 100.0) as i32))
                .collect();
            (dye_id, rows)
        })
        .collect();
    send(
        world,
        client_id,
        sp::new_henna_compose_prob_list(available - empty, &dyes),
    );
}

/// `RequestNewHennaCompose` (`d slot, d itemObjectId, d itemObjectId`): the
/// slot's dye composes, against the commission and the combination's items,
/// into its success dye or its failure one.
///
/// The combination is the first of the dye's whose items include the
/// client's and are all held, else the first whose items are held. The
/// client's items are refused only when both are given and neither is the
/// combination's.
pub(crate) fn handle_compose(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(slot), Some(item_oid_one), Some(item_oid_two)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let item_id_of = |world: &World, item_oid: i32| {
        world
            .objects
            .get_component::<Inventory>(&oid)
            .and_then(|inv| inv.by_object_id(item_oid))
            .map(|i| i.item_id)
    };
    let Some(dye_id) = henna_at(world, oid, slot) else {
        return;
    };
    let client_one = (item_oid_one != -1).then(|| item_id_of(world, item_oid_one));
    let client_two = (item_oid_two != -1).then(|| item_id_of(world, item_oid_two));
    if client_one == Some(None) || client_two == Some(None) {
        return;
    }
    let (client_one, client_two) = (client_one.flatten(), client_two.flatten());
    let fail = |world: &mut World| {
        send(
            world,
            client_id,
            sp::new_henna_poten_compose(dye_id, -1, false),
        );
    };

    let valid = |item_id: i32, c: &crate::data::henna_combination_data::CombinationHenna| {
        item_id > 0 && (item_id == c.item_one || item_id == c.item_two)
    };
    let has_item = |item_id: i32, count: i64| {
        item_id <= 0 || inventory::count_of(world, oid, item_id) >= count
    };
    let has_required = |c: &crate::data::henna_combination_data::CombinationHenna| {
        has_item(c.item_one, c.count_one) && has_item(c.item_two, c.count_two)
    };
    let mut combination = None;
    for c in world.data.henna_combination.of(dye_id) {
        let client_items: Vec<i32> = client_one.iter().chain(&client_two).copied().collect();
        if !client_items.is_empty() && client_items.iter().all(|&i| valid(i, c)) && has_required(c)
        {
            combination = Some(c);
            break;
        }
        if combination.is_none() && has_required(c) {
            combination = Some(c);
        }
    }
    let Some(c) = combination.cloned() else {
        fail(world);
        return;
    };
    let hennas = &world.data.hennas;
    let (Some(success), Some(failure)) = (c.on_success, c.on_failure) else {
        fail(world);
        return;
    };
    let (Some(success_henna), Some(failure_henna)) = (
        hennas.get(success.henna_id).cloned(),
        hennas.get(failure.henna_id).cloned(),
    ) else {
        tracing::info!(
            "RequestNewHennaCompose: {oid} attempted to compose henna with incomplete reward data! Henna DyeId: {dye_id}"
        );
        fail(world);
        return;
    };
    if c.commission > adena(world, oid) {
        fail(world);
        return;
    }
    if let (Some(one), Some(two)) = (client_one, client_two)
        && !valid(one, &c)
        && !valid(two, &c)
    {
        tracing::info!(
            "RequestNewHennaCompose: {oid} has modified client or combination data is outdated! Henna DyeId: {dye_id} ItemOne: {} ItemTwo: {}",
            c.item_one,
            c.item_two
        );
        fail(world);
        return;
    }
    let (consume_one, consume_two) = (c.item_one > 0, c.item_two > 0);
    let short = |item_id: i32, count: i64| inventory::count_of(world, oid, item_id) < count;
    if (consume_one && short(c.item_one, c.count_one))
        || (consume_two && short(c.item_two, c.count_two))
    {
        fail(world);
        return;
    }
    let paid = (c.commission <= 0
        || inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, c.commission, true))
        && (!consume_one
            || inventory::destroy_item_by_item_id(
                world,
                client_id,
                oid,
                c.item_one,
                c.count_one,
                true,
            ))
        && (!consume_two
            || inventory::destroy_item_by_item_id(
                world,
                client_id,
                oid,
                c.item_two,
                c.count_two,
                true,
            ));
    if !paid {
        fail(world);
        return;
    }

    // `Rnd.get(0, 100) <= chance`: 101 outcomes, so a 0.5 chance is a 0.
    let succeeded = world.roll(101) as f32 <= c.chance;
    let (reward, henna) = if succeeded {
        (success, success_henna)
    } else {
        (failure, failure_henna)
    };
    if succeeded || dye_id != reward.henna_id {
        remove_henna(world, oid, slot, false);
        add_henna(world, oid, slot, &henna);
    }
    // `addItem(…, sendMessage false)`: the bag updates, no message.
    if reward.id > 0
        && reward.count > 0
        && let Some(changes) =
            inventory::add_inventory_item_changes(world, oid, reward.id, reward.count as i64)
    {
        inventory::send_inventory_update(world, oid, changes);
    }
    let result_item = if reward.id > 0 { reward.id } else { -1 };
    send(
        world,
        client_id,
        sp::new_henna_poten_compose(reward.henna_id, result_item, succeeded),
    );
    send_new_henna_list(world, client_id, oid, 1);
}

// --- dye potentials ---------------------------------------------------------

fn potentials_of(world: &World, oid: i32) -> HennaPotentials {
    world
        .objects
        .get_component::<HennaPotentials>(&oid)
        .copied()
        .unwrap_or_default()
}

fn set_potentials(world: &mut World, oid: i32, potentials: HennaPotentials) {
    world.objects.add_components(&oid, potentials);
}

/// `getDyePotentialDailyStep`/`Count`/`EnchantReset`.
fn daily_of(world: &World, oid: i32) -> sp::HennaDaily {
    sp::HennaDaily {
        step: player_var_int(world, oid, DYE_POTENTIAL_DAILY_STEP, 1),
        count: player_var_int(world, oid, DYE_POTENTIAL_DAILY_COUNT, 20),
        resets: player_var_int(world, oid, DYE_POTENTIAL_DAILY_COUNT_ENCHANT_RESET, 0),
    }
}

fn poten_line(
    dye_id: i32,
    p: &crate::model::components::skills::HennaPoten,
    max_exp: i32,
) -> sp::HennaPotenLine {
    sp::HennaPotenLine {
        dye_id,
        poten_id: p.poten_id,
        enchant_level: p.enchant_level,
        enchant_exp: p.enchant_exp,
        active_step: p.active_step(max_exp),
        unlock_slot: p.unlock_slot,
    }
}

/// `applyDyePotenSkills`: drop every potential skill of every slot, grant
/// each slot's one where it beats the held level, and send the skill list.
fn apply_dye_poten_skills(world: &mut World, oid: i32) {
    let grants = world
        .data
        .henna_potential
        .granted_skills(&world.data.skill_data, &potentials_of(world, oid));
    let slot_skills: Vec<i32> = (1..=HENNA_SLOT_COUNT as i32)
        .flat_map(|slot| world.data.henna_potential.skill_ids_by_slot(slot))
        .collect();
    let Some(book) = world.objects.get_component_mut::<SkillBook>(&oid) else {
        return;
    };
    for id in slot_skills {
        book.0.remove(&id);
    }
    for (id, level) in grants {
        if level > book.0.get(&id).copied().unwrap_or(0) {
            book.0.insert(id, level);
        }
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
    if let Some(pkt) = skill_list_packet(world, oid, 0) {
        send_to_player(world, oid, pkt);
    }
}

/// `RequestNewHennaPotenSelect` (`c slot, d potenId`): a potential of the
/// slot's own becomes its choice.
pub(crate) fn handle_poten_select(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(slot), Some(poten_id)) = (r.read_u8().map(|b| b as i8 as i32), r.read_i32()) else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    if !(1..=HENNA_SLOT_COUNT as i32).contains(&slot) {
        return;
    }
    let mut potentials = potentials_of(world, oid);
    let max_exp = world.data.henna_potential.max_poten_exp;
    let fits = world
        .data
        .henna_potential
        .potential(poten_id)
        .is_some_and(|p| p.slot_id == slot);
    let p = &mut potentials.0[slot as usize - 1];
    if !fits {
        let pkt = sp::new_henna_poten_select(slot, poten_id, p.active_step(max_exp), false);
        send(world, client_id, pkt);
        return;
    }
    p.poten_id = poten_id;
    let pkt = sp::new_henna_poten_select(slot, poten_id, p.active_step(max_exp), true);
    set_potentials(world, oid, potentials);
    send(world, client_id, pkt);
    apply_dye_poten_skills(world, oid);
}

/// `RequestNewHennaPotenEnchant` (`c slot, d costItemId`): one try of the
/// day's count, paid with one of the step's items plus its adena, for exp
/// rolled off the step's table.
pub(crate) fn handle_poten_enchant(world: &mut World, client_id: u32, body: &[u8]) {
    /// Java's literal top level, beside the table's own maximum.
    const TOP_LEVEL: i32 = 30;
    let mut r = PacketReader::new(body);
    let (Some(slot), Some(cost_item_id)) = (r.read_u8().map(|b| b as i8 as i32), r.read_i32())
    else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    if !(1..=HENNA_SLOT_COUNT as i32).contains(&slot) {
        return;
    }
    let sp::HennaDaily {
        step: mut daily_step,
        count: mut daily_count,
        ..
    } = daily_of(world, oid);
    let mut potentials = potentials_of(world, oid);
    let max_exp = world.data.henna_potential.max_poten_exp;
    let p = potentials.0[slot as usize - 1];
    let full_exp = world.data.henna_potential.exp_for_level(p.enchant_level);
    if p.enchant_exp >= full_exp && p.enchant_level == TOP_LEVEL {
        let line = poten_line(0, &p, max_exp);
        let pkt = sp::new_henna_poten_enchant(slot, &line, daily_step, daily_count, true);
        send(world, client_id, pkt);
        return;
    }
    let Some(fee) = world.data.henna_potential.fee(daily_step).cloned() else {
        return;
    };
    if daily_count <= 0 {
        return;
    }
    let Some(&(item_id, count)) = fee.items.iter().find(|(id, _)| *id == cost_item_id) else {
        return;
    };
    if !inventory::destroy_item_by_item_id(world, client_id, oid, item_id, count, true) {
        return;
    }
    if fee.adena_fee > 0
        && !inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, fee.adena_fee, true)
    {
        return;
    }
    daily_count -= 1;
    if daily_count <= 0 && daily_step != world.data.henna_potential.max_poten_enchant_step() {
        daily_step += 1;
        if world.data.henna_potential.fee(daily_step).is_some() {
            daily_count = 0;
        }
    }
    set_player_var_int(world, oid, DYE_POTENTIAL_DAILY_COUNT, daily_count);

    let random = world.roll_f64() * 100.0;
    let mut total = 0.0;
    for (&increase, &chance) in &fee.enchant_exp {
        total += chance;
        if random > total {
            continue;
        }
        let p = &mut potentials.0[slot as usize - 1];
        let mut new_exp = p.enchant_exp + increase;
        let needed = world.data.henna_potential.exp_for_level(p.enchant_level);
        let mut leveled = false;
        if new_exp >= needed && p.enchant_level < TOP_LEVEL {
            new_exp -= needed;
            if p.enchant_level < world.data.henna_potential.max_poten_level {
                p.enchant_level += 1;
                leveled = true;
            }
        }
        if leveled {
            // Java applies the skills between the level and the exp writes,
            // so the old exp decides the active step.
            set_potentials(world, oid, potentials);
            apply_dye_poten_skills(world, oid);
        }
        let p = &mut potentials.0[slot as usize - 1];
        p.enchant_exp = new_exp.min(max_exp);
        p.slot_position = slot;
        let line = poten_line(0, p, max_exp);
        set_potentials(world, oid, potentials);
        let pkt = sp::new_henna_poten_enchant(slot, &line, daily_step, daily_count, true);
        send(world, client_id, pkt);
        crate::game_loop::character::daily_missions::on_henna_enchant(world, oid);
        return;
    }
}

/// `ExRequestNewHennaEnchantReset` (`d costItemId`): one of the reset items
/// refills the daily count to step 1's.
pub(crate) fn handle_enchant_reset(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(reset_item_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let resets = daily_of(world, oid).resets;
    let Some(&(item_id, count)) = world
        .data
        .henna_potential
        .enchant_reset
        .iter()
        .find(|(id, _)| *id == reset_item_id)
    else {
        return;
    };
    if !inventory::destroy_item_by_item_id(world, client_id, oid, item_id, count, true) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION,
        );
        return;
    }
    // Java reads step 1's fee unchecked; the dist always has it.
    let daily_count = world
        .data
        .henna_potential
        .fee(1)
        .map_or(0, |f| f.daily_count);
    set_player_var_int(world, oid, DYE_POTENTIAL_DAILY_COUNT, daily_count);
    set_player_var_int(
        world,
        oid,
        DYE_POTENTIAL_DAILY_COUNT_ENCHANT_RESET,
        resets + 1,
    );
    send(world, client_id, sp::new_henna_poten_enchant_reset(true));
    send_new_henna_list(world, client_id, oid, 1);
}

/// `RequestNewHennaPotenOpenslotProbInfo` (`d slot`).
pub(crate) fn handle_openslot_prob_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(slot) = PacketReader::new(body).read_i32() else {
        return;
    };
    if player_of(world, client_id).is_none() {
        return;
    }
    send(
        world,
        client_id,
        sp::new_henna_poten_openslot_prob_info(slot),
    );
}

/// `RequestNewHennaPotenOpenslot` (`d slot, d step, d feeItemId`): the next
/// step (1–30) unlocks, free of charge; any other is refused.
pub(crate) fn handle_openslot(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(slot), Some(step)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    // Java indexes the array unchecked; a bad slot throws.
    if !(1..=HENNA_SLOT_COUNT as i32).contains(&slot) || !(1..31).contains(&step) {
        return;
    }
    let mut potentials = potentials_of(world, oid);
    let max_exp = world.data.henna_potential.max_poten_exp;
    let p = &mut potentials.0[slot as usize - 1];
    if p.unlock_slot + 1 != step {
        send_action_failed(world, client_id);
        let pkt = sp::new_henna_poten_openslot(false, slot, step, p.active_step(max_exp));
        send(world, client_id, pkt);
        return;
    }
    p.unlock_slot = step;
    let pkt = sp::new_henna_poten_openslot(true, slot, step, p.active_step(max_exp));
    set_potentials(world, oid, potentials);
    send(world, client_id, pkt);
    apply_dye_poten_skills(world, oid);
}

/// `DailyResetManager.resetDailyHennaPattern`: the daily count's variable
/// goes for every character, so the next read is step 1's default again.
pub(crate) fn reset_daily_henna_pattern(world: &mut World) {
    let _ = world.db.send(crate::db::DbCommand::DeleteCharVarForAll {
        var: DYE_POTENTIAL_DAILY_COUNT.to_string(),
    });
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        unset_player_var(world, oid, DYE_POTENTIAL_DAILY_COUNT);
    }
    tracing::info!("Daily Henna Count have been reset.");
}
