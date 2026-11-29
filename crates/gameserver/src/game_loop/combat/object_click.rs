//! The `Action` handlers for the non-creature objects: `DoorClick`/
//! `DoorShiftClick`, `ItemClick`/`ItemShiftClick` (a ground item) and
//! `StaticObjectClick`/`StaticObjectShiftClick`. Each runs inside
//! `WorldObject.onAction`/`onActionShift`, so the `Action` packet's trailing
//! `ActionFailed` closes every branch.

use super::target::{INTERACTION_DISTANCE, is_auto_attackable, is_targeting, set_target, z_gap};
use crate::game_loop::helpers;
use crate::model::components;
use crate::network::server_packets;
use crate::world::World;

/// `isInsideRadius2D(other, INTERACTION_DISTANCE)`: strictly inside, flat.
fn within_reach_2d(world: &World, a: i32, b: i32) -> bool {
    crate::geo::distance::distance_2d(world, a, b).is_some_and(|d| d < INTERACTION_DISTANCE)
}

/// `Door.getFort()`: the fortress whose siege zone holds the door. Essence
/// has one fortress, the Orc Fortress.
pub(crate) fn fort_of_door(world: &World, door_oid: i32) -> Option<&crate::model::fort::Fort> {
    let (x, y, z) = crate::geo::distance::position_of(world, door_oid)?;
    world
        .orc_fortress
        .as_ref()
        .filter(|f| world.data.zone_data.in_fort_siege_zone(f.id, x, y, z))
}

/// `DoorClick.onAction`. The first click selects. An interact click on the
/// selected door:
/// - attacks it when auto-attackable (a castle gate in a siege), within 400
///   in height;
/// - otherwise, for the clan owning the door's clan hall, or the clan owning
///   its fortress while no fortress siege runs (doors opened `BY_SKILL`
///   only), walks over beyond 250 (2D) or asks "Would you like to open/close
///   the gate?". The answer is [`handle_gate_answer`].
///
/// No `canTarget` here: a taunted player still clicks doors.
pub(crate) fn door_click(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    door_oid: i32,
    interact: bool,
) {
    if !is_targeting(world, object_id, door_oid) {
        set_target(world, client_id, object_id, Some(door_oid));
        return;
    }
    if !interact {
        return;
    }
    if is_auto_attackable(world, object_id, door_oid) {
        if z_gap(world, object_id, door_oid) < 400 {
            super::start_attack_intent(world, client_id, object_id, door_oid);
        }
        return;
    }
    let Some(door_id) = world
        .objects
        .get_component::<crate::model::door::Door>(&door_oid)
        .map(|d| d.door_id)
    else {
        return;
    };
    let clan_id = crate::game_loop::clans::clan_of_or_zero(world, object_id);
    if clan_id == 0 {
        return;
    }
    // `ClanHallData.getClanHallByDoorId`: the first hall listing the door.
    let hall_owned = world
        .clan_halls
        .values()
        .find(|h| h.doors.contains(&door_id))
        .is_some_and(|h| h.owner_id == clan_id);
    let fort_owned = || {
        world
            .data
            .door_data
            .get(door_id)
            .is_some_and(|t| t.open_method == crate::data::door_data::DoorOpenMethod::BySkill)
            && fort_of_door(world, door_oid)
                .is_some_and(|f| f.owner_clan_id == clan_id && !f.in_progress)
    };
    if !hall_owned && !fort_owned() {
        return;
    }
    if !within_reach_2d(world, door_oid, object_id) {
        super::start_interact_intent(world, object_id, door_oid);
        return;
    }
    world
        .objects
        .add_components(&object_id, components::player::DoorRequest(door_oid));
    let open = crate::game_loop::npc::doors::door_open_state(world, door_oid, door_id);
    let message = if open {
        server_packets::sm_ids::WOULD_YOU_LIKE_TO_CLOSE_THE_GATE
    } else {
        server_packets::sm_ids::WOULD_YOU_LIKE_TO_OPEN_THE_GATE
    };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::confirm_dlg(i32::from(message)),
    );
}

/// `DlgAnswer`'s gate arms: the pending [`DoorRequest`](components::player::DoorRequest)
/// is consumed by either gate message, and a "yes" opens or closes the door
/// while it is still the player's target. Answers `true` for the two gate
/// messages.
pub(crate) fn handle_gate_answer(
    world: &mut World,
    object_id: i32,
    message_id: i32,
    yes: bool,
) -> bool {
    let open = if message_id == i32::from(server_packets::sm_ids::WOULD_YOU_LIKE_TO_OPEN_THE_GATE) {
        true
    } else if message_id == i32::from(server_packets::sm_ids::WOULD_YOU_LIKE_TO_CLOSE_THE_GATE) {
        false
    } else {
        return false;
    };
    let Some(components::player::DoorRequest(door_oid)) = world
        .objects
        .get_component::<components::player::DoorRequest>(&object_id)
        .copied()
    else {
        return true;
    };
    world
        .objects
        .remove_component::<components::player::DoorRequest>(&object_id);
    if yes && super::target::current(world, object_id) == Some(door_oid) {
        if open {
            crate::game_loop::npc::doors::open_door(world, door_oid);
        } else {
            crate::game_loop::npc::doors::close_door(world, door_oid);
        }
    }
    true
}

/// `DoorShiftClick` for a GM: select the door, send the GM's
/// `StaticObjectInfo` (forced targetable), then `doorinfo.htm`.
pub(super) fn door_shift_click(world: &mut World, client_id: u32, object_id: i32, door_oid: i32) {
    set_target(world, client_id, object_id, Some(door_oid));
    let Some(door) = world
        .objects
        .get_component::<crate::model::door::Door>(&door_oid)
    else {
        return;
    };
    let Some(t) = world.data.door_data.get(door.door_id) else {
        return;
    };
    let open = crate::game_loop::npc::doors::door_open_state(world, door_oid, door.door_id);
    helpers::send_to_client(
        world,
        client_id,
        server_packets::static_object_info_door(door, t, open, true),
    );
    crate::game_loop::admin::door_info::send_door_info(world, client_id, door_oid);
}

/// `ItemClick.onAction`. A mercenary posting ticket lying in a castle's zone
/// refuses anyone but the owning clan's members with `CS_MERCENARIES`: "You
/// are not authorized to change mercenary positions", the ticket selected,
/// the player idled. Otherwise anyone not flying sets out to pick it up
/// (`setIntentionPickUp`). `interact` is never read, so a non-GM's
/// shift-click picks up too.
pub(super) fn item_click(world: &mut World, client_id: u32, object_id: i32, item_oid: i32) {
    let refused = (|| {
        let (x, y, z) = crate::geo::distance::position_of(world, item_oid)?;
        let castle_id = world.data.zone_data.siege_castle_at(x, y, z)?;
        let item_id = world
            .objects
            .get_component::<components::commerce::GroundItem>(&item_oid)
            .map(|g| g.item_id)?;
        if !world
            .data
            .castle_siege_guards
            .is_ticket_of(castle_id, item_id)
        {
            return None;
        }
        let clan_id = crate::game_loop::clans::clan_of_or_zero(world, object_id);
        let owns = clan_id != 0
            && world
                .clans
                .get(&clan_id)
                .is_some_and(|c| c.castle_id == castle_id);
        let privileged = owns
            && crate::game_loop::clans::has_clan_privilege(
                world,
                object_id,
                crate::model::clan::CS_MERCENARIES,
            );
        (!privileged).then_some(())
    })()
    .is_some();
    if refused {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_CHANGE_MERCENARY_POSITIONS,
        );
        set_target(world, client_id, object_id, Some(item_oid));
        // `setIntentionIdle`.
        world
            .objects
            .remove_component::<components::combat::Intent>(&object_id);
        crate::game_loop::space::position::stop_movement(world, object_id);
        return;
    }
    if !world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(crate::model::Player::is_flying)
    {
        super::start_pickup_intent(world, object_id, item_oid);
    }
}

/// `ItemShiftClick` for a GM: an "Item Info" page (object id, item id, owner
/// id, location, class). The item is not selected. The owner id is the loot
/// owner while the protection lasts, 0 after (Java's `ResetOwner` task).
pub(super) fn item_shift_click(world: &World, client_id: u32, item_oid: i32) {
    let Some(g) = world
        .objects
        .get_component::<components::commerce::GroundItem>(&item_oid)
    else {
        return;
    };
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, item_oid) else {
        return;
    };
    let name = world
        .data
        .item_data
        .get(g.item_id)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    let owner_id = if world.tick < g.owner_until_tick {
        g.owner_id
    } else {
        0
    };
    let html = format!(
        "<html><head><title>{name}</title></head><body><center><font color=\"LEVEL\">Item Info</font></center><br><table border=0><tr><td>Object ID: </td><td>{item_oid}</td></tr><tr><td>Item ID: </td><td>{}</td></tr><tr><td>Owner ID: </td><td>{owner_id}</td></tr><tr><td>Location: </td><td>[Location] X: {} Y: {} Z: {} Heading: {}</td></tr><tr><td><br></td></tr><tr><td>Class: </td><td>Item</td></tr></table></body></html>",
        g.item_id, pos.x, pos.y, pos.z, pos.heading
    );
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, 1, &html),
    );
}

/// The static object's template (`StaticObjects.xml` row).
pub(crate) fn static_template(
    world: &World,
    static_oid: i32,
) -> Option<&crate::data::static_object_data::StaticObjectTemplate> {
    let static_id = world
        .objects
        .get_component::<crate::model::static_object::StaticObj>(&static_oid)?
        .static_id;
    world
        .data
        .static_object_data
        .objects
        .iter()
        .find(|t| t.id == static_id)
}

/// `StaticObjectClick.onAction`. The first click selects. An interact click
/// on the selected object walks over beyond 250 (2D); within reach a
/// signboard (type 2) opens its page (`tomb_of_crystalgolem.htm` for
/// 24230101, `pvp_signboard.htm` for the rest) and a town map (type 0)
/// shows its map. Arriving does nothing: `thinkInteract` skips a static
/// object.
pub(super) fn static_object_click(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    static_oid: i32,
    interact: bool,
) {
    if !is_targeting(world, object_id, static_oid) {
        set_target(world, client_id, object_id, Some(static_oid));
        return;
    }
    if !interact {
        return;
    }
    if !within_reach_2d(world, object_id, static_oid) {
        super::start_interact_intent(world, object_id, static_oid);
        return;
    }
    let Some(t) = static_template(world, static_oid) else {
        return;
    };
    match t.kind {
        2 => {
            let file = if t.id == 24230101 {
                "data/html/signboard/tomb_of_crystalgolem.htm"
            } else {
                "data/html/signboard/pvp_signboard.htm"
            };
            let path = format!("{}{file}", world.data.root);
            let html = crate::data::htm_cache::read_htm_for_client(world, client_id, path)
                .unwrap_or_else(|| {
                    format!("<html><body>Signboard is missing:<br>{file}</body></html>")
                });
            helpers::send_to_client(
                world,
                client_id,
                server_packets::npc_html_message(static_oid, &html),
            );
        }
        0 => {
            let pkt = server_packets::show_town_map(&t.texture, t.map_x, t.map_y);
            helpers::send_to_client(world, client_id, pkt);
        }
        _ => {}
    }
}

/// `StaticObjectShiftClick` for a GM: select it, resend its
/// `StaticObjectInfo`, then a "Static Object Info" page. The mesh index is
/// always 0: the fortress flag pole that would raise it is not modelled.
pub(super) fn static_object_shift_click(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    static_oid: i32,
) {
    set_target(world, client_id, object_id, Some(static_oid));
    let Some(static_id) = static_template(world, static_oid).map(|t| t.id) else {
        return;
    };
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, static_oid) else {
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::static_object_info(static_id, static_oid),
    );
    let html = format!(
        "<html><body><center><font color=\"LEVEL\">Static Object Info</font></center><br><table border=0><tr><td>Coords X,Y,Z: </td><td>{}, {}, {}</td></tr><tr><td>Object ID: </td><td>{static_oid}</td></tr><tr><td>Static Object ID: </td><td>{static_id}</td></tr><tr><td>Mesh Index: </td><td>0</td></tr><tr><td><br></td></tr><tr><td>Class: </td><td>StaticObject</td></tr></table></body></html>",
        pos.x, pos.y, pos.z
    );
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, 1, &html),
    );
}
