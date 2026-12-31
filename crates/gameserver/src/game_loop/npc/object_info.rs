use crate::game_loop::helpers;
use crate::game_loop::skills::trap;
use crate::game_loop::world::World;
use data::model::components::space::Collision;
use data::model::components::stats::Speeds;
use data::npc_data::NpcTemplate;
use network::server_packets;

/// A run speed of 0 only comes from a fixed-value override: template and stat
/// are floored above it.
pub(crate) fn shown_as_server_object(world: &World, npc_oid: i32) -> bool {
    world.comp_is::<Speeds>(npc_oid, |s| s.run_spd == 0.0)
}

pub(super) fn shown_collision(world: &World, npc_oid: i32, template: &NpcTemplate) -> (f64, f64) {
    let own = world.comp_opt::<Collision>(npc_oid);
    own.map_or(
        (template.collision_radius, template.collision_height),
        |c| (c.radius, c.height),
    )
}

pub(crate) fn server_object_info_for(world: &World, npc_oid: i32, viewer: i32) -> Option<Vec<u8>> {
    let v = data::model::npc::NpcView::of(&world.objects, npc_oid)?;
    let t = v.npc.template(&world.data)?;
    let collision = shown_collision(world, npc_oid, t);
    let attackable =
        crate::game_loop::combat::target::attackable::is_auto_attackable(world, viewer, npc_oid);
    Some(server_packets::server_object_info(
        &v, t, attackable, collision,
    ))
}

fn viewers(world: &World, npc_oid: i32) -> Vec<i32> {
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, npc_oid) else {
        return Vec::new();
    };
    let instance = helpers::instance_of(world, npc_oid);
    world
        .players_visible_from(region)
        .filter(|&p| {
            helpers::instance_of(world, p) == instance && trap::shown_to(world, npc_oid, p)
        })
        .collect()
}

pub(crate) fn broadcast_server_object_info(world: &World, npc_oid: i32) {
    for viewer in viewers(world, npc_oid) {
        if let Some(packet) = server_object_info_for(world, npc_oid, viewer) {
            helpers::send_to_player(world, viewer, packet);
        }
    }
}

/// An NPC has no visual transformation here, so the display id is 0.
pub(crate) fn update_abnormal_visual_effects(world: &World, npc_oid: i32) {
    if crate::game_loop::servitor::owner_of(world, npc_oid).is_some() {
        return;
    }
    if let Some(packet) = super::fake_player::info_bytes(world, npc_oid) {
        for viewer in viewers(world, npc_oid) {
            helpers::send_to_player(world, viewer, packet.to_vec());
        }
        return;
    }
    if shown_as_server_object(world, npc_oid) {
        broadcast_server_object_info(world, npc_oid);
        return;
    }
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, npc_oid);
    let packet = server_packets::npc_info_abnormal_visual_effect(npc_oid, 0, &visuals);
    for viewer in viewers(world, npc_oid) {
        helpers::send_to_player(world, viewer, packet.clone());
    }
}
