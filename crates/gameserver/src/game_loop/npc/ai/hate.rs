//! Hate-list management: stop, calm-down, the periodic hate check and
//! `onEvtForgetObject`.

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
/// Stop a mob dead (remove its move, broadcast `StopMove`) — the NPC half of
/// `AbstractAI.clientStopMoving(null)`.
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

/// `AttackableAI.setGlobalAggro(-25)`: the longer calm window Java drops a mob
/// into when it stops hating *everyone* — roughly 25 think seconds during which
/// [`think_active`] neither seeds hate from its aggro scan nor acts on hate it
/// is handed. Distinct from the −10 a fresh [`NpcAi`] carries out of spawn.
const CALM_GLOBAL_AGGRO: i32 = -25;

/// The tail Java runs when a mob stops hating everyone — `setGlobalAggro(-25)`
/// + `clearAggroList()` + `setWalking()` + `setIntention(ACTIVE)`. It appears
///   in `Attackable.setTarget(null)` (`Attackable.java` 1861-1881), which is what
///   [`on_forget_object`] and `TargetCancel` port, and in the three
///   `Attackable.reduceHate` branches, reached by `TransferHate`
///   ([`crate::game_loop::skills::effects::aggro::transfer_hate`]) and by a
///   negative `AddHate` once its sign is fixed
///   ([`crate::game_loop::skills::effects::aggro::add_hate`]).
///
/// Without this a mob whose last hated player vanished re-seeds hate from the
/// very next scan tick and re-aggros instantly; Java stands it down for ~25 s.
pub(crate) fn go_calm(world: &mut World, npc_oid: i32) {
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.global_aggro = CALM_GLOBAL_AGGRO;
    }
    clear_aggro(world, npc_oid);
    // `setIntention(AI_INTENTION_ACTIVE)` + `if (!isFakePlayer()) setWalking()`.
    super::set_active_unless_fake(world, npc_oid);
}

/// `AggroInfo.checkHate`, run across the aggro list before every most-hated
/// pick (Java runs it per-entry inside `Attackable.getMostHated`): hate
/// silently zeroes for an attacker who is dead or feigning death
/// (`isAlikeDead`), despawned, or no longer inside the NPC's 3×3×3 surrounding
/// regions. The entry survives — only its
/// weight drops — and this is what actually makes a mob forget a target that
/// left the neighbourhood; without it a hated player stays "most hated"
/// forever and the mob chases across the world.
pub(super) fn check_hate(world: &mut World, npc_oid: i32) {
    let Some(aggro) = world.objects.get_component::<AggroList>(&npc_oid) else {
        return;
    };
    // Nearly every idle mob, once a second.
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

/// `Attackable.stopHating(target)`: the hate drops to nothing, the entry and
/// its damage stay.
pub(crate) fn stop_hating(world: &mut World, npc_oid: i32, target: i32) {
    if let Some(info) = world
        .objects
        .get_component_mut::<AggroList>(&npc_oid)
        .and_then(|a| a.0.get_mut(&target))
    {
        info.hate = 0.0;
    }
}

/// `Attackable.getHating(target)`, the hate `thinkActive` weighs its
/// most-hated pick by. A player hidden, invulnerable or spawn-protected, and
/// any attacker no longer spawned or hidden, is struck off the list (0); an
/// attacker feigning death or dead keeps its entry with the hate stopped.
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

/// [`get_hating`] for a caller holding only `&World` (`Npc.isAutoAttackable`'s
/// `getHating(this) > 0`): the same answer, with the write-back (the entry
/// struck off or its hate stopped) queued on
/// [`World::pending_hate_write_backs`] for [`settle_hate_write_backs`].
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

/// Run the write-backs [`hating`] queued: each pair goes through
/// [`get_hating`] again, which strikes off or stops the entry if it still
/// calls for it (and leaves one that has since recovered alone).
pub(crate) fn settle_hate_write_backs(world: &mut World) {
    if world.pending_hate_write_backs.borrow().is_empty() {
        return;
    }
    let pending = std::mem::take(&mut *world.pending_hate_write_backs.borrow_mut());
    for (npc_oid, target) in pending {
        get_hating(world, npc_oid, target);
    }
}

/// What `getHating` finds for one entry.
enum Hating {
    /// No entry.
    None,
    Value(f64),
    /// Hidden, a shielded player, or no longer spawned: the entry goes.
    StruckOff,
    /// Dead or feigning death: the entry stays with its hate stopped.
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

/// `Attackable.addDamageHate`'s redirect: an untargetable NPC that a player
/// summoned (a symbol totem casting as itself) passes its damage and hate to
/// that player. Anyone else holds their own.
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

/// Java `CreatureAI.onEvtForgetObject` narrowed to an `Attackable` whose
/// *current target* is the departing object, i.e. `Attackable.setTarget(null)`
/// (`Attackable.java` 1861-1881): drop the target's aggro entry outright, and
/// if that emptied the list send the mob into the −25 calm window.
///
/// Fired from the visibility layer — the object leaving the NPC's 3×3×3 block or
/// the world — because that is where Java raises it (`World.switchRegion` /
/// `removeVisibleObject`), and doing it there rather than lazily at think time
/// matters twice over: it is an *edge*, so an object that was never nearby (a
/// script seeding a grudge across the map) can't trigger it; and it still fires
/// when the departure leaves the mob's region with no players in it, which
/// stops the AI thinking at all.
///
/// NPCs here hold no `TargetRef` — the aggro list *is* the target, and Java
/// only ever assigns one in `thinkAttack` from `getMostHated` — so the
/// most-hated stands in for `getTarget()`.
pub(crate) fn on_forget_object(world: &mut World, npc_oid: i32, object_id: i32) {
    // `if (target == object) setTarget(null)`: only the AI's own target
    // (`NpcAi.target`, round 47) — a hated creature the mob has not yet
    // turned on is no forget. With the target gone `isFollowing()` is false,
    // and `Attackable.setTarget(null)` has already set ACTIVE.
    if world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.target == object_id && object_id != 0)
    {
        clear_target(world, npc_oid);
    }
}

/// `Npc.setTarget(null)`, which for an `Attackable` is the override
/// (`Attackable.java` 1857-1891): nothing while dead; else the target's
/// aggro entry goes, a list left empty (literally empty: a zeroed entry left
/// for another attacker keeps it out) sends the mob into the −25 calm window
/// ([`go_calm`]: walking, list cleared), and either way the AI goes ACTIVE.
/// Any other NPC just lets go.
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
    // `if (target != null) _aggroList.remove(target);` then
    // `if (_aggroList.isEmpty())` — an NPC with no list has an empty one.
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

/// The NPC half of `forEachVisibleObject(object, Creature.class, c -> { if
/// (c.getTarget() == object) c.setTarget(null); })` — `setTargetable(false)`,
/// `Untargetable`, `FakeDeathUntarget`: every NPC around `object_id` whose
/// AI target it is lets go ([`clear_target`]). Returns them.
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

/// `World.removeVisibleObject` / `switchRegion` at the NPCs' AIs: every NPC
/// around `view_region` whose AI target is `object_id` forgets it
/// ([`on_forget_object`]) — skipping those still around `still_seen_from`
/// (a region change's new block, where the object stays in view). Ahead of
/// that, `onActionForgetObject`'s `abortCast(sc -> sc.getTarget() == object)`
/// stops a cast aimed at the object by an NPC with nothing selected
/// ([`abort_npc_cast_aimed_at`]).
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

/// `CreatureAI.onActionForgetObject`'s opening `getActor().abortCast(sc ->
/// sc.getTarget() == object)` at an NPC: a cast whose target is the departing
/// object stops, but only through `getSkillCaster`'s `canAbortCast` gate,
/// `getCaster().getTarget() == null` — the NPC has nothing selected. The
/// notify comes before the handler's own `setTarget(null)`, so an NPC whose
/// target is the object (the usual case: it `setTarget`s before `doCast`)
/// keeps casting.
///
/// "Nothing selected" is the creature's own `_target`: `NpcAi.target` for an
/// `Attackable` (`AttackableAI.setTarget` writes the actor's), the
/// `TargetRef` of an NPC that carries one (a summon). Any other NPC's
/// `_target` is set only by the scripts that `setTarget` ahead of their
/// `doCast`, which the port does not track; such a caster always has one, so
/// it never aborts here.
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

/// `getTarget() == null` for an NPC caster — see [`abort_npc_cast_aimed_at`].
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

/// The NPCs around `region` (not `object_id` itself, and not around
/// `except_around`) that the object's leaving concerns: those running a cast
/// aimed at it, and those whose `NpcAi.target` it is.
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

/// How much the NPC hates `target`, 0 when it does not know them.
pub(crate) fn hate_for(world: &World, npc_oid: i32, target: i32) -> f64 {
    let aggro = world.comp_opt::<AggroList>(npc_oid);
    aggro.and_then(|a| a.0.get(&target)).map_or(0.0, |i| i.hate)
}

/// `Attackable.clearAggroList()` — forget everyone. A no-op for an NPC with
/// no aggro table.
pub(crate) fn clear_aggro(world: &mut World, npc_oid: i32) {
    if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
        aggro.0.clear();
    }
}
