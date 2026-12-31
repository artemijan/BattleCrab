use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use data::model::components::space::Movement;
use data::model::components::space::RegionCell;
use data::model::components::stats::Vitals;
use data::model::npc::AggroList;
use data::model::npc::NpcAi;
use data::model::region::regions_adjacent;
use network::server_packets;
pub(crate) fn stop_npc(world: &mut World, npc_oid: i32) {
    if !world.objects.has_component::<Movement>(&npc_oid) {
        return;
    }
    world.objects.remove_component::<Movement>(&npc_oid);
    if let (Some(pos), Some(region)) = (
        maybe_position(world, npc_oid),
        region_cell_of(world, npc_oid),
    ) {
        broadcast::broadcast_near_region_in(
            world,
            region,
            instance_of(world, npc_oid),
            &server_packets::stop_move(npc_oid, pos.x, pos.y, pos.z, pos.heading),
        );
    }
}

/// While global aggro is this negative (about 25 think seconds) the mob neither
/// seeds hate nor acts on it, so it does not re-aggro at once after it stops
/// hating everyone.
const CALM_GLOBAL_AGGRO: i32 = -25;

pub(crate) fn go_calm(world: &mut World, npc_oid: i32) {
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.global_aggro = CALM_GLOBAL_AGGRO;
    }
    clear_aggro(world, npc_oid);
    super::set_active_unless_fake(world, npc_oid);
}

/// Zeroes the hate (keeping the entry) of an attacker who is dead, feigning
/// death, despawned or outside the NPC's 3x3x3 regions; without it a mob chases
/// a departed target across the world.
pub(super) fn check_hate(world: &mut World, npc_oid: i32) {
    let Some(aggro) = world.objects.get_component::<AggroList>(&npc_oid) else {
        return;
    };
    if aggro.0.is_empty() {
        return;
    }
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    let hated: Vec<i32> = aggro
        .0
        .iter()
        .filter(|(_, info)| info.hate > 0.0)
        .map(|(&id, _)| id)
        .collect();
    let mut expired: Vec<i32> = Vec::new();
    for id in hated {
        let alive_nearby = world.objects.has_component::<Vitals>(&id)
            && !crate::game_loop::helpers::is_alike_dead(world, id)
            && world
                .objects
                .get_component::<RegionCell>(&id)
                .is_some_and(|r| regions_adjacent(region, r.0));
        if !alive_nearby {
            expired.push(id);
        }
    }
    if expired.is_empty() {
        return;
    }
    if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
        for id in expired {
            if let Some(info) = aggro.0.get_mut(&id) {
                info.hate = 0.0;
            }
        }
    }
}

pub(crate) fn stop_hating(world: &mut World, npc_oid: i32, target: i32) {
    if let Some(info) = world
        .objects
        .get_component_mut::<AggroList>(&npc_oid)
        .and_then(|a| a.0.get_mut(&target))
    {
        info.hate = 0.0;
    }
}

pub(crate) fn get_hating(world: &mut World, npc_oid: i32, target: i32) -> f64 {
    match weigh_hate(world, npc_oid, target) {
        Hating::None => 0.0,
        Hating::Value(hate) => hate,
        Hating::StruckOff => {
            if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
                aggro.0.remove(&target);
            }
            0.0
        }
        Hating::Stopped => {
            stop_hating(world, npc_oid, target);
            0.0
        }
    }
}

/// [`get_hating`] for `&World` callers: the entry's strike-off or stop is
/// queued and applied by [`settle_hate_write_backs`].
pub(crate) fn hating(world: &World, npc_oid: i32, target: i32) -> f64 {
    match weigh_hate(world, npc_oid, target) {
        Hating::Value(hate) => hate,
        Hating::None => 0.0,
        Hating::StruckOff | Hating::Stopped => {
            world
                .pending_hate_write_backs
                .borrow_mut()
                .push((npc_oid, target));
            0.0
        }
    }
}

pub(crate) fn settle_hate_write_backs(world: &mut World) {
    if world.pending_hate_write_backs.borrow().is_empty() {
        return;
    }
    let pending = std::mem::take(&mut *world.pending_hate_write_backs.borrow_mut());
    for (npc_oid, target) in pending {
        get_hating(world, npc_oid, target);
    }
}

enum Hating {
    None,
    Value(f64),
    StruckOff,
    Stopped,
}

fn weigh_hate(world: &World, npc_oid: i32, target: i32) -> Hating {
    use crate::game_loop::combat::{damage_message, spawn_protection};
    let Some(hate) = world
        .objects
        .get_component::<AggroList>(&npc_oid)
        .and_then(|a| a.0.get(&target))
        .map(|i| i.hate)
    else {
        return Hating::None;
    };
    let hidden = crate::game_loop::helpers::is_invisible(world, target);
    let player_shielded = world.objects.has_component::<data::model::Player>(&target)
        && (damage_message::is_invul(world, target)
            || spawn_protection::is_protected(world, target));
    let spawned = world.objects.has_component::<Vitals>(&target);
    if hidden || player_shielded || !spawned {
        return Hating::StruckOff;
    }
    if crate::game_loop::helpers::is_alike_dead(world, target) {
        return Hating::Stopped;
    }
    Hating::Value(hate)
}

/// An untargetable NPC summoned by a player (a symbol totem casting as itself)
/// passes its damage and hate to that player.
pub(crate) fn hate_holder(world: &World, attacker: i32) -> i32 {
    let summoner = world
        .objects
        .get_component::<data::model::components::summons::SummonerRef>(&attacker)
        .map(|s| s.0)
        .filter(|&s| world.objects.has_component::<data::model::Player>(&s));
    match summoner {
        Some(player)
            if world
                .objects
                .has_component::<data::model::npc::Npc>(&attacker)
                && !crate::game_loop::combat::target::is_targetable(world, attacker) =>
        {
            player
        }
        _ => attacker,
    }
}

/// Fired by the visibility layer when the object leaves, not at think time: an
/// object that was never nearby must not trigger it, and it must still fire
/// when no players remain to make the mob think.
pub(crate) fn on_forget_object(world: &mut World, npc_oid: i32, object_id: i32) {
    if world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.target == object_id && object_id != 0)
    {
        clear_target(world, npc_oid);
    }
}

/// The calm window needs a literally empty aggro list: a zeroed entry left for
/// another attacker keeps the mob out of it.
pub(crate) fn clear_target(world: &mut World, npc_oid: i32) {
    let attackable = crate::game_loop::npc::npc_template(world, npc_oid)
        .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
        && crate::game_loop::servitor::owner_of(world, npc_oid).is_none();
    if !attackable {
        if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
            ai.target = 0;
        }
        return;
    }
    if world
        .objects
        .get_component::<Vitals>(&npc_oid)
        .is_none_or(|v| v.dead)
    {
        return;
    }
    let target = world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .map_or(0, |ai| ai.target);
    let emptied = match world.objects.get_component_mut::<AggroList>(&npc_oid) {
        Some(aggro) => {
            if target != 0 {
                aggro.0.remove(&target);
            }
            aggro.0.is_empty()
        }
        None => true,
    };
    if emptied {
        go_calm(world, npc_oid);
    } else {
        super::set_active_intention(world, npc_oid);
    }
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.target = 0;
    }
}

pub(crate) fn release_npc_target_holders(world: &mut World, object_id: i32) -> Vec<i32> {
    let Some(region) = region_cell_of(world, object_id) else {
        return Vec::new();
    };
    let holders = forget_parties(world, object_id, region, None).target_holders;
    for &npc in &holders {
        clear_target(world, npc);
    }
    holders
}

/// `still_seen_from` skips NPCs that still see the object after a region
/// change.
pub(crate) fn npcs_forget_object(
    world: &mut World,
    object_id: i32,
    view_region: data::model::region::RegionKey,
    still_seen_from: Option<data::model::region::RegionKey>,
) {
    let parties = forget_parties(world, object_id, view_region, still_seen_from);
    for npc in parties.cast_aimers {
        abort_npc_cast_aimed_at(world, npc, object_id);
    }
    for npc in parties.target_holders {
        on_forget_object(world, npc, object_id);
    }
}

/// A cast aimed at a departing object stops only if the caster has nothing
/// selected, so an NPC that selected the object before casting keeps casting.
pub(crate) fn abort_npc_cast_aimed_at(world: &mut World, npc_oid: i32, object_id: i32) {
    if object_id == 0
        || world
            .objects
            .get_component::<data::model::components::combat::Casting>(&npc_oid)
            .is_none_or(|c| c.0.target_object_id != object_id)
    {
        return;
    }
    if !npc_has_nothing_selected(world, npc_oid) {
        return;
    }
    crate::game_loop::skills::cast::abort_cast_when_untargeted(world, npc_oid);
}

fn npc_has_nothing_selected(world: &World, npc_oid: i32) -> bool {
    if world
        .objects
        .has_component::<data::model::components::combat::TargetRef>(&npc_oid)
    {
        return crate::game_loop::combat::target::current(world, npc_oid).is_none();
    }
    let attackable = crate::game_loop::npc::npc_template(world, npc_oid)
        .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
        && crate::game_loop::servitor::owner_of(world, npc_oid).is_none();
    attackable
        && world
            .objects
            .get_component::<NpcAi>(&npc_oid)
            .is_none_or(|ai| ai.target == 0)
}

struct ForgetParties {
    cast_aimers: Vec<i32>,
    target_holders: Vec<i32>,
}

fn forget_parties(
    world: &World,
    object_id: i32,
    region: data::model::region::RegionKey,
    except_around: Option<data::model::region::RegionKey>,
) -> ForgetParties {
    let mut parties = ForgetParties {
        cast_aimers: Vec::new(),
        target_holders: Vec::new(),
    };
    for npc in world.npc_regions.visible_from(region) {
        if npc == object_id {
            continue;
        }
        if let Some(new) = except_around
            && world
                .objects
                .get_component::<RegionCell>(&npc)
                .is_some_and(|r| regions_adjacent(new, r.0))
        {
            continue;
        }
        if world
            .objects
            .get_component::<data::model::components::combat::Casting>(&npc)
            .is_some_and(|c| c.0.target_object_id == object_id)
        {
            parties.cast_aimers.push(npc);
        }
        if world
            .objects
            .get_component::<NpcAi>(&npc)
            .is_some_and(|ai| ai.target == object_id)
        {
            parties.target_holders.push(npc);
        }
    }
    parties
}

pub(crate) fn hate_for(world: &World, npc_oid: i32, target: i32) -> f64 {
    let aggro = world.comp_opt::<AggroList>(npc_oid);
    aggro.and_then(|a| a.0.get(&target)).map_or(0.0, |i| i.hate)
}

pub(crate) fn clear_aggro(world: &mut World, npc_oid: i32) {
    if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
        aggro.0.clear();
    }
}
