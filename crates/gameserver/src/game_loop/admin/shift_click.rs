//! Port of `handlers/actions/shiftclick/` for everything but NPCs: the windows
//! a GM gets from shift-clicking a door, a ground item, a player, a static
//! object or a summon. (`NpcShiftClick`'s GM branch is
//! [`npc_info`](super::npc_info).)
//!
//! Java's `Action` case 1 sends every GM to `WorldObject.onActionShift`, which
//! looks the handler up by the object's `InstanceType` (walking up to the
//! parent type): `Door`, `Item`, `Player`, `StaticObject`, and `Summon` for
//! both servitors and pets. Every handler here starts with `if
//! (player.isGM())`, which the caller has already tested.

use crate::game_loop::combat::target;
use crate::game_loop::npc::view::{GaugeKind, gauge};
use crate::model::components::commerce::GroundItem;
use crate::model::components::space::Position;
use crate::model::door::Door;
use crate::model::static_object::StaticObj;
use crate::network::server_packets;
use crate::world::World;

/// `WorldObject.onActionShift(gm)` for the kinds this module serves. Returns
/// false for an NPC (a trap included, which Java files under `Npc`), so
/// `handle_action`'s NPC branch serves `NpcShiftClick`.
///
/// A decoy is `InstanceType.Decoy`, whose parent is `Creature`, not `Npc`:
/// no shift handler matches it, so Java answers with the bare `ActionFailed`
/// and leaves the GM's target alone (round 21 §1.2).
pub(crate) fn on_action_shift(world: &mut World, client_id: u32, gm: i32, clicked: i32) -> bool {
    if world.objects.has_component::<GroundItem>(&clicked) {
        // `ItemShiftClick`: the window only; the GM's target is left alone.
        send_item_info(world, client_id, clicked);
    } else if world
        .objects
        .has_component::<crate::model::Player>(&clicked)
    {
        // `PlayerShiftClick`: target, then `//character_info <name>`.
        target::set_target(world, client_id, gm, Some(clicked));
        let name = crate::game_loop::helpers::player_name_or_empty(world, clicked);
        super::use_admin_command(
            world,
            client_id,
            &format!("admin_character_info {name}"),
            true,
        );
    } else if crate::game_loop::servitor::owner_of(world, clicked).is_some() {
        // `SummonShiftClick`: target, then `//summon_info`.
        target::set_target(world, client_id, gm, Some(clicked));
        super::use_admin_command(world, client_id, "admin_summon_info", true);
    } else if world.objects.has_component::<StaticObj>(&clicked) {
        retarget(world, client_id, gm, clicked);
        send_static_object_info(world, client_id, clicked);
    } else if world.objects.has_component::<Door>(&clicked) {
        retarget(world, client_id, gm, clicked);
        send_door_info(world, client_id, clicked);
    } else if crate::game_loop::npc::decoy::owner_of(world, clicked).is_some() {
        // No handler: the caller's `ActionFailed` is all.
    } else {
        return false;
    }
    true
}

/// `DoorShiftClick` / `StaticObjectShiftClick` call `player.setTarget(target)`
/// with no "already targeted?" test (`PlayerShiftClick` and
/// `SummonShiftClick` have one). On an unchanged target Java's `setTarget`
/// still answers with `ValidateLocation(target)` (round 21 §1.1), which
/// [`target::set_target`] skips; so a GM's second shift-click on the same door
/// or object resends it here.
fn retarget(world: &mut World, client_id: u32, gm: i32, clicked: i32) {
    if target::current(world, gm) == Some(clicked) {
        if let Some(&Position { x, y, z, heading }) =
            world.objects.get_component::<Position>(&clicked)
        {
            crate::game_loop::helpers::send_to_client(
                world,
                client_id,
                server_packets::validate_location(clicked, x, y, z, heading),
            );
        }
    } else {
        target::set_target(world, client_id, gm, Some(clicked));
    }
}

/// `ItemShiftClick`: the item's ids, owner and place, in an inline page.
fn send_item_info(world: &World, client_id: u32, item_oid: i32) {
    let (Some(item), Some(pos)) = (
        world.objects.get_component::<GroundItem>(&item_oid),
        world.objects.get_component::<Position>(&item_oid),
    ) else {
        return;
    };
    let name = world
        .data
        .item_data
        .get(item.item_id)
        .map(|t| t.name.as_str())
        .unwrap_or_default();
    // `Item.getOwnerId()`: the looter's claim, which Java's `ResetOwner` task
    // clears when it runs out (lazily here, as the pickup check does).
    let owner = if world.tick < item.owner_until_tick {
        item.owner_id
    } else {
        0
    };
    // `getLocation()` is a `Location`, whose `toString` names its own class.
    let html = format!(
        "<html><head><title>{name}</title></head><body><center><font color=\"LEVEL\">Item Info</font></center><br>\
         <table border=0><tr><td>Object ID: </td><td>{item_oid}</td></tr>\
         <tr><td>Item ID: </td><td>{}</td></tr>\
         <tr><td>Owner ID: </td><td>{owner}</td></tr>\
         <tr><td>Location: </td><td>[Location] X: {} Y: {} Z: {} Heading: {}</td></tr>\
         <tr><td><br></td></tr><tr><td>Class: </td><td>Item</td></tr></table></body></html>",
        item.item_id, pos.x, pos.y, pos.z, pos.heading
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `StaticObjectShiftClick`: `StaticObjectInfo`, then the ids, place and mesh
/// in an inline page.
fn send_static_object_info(world: &World, client_id: u32, object_oid: i32) {
    let (Some(object), Some(pos)) = (
        world.objects.get_component::<StaticObj>(&object_oid),
        world.objects.get_component::<Position>(&object_oid),
    ) else {
        return;
    };
    crate::game_loop::helpers::send_to_client(
        world,
        client_id,
        server_packets::static_object_info(object),
    );
    let html = format!(
        "<html><body><center><font color=\"LEVEL\">Static Object Info</font></center><br>\
         <table border=0><tr><td>Coords X,Y,Z: </td><td>{}, {}, {}</td></tr>\
         <tr><td>Object ID: </td><td>{object_oid}</td></tr>\
         <tr><td>Static Object ID: </td><td>{}</td></tr>\
         <tr><td>Mesh Index: </td><td>{}</td></tr>\
         <tr><td><br></td></tr><tr><td>Class: </td><td>StaticObject</td></tr></table></body></html>",
        pos.x, pos.y, pos.z, object.static_id, object.mesh
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `DoorShiftClick`: `StaticObjectInfo(door, isGM)`, then `doorinfo.htm` with
/// the HP/MP gauges, the collision nodes and the residence the door belongs
/// to.
fn send_door_info(world: &World, client_id: u32, door_oid: i32) {
    let (Some(door), Some(pos)) = (
        world.objects.get_component::<Door>(&door_oid),
        world.objects.get_component::<Position>(&door_oid),
    ) else {
        return;
    };
    let Some(t) = world.data.door_data.get(door.door_id) else {
        return;
    };
    let open = crate::game_loop::npc::doors::door_open_state(world, door_oid, door.door_id);
    crate::game_loop::helpers::send_to_client(
        world,
        client_id,
        server_packets::static_object_info_door(
            door,
            t,
            crate::game_loop::npc::doors::door_max_hp(world, door),
            open,
            true,
            crate::game_loop::npc::doors::door_siege(world, door_oid, t.show_hp),
        ),
    );

    // `Door.getFort()` / `getCastle()` go by the residence's siege zone;
    // `ClanHallData.getClanHallByDoorId` by the hall's door list.
    let zones = &world.data.zone_data;
    let fortress = zones
        .siege_fort_at(pos.x, pos.y, pos.z)
        .and_then(|id| world.forts.get(&id))
        .map_or_else(|| "None".to_string(), |f| f.name.clone());
    let clan_hall = world
        .data
        .clan_halls
        .values()
        .find(|h| h.doors.contains(&door.door_id))
        .map_or_else(|| "None".to_string(), |h| h.name.clone());
    let castle = zones
        .siege_castle_at(pos.x, pos.y, pos.z)
        .and_then(|id| world.castles.iter().find(|c| c.id == id))
        .map_or_else(|| "None".to_string(), |c| format!("{} Castle", c.name));
    let node = |i: usize, z: i32| format!("{}, {}, {z}", t.node_x[i], t.node_y[i]);

    let replacements: Vec<(&str, String)> = vec![
        (
            "hpGauge",
            gauge(
                250,
                i64::from(door.current_hp),
                i64::from(crate::game_loop::npc::doors::door_max_hp(world, door)),
                GaugeKind::Hp,
            ),
        ),
        // A door template has no `baseMpMax`: Java's gauge reads `0 / 0`.
        ("mpGauge", gauge(250, 0, 0, GaugeKind::Mp)),
        ("doorName", t.name.clone()),
        ("objId", door_oid.to_string()),
        ("doorId", door.door_id.to_string()),
        ("position", format!("{}, {}, {}", pos.x, pos.y, pos.z)),
        ("node1", node(0, t.z_min())),
        ("node2", node(1, t.z_min())),
        ("node3", node(2, t.z_max())),
        ("node4", node(3, t.z_max())),
        ("fortress", fortress),
        ("clanHall", clan_hall),
        ("castle", castle),
    ];
    super::menu::show_admin_html_replace(world, client_id, "doorinfo.htm", &replacements);
}
