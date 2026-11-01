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
//! stay out of scope, and the dye potentials are E9's.

use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::game_loop::character::inventory::{self, adena};
use crate::game_loop::helpers::{
    class_level, player_of, send_action_failed, send_sm_bare_to_client, send_sm_to_client,
    send_to_client as send,
};
use crate::model::Player;
use crate::model::components;
use crate::model::components::skills::{HENNA_SLOT_COUNT, HennaSlots, SkillBook};
use crate::model::inventory::Inventory;
use crate::network::server_packets::{self as sp, HENNA_STAT_ORDER, SmParam, StatPreview, sm_ids};
use crate::world::World;

/// `Player.getAvailableHennaSlots`: the `HENNA_SLOTS_AVAILABLE` stat over a
/// base of 4. Nothing on this dist modifies that stat.
const AVAILABLE_HENNA_SLOTS: i32 = HENNA_SLOT_COUNT as i32;

/// `Player.getHennaEmptySlots`: 2 slots at class level 1, every available slot
/// past it, 0 at base class — minus the worn dyes.
fn empty_slots_for(class_level: i32, slots: &HennaSlots) -> i32 {
    let total = match class_level {
        1 => 2,
        n if n > 1 => AVAILABLE_HENNA_SLOTS,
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
    let slots = slots_of(world, oid);
    send(
        world,
        client_id,
        sp::new_henna_list(0, &slots.0, AVAILABLE_HENNA_SLOTS),
    );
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
    if empty_slots_for(class_level_of(world, oid), &slots_of(world, oid)) == 0 {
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
        destroy_item_by_item_id(
            world,
            client_id,
            oid,
            henna.dye_item_id,
            henna.wear_count,
            true,
        );
        destroy_item_by_item_id(world, client_id, oid, cost_item_id, fee, true);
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
    if destroy_item_by_item_id(world, client_id, oid, cost_item_id, fee, false) {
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
/// unchecked; a slot below 1 is refused here.
fn add_henna(
    world: &mut World,
    oid: i32,
    slot: i32,
    henna: &crate::data::henna_data::Henna,
) -> bool {
    if !(1..=AVAILABLE_HENNA_SLOTS).contains(&slot) {
        return false;
    }
    let filled = world
        .objects
        .get_component_mut::<HennaSlots>(&oid)
        .is_some_and(|h| {
            let cell = &mut h.0[(slot - 1) as usize];
            cell.is_none() && cell.replace(henna.dye_id).is_none()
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
            sm_ids::YOU_HAVE_OBTAINED_S2_S1,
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

/// Java `Player.destroyItemByItemId(…, sendMessage)`: adena through
/// `reduceAdena` (a count of 0 succeeds, a short purse sends "Not enough
/// adena"); any other item needs a positive count it can cover (a negative
/// count takes the whole stack). The messages are the destroy lines.
fn destroy_item_by_item_id(
    world: &mut World,
    client_id: u32,
    oid: i32,
    item_id: i32,
    count: i64,
    send_message: bool,
) -> bool {
    if item_id == ADENA_ID {
        if count > adena(world, oid) {
            if send_message {
                send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
            }
            return false;
        }
        if count > 0 {
            inventory::take_items(world, client_id, oid, ADENA_ID, count);
            if send_message {
                send_sm_to_client(
                    world,
                    client_id,
                    sm_ids::S1_ADENA_DISAPPEARED,
                    &[SmParam::Long(count)],
                );
            }
        }
        return true;
    }
    let held = inventory::count_of(world, oid, item_id);
    let take = if count < 0 { held } else { count };
    if held <= 0
        || take <= 0
        || held < take
        || !inventory::take_items(world, client_id, oid, item_id, take)
    {
        if send_message {
            send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
        }
        return false;
    }
    if send_message {
        if take > 1 {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::S2_S1_S_DISAPPEARED,
                &[SmParam::ItemName(item_id), SmParam::Long(take)],
            );
        } else {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::S1_DISAPPEARED,
                &[SmParam::ItemName(item_id)],
            );
        }
    }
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
    sp::henna_info(wire, 3 - empty_slots_for(class_level, slots), &dyes)
}

/// `HennaInfo` — the worn-dye panel (the enter-world copy goes out through
/// [`henna_info_packet`]).
pub(crate) fn send_henna_info(world: &World, client_id: u32, oid: i32) {
    let pkt = henna_info_packet(
        &world.data,
        class_level_of(world, oid),
        &slots_of(world, oid),
    );
    send(world, client_id, pkt);
}

/// Java `setActiveClass`'s `restoreHenna(); sendPacket(HennaInfo)`: the new
/// class index's dyes are already in [`HennaSlots`]; re-grant their skills,
/// re-fold their stats, and show the panel.
pub(crate) fn restore_henna(world: &mut World, client_id: u32, oid: i32) {
    refresh_henna_skills(world, oid);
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
