//! My Teleports — the port of `Player.teleportBookmark*`, the six requests
//! behind Ex `0x4E` and `AddTeleportBookmarkSlot`.
//!
//! A player saves up to [`Player::bookmark_slot`] locations; the My Teleport
//! Book (13015, skill 2587) raises the slot count by 3, up to 18. Saving a
//! location spends `BookmarkConsumeItemId` (the My Teleport Flag on this
//! dist), and going to one spends a My Teleport Scroll (13016).
//!
//! The port keeps the list in memory and writes it with the character, as it
//! does macros. Java writes each change straight to the database.
//!
//! **F44**: Java's `teleportBookmarkGo` tells the player the scroll
//! "disappeared" *before* it looks the bookmark up, so asking for a location
//! that isn't there still says the scroll is gone while nothing is taken. The
//! port says so only when it does take one.
//!
//! Names and tags are cut to the 50 characters `character_tpbookmark` holds.
//! Java does not cut them; a longer one fails its row insert and is lost at
//! the next restart, and in this port it would fail the character's whole
//! save transaction instead.

use commons::network::PacketReader;

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_sm_bare_to_player, send_sm_to_player, send_to_player};
use crate::model::{Player, TeleportBookmark};
use crate::network::enter_world::ex_get_bookmark_info;
use crate::network::server_packets::{SmParam, sm_ids};
use crate::world::World;

/// The My Teleport Scroll every jump spends (Java hardcodes it).
pub(crate) const TELEPORT_SCROLL: i32 = 13016;
/// The most slots `CanBookmarkAddSlot` lets a character reach.
pub(crate) const MAX_SLOTS: i32 = 18;
/// `character_tpbookmark.name` / `.tag` are `varchar(50)`.
const MAX_TEXT: usize = 50;

/// Ex `0x4E`: the first int picks the request, as `GamePacketHandler` does.
pub(crate) fn handle_request(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let Some(sub) = r.read_i32() else {
        return;
    };
    match sub {
        // RequestBookMarkSlotInfo
        0 => send_info(world, oid),
        // RequestSaveBookMarkSlot: name, icon, tag.
        1 => {
            let (Some(name), Some(icon), Some(tag)) =
                (r.read_string(), r.read_i32(), r.read_string())
            else {
                return;
            };
            let Some((x, y, z)) = crate::game_loop::space::position::maybe_position(world, oid)
                .map(|p| (p.x, p.y, p.z))
            else {
                return;
            };
            add(world, oid, x, y, z, icon, &tag, &name);
        }
        // RequestModifyBookMarkSlot: id, name, icon, tag.
        2 => {
            let (Some(id), Some(name), Some(icon), Some(tag)) =
                (r.read_i32(), r.read_string(), r.read_i32(), r.read_string())
            else {
                return;
            };
            modify(world, oid, id, icon, &tag, &name);
        }
        // RequestDeleteBookMarkSlot: id.
        3 => {
            if let Some(id) = r.read_i32() {
                delete(world, oid, id);
            }
        }
        // RequestTeleportBookMark: id.
        4 => {
            if let Some(id) = r.read_i32() {
                go(world, oid, id);
            }
        }
        // RequestChangeBookMarkSlot: Java's handler is empty.
        _ => {}
    }
}

/// `ExGetBookMarkInfoPacket` to the player.
pub(crate) fn send_info(world: &World, oid: i32) {
    if let Some(p) = world.objects.get_component::<Player>(&oid) {
        send_to_player(world, oid, ex_get_bookmark_info(p));
    }
}

/// `Player.getBookMarkSlot()`.
pub(crate) fn slots(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.bookmark_slot)
}

/// `AddTeleportBookmarkSlot.instant`: `setBookMarkSlot(+amount)` (which sends
/// the window) and the "slots increased" line. A player target only.
pub(crate) fn add_slots(world: &mut World, oid: i32, amount: i32) {
    let Some(p) = world.objects.get_component_mut::<Player>(&oid) else {
        return;
    };
    p.bookmark_slot += amount;
    send_info(world, oid);
    send_sm_bare_to_player(
        world,
        oid,
        sm_ids::THE_NUMBER_OF_MY_TELEPORTS_SLOTS_HAS_BEEN_INCREASED,
    );
}

/// `Player.teleportBookmarkCondition`: `saving` is Java's type 1 (saving a
/// location), otherwise type 0 (going to one). Sends the refusal and returns
/// `false`; Java's order is kept, since the first failing branch picks the
/// message.
///
/// Not checked: `ZoneId.FORT` (fortresses are not ported) and
/// `isInAirShip()` (airships are not ported). Java's instance-zone branch is
/// a commented-out TODO there too.
fn condition(world: &World, oid: i32, saving: bool) -> bool {
    let refuse = |sm| {
        send_sm_bare_to_player(world, oid, sm);
        false
    };
    let player = world.objects.get_component::<Player>(&oid);
    if crate::game_loop::combat::has_attack_stance(world, oid) {
        return refuse(sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_DURING_A_BATTLE);
    }
    // `_isInSiege || _siegeState != 0`.
    if crate::game_loop::combat::pvp::is_in_siege(world, oid)
        || crate::game_loop::combat::pvp::has_siege_state(world, oid)
    {
        return refuse(sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_WHILE_PARTICIPATING_A_LARGE_SCALE_BATTLE_SUCH_AS_A_CASTLE_SIEGE_FORTRESS_SIEGE_OR_CLAN_HALL_SIEGE);
    }
    if crate::game_loop::combat::duel::is_in_duel(world, oid) {
        return refuse(sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_DURING_A_DUEL);
    }
    if player.is_some_and(Player::is_flying) {
        return refuse(sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_WHILE_FLYING);
    }
    if crate::game_loop::olympiad::in_match(world, oid) {
        return refuse(
            sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_WHILE_PARTICIPATING_IN_AN_OLYMPIAD_MATCH,
        );
    }
    // `hasBlockActions() && hasAbnormalType(PARALYZE)`.
    let paralyzed = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&oid)
        .is_some_and(|b| b.0.iter().any(|x| x.abnormal_type == "PARALYZE"));
    if paralyzed && crate::game_loop::abnormal::is_blocked_from_actions(world, oid) {
        return refuse(
            sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_WHILE_YOU_ARE_IN_A_PETRIFIED_OR_PARALYZED_STATE,
        );
    }
    if crate::game_loop::helpers::is_dead(world, oid) {
        return refuse(sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_WHILE_YOU_ARE_DEAD);
    }
    // `Player.isInWater()` is the drowning task, not the zone.
    if crate::game_loop::space::water::is_drowning_task_active(world, oid) {
        return refuse(sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_UNDERWATER);
    }
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, oid) else {
        return false;
    };
    let zones = &world.data.zone_data;
    let (x, y, z) = (pos.x, pos.y, pos.z);
    // `SIEGE || CLAN_HALL || JAIL || CASTLE || NO_SUMMON_FRIEND || FORT`; a
    // siege zone counts only while its siege runs.
    if saving
        && (crate::game_loop::combat::pvp::active_siege_castle(world, oid).is_some()
            || zones.clan_hall_at(x, y, z).is_some()
            || zones.in_jail_zone(x, y, z)
            || zones.in_castle_zone(x, y, z)
            || zones.in_no_summon_friend_zone(x, y, z))
    {
        return refuse(sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_TO_REACH_THIS_AREA);
    }
    let aboard = world
        .objects
        .has_component::<crate::model::boat::InVehicle>(&oid);
    if zones.no_bookmark_at(x, y, z) || aboard {
        return refuse(if saving {
            sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_TO_REACH_THIS_AREA
        } else {
            sm_ids::YOU_CANNOT_USE_MY_TELEPORTS_IN_THIS_AREA
        });
    }
    true
}

fn clip(s: &str) -> String {
    s.chars().take(MAX_TEXT).collect()
}

/// `Player.teleportBookmarkAdd`: save `(x, y, z)` under the lowest free id.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add(
    world: &mut World,
    oid: i32,
    x: i32,
    y: i32,
    z: i32,
    icon: i32,
    tag: &str,
    name: &str,
) {
    if !condition(world, oid, true) {
        return;
    }
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return;
    };
    if p.bookmarks.len() as i32 >= p.bookmark_slot {
        send_sm_bare_to_player(
            world,
            oid,
            sm_ids::YOU_HAVE_NO_SPACE_TO_SAVE_THE_TELEPORT_LOCATION,
        );
        return;
    }
    let flag = world.cfg.general.bookmark_consume_item_id;
    if flag > 0 {
        if inventory::count_of(world, oid, flag) == 0 {
            send_sm_bare_to_player(
                world,
                oid,
                if flag == 20033 {
                    sm_ids::YOU_CANNOT_BOOKMARK_THIS_LOCATION_BECAUSE_YOU_DO_NOT_HAVE_A_MY_TELEPORT_FLAG
                } else {
                    sm_ids::INCORRECT_ITEM_COUNT_2
                },
            );
            return;
        }
        // `destroyItem(…, sendMessage = true)`.
        take_one(world, oid, flag);
        send_sm_to_player(
            world,
            oid,
            sm_ids::S1_DISAPPEARED,
            &[SmParam::ItemName(flag)],
        );
    }
    let Some(p) = world.objects.get_component_mut::<Player>(&oid) else {
        return;
    };
    let id = (1..=p.bookmark_slot)
        .find(|id| !p.bookmarks.contains_key(id))
        .unwrap_or(p.bookmark_slot + 1);
    p.bookmarks.insert(
        id,
        TeleportBookmark {
            id,
            x,
            y,
            z,
            icon,
            tag: clip(tag),
            name: clip(name),
        },
    );
    send_info(world, oid);
}

/// `Player.teleportBookmarkModify`: an unknown id changes nothing, but the
/// window is sent either way.
pub(crate) fn modify(world: &mut World, oid: i32, id: i32, icon: i32, tag: &str, name: &str) {
    if let Some(b) = world
        .objects
        .get_component_mut::<Player>(&oid)
        .and_then(|p| p.bookmarks.get_mut(&id))
    {
        b.icon = icon;
        b.tag = clip(tag);
        b.name = clip(name);
    }
    send_info(world, oid);
}

/// `Player.teleportBookmarkDelete`: the window only when something went.
pub(crate) fn delete(world: &mut World, oid: i32, id: i32) {
    let removed = world
        .objects
        .get_component_mut::<Player>(&oid)
        .and_then(|p| p.bookmarks.remove(&id));
    if removed.is_some() {
        send_info(world, oid);
    }
}

/// `Player.teleportBookmarkGo`: spend a scroll and jump (no random offset).
pub(crate) fn go(world: &mut World, oid: i32, id: i32) {
    if !condition(world, oid, false) {
        return;
    }
    if inventory::count_of(world, oid, TELEPORT_SCROLL) == 0 {
        send_sm_bare_to_player(
            world,
            oid,
            sm_ids::YOU_CANNOT_TELEPORT_BECAUSE_YOU_DO_NOT_HAVE_A_TELEPORT_ITEM,
        );
        return;
    }
    let dest = world
        .objects
        .get_component::<Player>(&oid)
        .and_then(|p| p.bookmarks.get(&id))
        .map(|b| (b.x, b.y, b.z));
    if let Some((x, y, z)) = dest {
        // F44: the message only when the scroll is really taken.
        send_sm_to_player(
            world,
            oid,
            sm_ids::S1_DISAPPEARED,
            &[SmParam::ItemName(TELEPORT_SCROLL)],
        );
        take_one(world, oid, TELEPORT_SCROLL);
        crate::game_loop::death::teleport_player(world, oid, x, y, z);
    }
    send_info(world, oid);
}

/// One of `item_id` out of the bag, with its `InventoryUpdate`.
fn take_one(world: &mut World, oid: i32, item_id: i32) {
    let changes = crate::game_loop::items::destroy_item_by_id(world, oid, item_id, 1);
    inventory::send_inventory_update(world, oid, changes);
}
