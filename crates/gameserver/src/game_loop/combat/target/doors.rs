use super::{INTERACTION_DISTANCE, current};
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::model;
use data::model::components;
use network::server_packets;

pub(crate) fn read_static_object(world: &World, client_id: u32, object_id: i32) {
    const CRYSTAL_GOLEM_TOMB: i32 = 24_230_101;

    let Some(object) = world
        .objects
        .get_component::<model::static_object::StaticObj>(&object_id)
        .and_then(|s| world.data.static_object_data.get(s.static_id))
    else {
        return;
    };
    match object.kind {
        0 => helpers::send_to_client(
            world,
            client_id,
            server_packets::show_town_map(&object.texture, object.map.0, object.map.1),
        ),
        2 => {
            let page = if object.id == CRYSTAL_GOLEM_TOMB {
                "tomb_of_crystalgolem.htm"
            } else {
                "pvp_signboard.htm"
            };
            let html = crate::game_loop::helpers::read_htm_for_client(
                world,
                client_id,
                format!("{}data/html/signboard/{page}", world.data.root),
            )
            .unwrap_or_else(|| {
                format!(
                    "<html><body>Signboard is missing:<br>data/html/signboard/{page}</body></html>"
                )
            });
            helpers::send_to_client(
                world,
                client_id,
                server_packets::npc_html_message(object_id, &html),
            );
        }
        _ => {}
    }
}

pub(crate) fn door_click_interact(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    door_object: i32,
) {
    let Some(door_id) = world
        .objects
        .get_component::<model::door::Door>(&door_object)
        .map(|d| d.door_id)
    else {
        return;
    };
    let clan_id = world
        .objects
        .get_component::<model::Player>(&object_id)
        .map_or(0, |p| p.clan_id);
    if clan_id == 0 {
        return;
    }
    let hall_owner = world
        .clan_halls
        .values()
        .find(|h| h.doors.contains(&door_id))
        .is_some_and(|h| h.owner_id == clan_id);
    let fort_owner = !hall_owner
        && (|| {
            let pos = world
                .objects
                .get_component::<components::space::Position>(&door_object)?;
            let fort_id = world.data.zone_data.siege_fort_at(pos.x, pos.y, pos.z)?;
            let owner = world.forts.get(&fort_id)?.owner_id;
            let by_skill = world
                .data
                .door_data
                .get(door_id)
                .is_some_and(|t| t.open_method == data::door_data::DoorOpenMethod::BySkill);
            Some(
                owner == clan_id
                    && by_skill
                    && !crate::game_loop::fort::is_under_siege(world, fort_id),
            )
        })()
        .unwrap_or(false);
    if !hall_owner && !fort_owner {
        return;
    }
    if !crate::game_loop::space::distance::within_2d(
        world,
        object_id,
        door_object,
        INTERACTION_DISTANCE,
    ) {
        crate::game_loop::combat::start_interact_intent(world, object_id, door_object);
        return;
    }
    world
        .objects
        .add_components(&object_id, components::player::DoorRequest(door_object));
    let sm = if crate::game_loop::npc::doors::door_open_state(world, door_object, door_id) {
        server_packets::sm_ids::WOULD_YOU_LIKE_TO_CLOSE_THE_GATE
    } else {
        server_packets::sm_ids::WOULD_YOU_LIKE_TO_OPEN_THE_GATE
    };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::confirm_dlg_with(i32::from(sm), &[], 0, 0),
    );
}

/// The message id alone decides open or close. Always claims the answer.
pub(crate) fn answer_door_request(
    world: &mut World,
    object_id: i32,
    open: bool,
    yes: bool,
) -> bool {
    let request = world
        .objects
        .remove_component::<components::player::DoorRequest>(&object_id);
    if let Some(components::player::DoorRequest(door_oid)) = request
        && yes
        && current(world, object_id) == Some(door_oid)
    {
        if open {
            crate::game_loop::npc::doors::open_door(world, door_oid);
        } else {
            crate::game_loop::npc::doors::close_door(world, door_oid);
        }
    }
    true
}
