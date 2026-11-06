//! `DoorShiftClick`'s GM window: `data/html/admin/doorinfo.htm`.

use crate::game_loop::npc::view::{GaugeKind, gauge};
use crate::world::World;

/// `DoorShiftClick.onAction`'s html, after the caller has selected the door
/// and sent the GM's `StaticObjectInfo`. A door's MP is always 0 (no
/// `baseMpMax` in `DoorData.xml`), so the MP gauge reads `0 / 0`.
pub(crate) fn send_door_info(world: &World, client_id: u32, door_oid: i32) {
    let Some(door) = world
        .objects
        .get_component::<crate::model::door::Door>(&door_oid)
    else {
        return;
    };
    let Some(t) = world.data.door_data.get(door.door_id) else {
        return;
    };
    let Some((x, y, z)) = crate::geo::distance::position_of(world, door_oid) else {
        return;
    };
    let door_id = door.door_id;
    let fort = world
        .orc_fortress
        .as_ref()
        .filter(|f| world.data.zone_data.in_fort_siege_zone(f.id, x, y, z))
        .map_or_else(|| "None".to_string(), |f| f.name.clone());
    let clan_hall = world
        .clan_halls
        .values()
        .find(|h| h.doors.contains(&door_id))
        .map_or_else(|| "None".to_string(), |h| h.name.clone());
    let castle = world
        .data
        .zone_data
        .siege_castle_at(x, y, z)
        .and_then(|id| world.castles.iter().find(|c| c.id == id))
        .map_or_else(|| "None".to_string(), |c| format!("{} Castle", c.name));
    let node = |i: usize, z: i32| format!("{}, {}, {z}", t.node_x[i], t.node_y[i]);
    let replacements = [
        (
            "hpGauge",
            gauge(
                250,
                i64::from(door.current_hp),
                i64::from(t.hp_max),
                GaugeKind::Hp,
            ),
        ),
        ("mpGauge", gauge(250, 0, 0, GaugeKind::Mp)),
        ("doorName", t.name.clone()),
        ("objId", door_oid.to_string()),
        ("doorId", door_id.to_string()),
        ("position", format!("{x}, {y}, {z}")),
        ("node1", node(0, t.z_min())),
        ("node2", node(1, t.z_min())),
        ("node3", node(2, t.z_max())),
        ("node4", node(3, t.z_max())),
        ("fortress", fort),
        ("clanHall", clan_hall),
        ("castle", castle),
    ];
    super::menu::show_admin_html_replace(world, client_id, "doorinfo.htm", &replacements);
}
