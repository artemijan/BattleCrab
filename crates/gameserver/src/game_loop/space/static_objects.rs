//! The boot spawn of the `StaticObject` decorations (town map panels, castle
//! thrones, flagpoles) as world entities.

use crate::game_loop::world::World;
use data::model::components::space::{Position, RegionCell};
use data::model::region::region_of;
use data::model::static_object::StaticObj;

/// Spawn every `StaticObjects.xml` entry as a world entity (Java
/// `StaticObjectData.load` → `initObject`).
pub fn spawn_static_objects(world: &mut World) -> usize {
    let mut placed = 0;
    for i in 0..world.data.static_object_data.objects.len() {
        let t = &world.data.static_object_data.objects[i];
        let (static_id, x, y, z) = (t.id, t.x, t.y, t.z);
        let object_id = world.next_npc_object_id;
        world.next_npc_object_id += 1;
        let region = region_of(x, y, z);
        world.objects.spawn(
            object_id,
            (
                StaticObj {
                    object_id,
                    static_id,
                    mesh: 0,
                },
                Position {
                    x,
                    y,
                    z,
                    heading: 0,
                },
                RegionCell(region),
            ),
        );
        world.static_regions.insert(region, object_id);
        placed += 1;
    }
    if placed > 0 {
        tracing::info!("StaticObjectData: Spawned {placed} static objects.");
    }
    placed
}
