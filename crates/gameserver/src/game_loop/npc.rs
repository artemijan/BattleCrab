//! Engine code: must never name `crate::scripts`.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::game_loop::skills::abnormal;
use crate::game_loop::space::position::{region_cell_of, set_position_heading};
use crate::game_loop::space::visibility;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::space::RegionCell;
use data::model::npc::Npc;
use data::model::region::region_of;
use data::npc_data::NpcTemplate;
use network::server_packets;

pub(crate) mod ai;
pub(crate) mod area;
pub(crate) mod bosses;
pub(crate) mod cast;
pub(crate) mod death;
pub(crate) mod decoy;
pub(crate) mod doors;
pub(crate) mod doppelganger;
pub(crate) mod fake_player;
pub(crate) mod harnak_rooms;
pub(crate) mod minions;
pub(crate) mod mp_reward;
pub(crate) mod object_info;
pub(crate) mod say;
pub(crate) mod shots;
pub(crate) mod spawn;
pub(crate) mod spawn_scripts;
pub(crate) mod teleporter;
pub mod view;
pub(crate) mod walkers;

pub use doors::register_door_collision;

/// NPC ids are transient and start far above any persistent id.
pub const FIRST_NPC_OBJECT_ID: i32 = 0x4000_0000;
/// 61794, not 65536, on purpose.
const RANDOM_HEADING_BOUND: i32 = 61794;

pub(crate) fn is_summon(world: &World, object_id: i32) -> bool {
    use data::model::components::summons::{PetOf, ServitorOf};
    world.has::<ServitorOf>(object_id) || world.has::<PetOf>(object_id)
}

pub(crate) fn add_summoned_npc(world: &mut World, owner_oid: i32, npc_oid: i32) {
    use data::model::components::summons::SummonedNpcs;
    match world.objects.get_component_mut::<SummonedNpcs>(&owner_oid) {
        Some(list) => list.0.push(npc_oid),
        None => world
            .objects
            .add_components(&owner_oid, SummonedNpcs(vec![npc_oid])),
    }
}

pub(crate) fn recompute_npc_stats(
    objects: &mut data::store::EntityStore,
    data: &data::GameData,
    npc_oid: i32,
    template: &data::npc_data::NpcTemplate,
    mods: data::model::npc_stats::NpcStatMods,
    shared: Option<data::model::skill::active_buff::ActiveBuff>,
) {
    let playable = objects.has_component::<data::model::components::summons::ServitorOf>(&npc_oid);
    let mods = data::model::npc_stats::NpcStatMods {
        playable,
        gm_speed: objects
            .get_component::<data::model::components::stats::GmSpeedFixed>(&npc_oid)
            .map(|g| g.0),
        swamp: if playable {
            objects
                .get_component::<data::model::components::stats::Speeds>(&npc_oid)
                .map_or(1.0, |s| s.swamp_multiplier)
        } else {
            1.0
        },
        ..mods
    };
    if let Some((buffs, mut combat, mut speeds, mut vitals)) = objects.get_many_mut::<(
        &data::model::components::skills::Buffs,
        &mut data::model::components::stats::CombatStats,
        &mut data::model::components::stats::Speeds,
        &mut data::model::components::stats::Vitals,
    )>(&npc_oid)
    {
        let with_shared;
        let buffs = match shared {
            Some(pump) => {
                with_shared = data::model::components::skills::Buffs(
                    buffs.0.iter().cloned().chain([pump]).collect(),
                );
                &with_shared
            }
            None => buffs,
        };
        data::model::npc_stats::recompute_npc_stats_from_buffs(
            data,
            template,
            buffs,
            mods,
            &mut combat,
            &mut speeds,
            &mut vitals,
        );
    }
}

pub(crate) fn set_invul(world: &mut World, npc_oid: i32, value: bool) {
    use data::model::components::player::AdminFlags;
    match world.objects.get_component_mut::<AdminFlags>(&npc_oid) {
        Some(f) => f.invul = value,
        None => world.objects.add_components(
            &npc_oid,
            AdminFlags {
                invul: value,
                ..Default::default()
            },
        ),
    }
}

/// Must clear holders' targets and resend the NPC even within one region, or
/// the client keeps a selection ring or a ghost at the old spot.
pub(crate) fn relocate_npc(world: &mut World, npc_oid: i32, x: i32, y: i32, z: i32, heading: i32) {
    let Some(old_region) = region_cell_of(world, npc_oid) else {
        return;
    };
    // A heading of 0 keeps the current one.
    let flying = npc_is_flying(world, npc_oid);
    let z = if flying {
        z
    } else {
        world.geo.get_height(x, y, z)
    } + 5;
    let heading = if heading != 0 {
        heading
    } else {
        crate::game_loop::space::position::maybe_position(world, npc_oid).map_or(0, |p| p.heading)
    };
    let (x, y) = data::model::region::pull_inside_world(x, y);
    let new_region = region_of(x, y, z);
    crate::game_loop::space::position::stop_movement(world, npc_oid);
    let template = npc_template(world, npc_oid);
    let attackable = template.is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    let monster = template.is_some_and(data::npc_data::NpcTemplate::is_monster);
    ai::hate::clear_target(world, npc_oid);
    if attackable {
        ai::clear_aggro(world, npc_oid);
        ai::set_active_intention(world, npc_oid);
    }
    crate::game_loop::combat::players_forget_object(world, npc_oid, old_region);
    ai::hate::npcs_forget_object(world, npc_oid, old_region, None);
    target::release_target_holders_around(world, npc_oid, old_region);
    broadcast::broadcast_near_region_in(
        world,
        old_region,
        instance_of(world, npc_oid),
        &server_packets::delete_object(npc_oid),
    );
    set_position_heading(world, npc_oid, (x, y, z), heading);
    if old_region != new_region {
        world.move_npc_region(old_region, new_region, npc_oid);
        if let Some(r) = world.objects.get_component_mut::<RegionCell>(&npc_oid) {
            r.0 = new_region;
        }
    }
    introduce_npc(world, npc_oid);
    crate::game_loop::space::zones::revalidate_npc_script_zones(world, npc_oid);
    if monster {
        for minion in minions::live_pack(world, npc_oid) {
            if crate::game_loop::skills::abnormal::is_movement_disabled(world, minion) {
                continue;
            }
            if let Some((mx, my, mz)) = minions::minion_spot(world, npc_oid) {
                relocate_npc(world, minion, mx, my, mz, heading);
            }
        }
    }
    if doppelganger::is_doppelganger(world, npc_oid) {
        doppelganger::remove(world, npc_oid);
    }
}

pub(crate) fn introduce_npc(world: &mut World, object_id: i32) {
    // A summon is never shown with `NpcInfo`: its owner gets `PetSummonInfo`,
    // everyone else `SummonInfo`.
    if let Some(owner) = crate::game_loop::servitor::owner_of(world, object_id) {
        crate::game_loop::servitor::show_summon(world, owner, object_id);
        return;
    }
    if decoy::owner_of(world, object_id).is_some() {
        if let (Some(pkt), Some(region)) = (
            decoy::char_info_bytes(world, object_id),
            region_cell_of(world, object_id),
        ) {
            broadcast::broadcast_near_region_in(world, region, instance_of(world, object_id), &pkt);
        }
        return;
    }
    if let (Some(pkt), Some(region)) = (
        fake_player::info_bytes(world, object_id),
        region_cell_of(world, object_id),
    ) {
        broadcast::broadcast_near_region_in(world, region, instance_of(world, object_id), &pkt);
        return;
    }
    if object_info::shown_as_server_object(world, object_id) {
        object_info::broadcast_server_object_info(world, object_id);
        return;
    }
    let Some(mut v) = data::model::npc::NpcView::of(&world.objects, object_id) else {
        return;
    };
    v.in_water = visibility::in_water_zone(world, object_id);
    let Some(region) = region_cell_of(world, object_id) else {
        return;
    };
    let Some(t) = v.npc.template(&world.data) else {
        return;
    };
    let visuals = abnormal::visual_effects(world, object_id);
    let clan = visibility::npc_clan_block(world, object_id);
    let pkt = server_packets::npc_info(&v, t, &world.cfg.npc, &world.cfg.champion, &visuals, clan);
    let hidden = world
        .objects
        .has_component::<data::model::components::space::HiddenNpc>(&object_id);
    if hidden || crate::game_loop::skills::trap::is_trap(world, object_id) {
        crate::game_loop::skills::trap::send_to_viewers(world, object_id, &pkt.into());
        return;
    }
    broadcast::broadcast_near_region_in(world, region, instance_of(world, object_id), &pkt);
}

pub(crate) fn set_npc_title(world: &mut World, npc_oid: i32, name: String) {
    world.comp_edit(npc_oid, |npc: &mut Npc| npc.title_override = Some(name));
}

pub(crate) fn npc_template(world: &World, object_id: i32) -> Option<&NpcTemplate> {
    world
        .objects
        .get_component::<Npc>(&object_id)
        .and_then(|n| n.template(&world.data))
}

pub(crate) fn npc_is_flying(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Npc>(&object_id)
        .is_some_and(|n| n.transform_flying || n.template(&world.data).is_some_and(|t| t.flying))
}

/// `false` for a raid minion: callers that mean both must also ask
/// [`minions::is_raid_minion`].
pub(crate) fn is_raid_npc(world: &World, object_id: i32) -> bool {
    npc_template(world, object_id).is_some_and(data::npc_data::NpcTemplate::is_raid)
}

pub(crate) fn is_creature(world: &World, object_id: i32) -> bool {
    world.objects.has_component::<Player>(&object_id)
        || world.objects.has_component::<Npc>(&object_id)
}

pub(crate) fn npc_name_or_empty(world: &World, object_id: i32) -> String {
    npc_template(world, object_id).map_or_default(|t| t.name.clone())
}

pub(crate) fn npc_template_name(world: &World, npc_id: i32) -> String {
    world
        .data
        .npc_data
        .get(npc_id)
        .map_or_default(|t| t.name.clone())
}

pub(crate) fn lvl_of_npc(world: &World, object_id: i32) -> Option<i32> {
    npc_template(world, object_id).map(|t| t.level)
}

pub(crate) fn npc_id_of(world: &World, object_id: i32) -> Option<i32> {
    world.comp_opt::<Npc>(object_id).map(|npc| npc.npc_id)
}

pub(crate) fn is_of_type(world: &World, object_id: i32, type_name: &str) -> bool {
    npc_template(world, object_id).is_some_and(|t| t.type_name == type_name)
}

pub(crate) fn spawn_loc_of(world: &World, object_id: i32) -> Option<(i32, i32, i32)> {
    world.comp_opt::<Npc>(object_id).map(|npc| npc.spawn_loc)
}

pub(crate) fn is_chest(world: &World, object_id: i32) -> bool {
    is_of_type(world, object_id, "Chest")
}
