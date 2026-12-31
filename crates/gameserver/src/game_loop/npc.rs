//! NPCs in the world: spawning from the datapack's spawn lists and
//! territories (champion roll included), stat recompute, death, decay and
//! respawn. The submodules hold the monster AI (`ai`), raid and grand bosses
//! (`bosses`), minions, walkers, doors, teleporters and the NPC packets.
//!
//! Engine code: uses the rest of `game_loop` and the lower crates; never
//! names `crate::scripts`.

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

/// First object id handed to spawned NPCs. Java draws NPC ids from the same
/// `IdManager` pool as characters/items; NPCs are transient here, so they get
/// a dedicated base far above anything the DB thread's persistent-id counter
/// (`FirstObjectId` + row count) can realistically reach instead of a
/// cross-thread id round-trip.
pub const FIRST_NPC_OBJECT_ID: i32 = 0x4000_0000;
/// `Rnd.get(61794)` — Java's random-heading bound in `Spawn.initializeNpc`
/// (not 65536; kept as-is for parity).
const RANDOM_HEADING_BOUND: i32 = 61794;

/// Java `isSummon()`: a servitor or a pet, which are NPC entities here.
pub(crate) fn is_summon(world: &World, object_id: i32) -> bool {
    use data::model::components::summons::{PetOf, ServitorOf};
    world.has::<ServitorOf>(object_id) || world.has::<PetOf>(object_id)
}

/// `Creature.addSummonedNpc(npc)`: list `npc_oid` among the NPCs `owner_oid`
/// summoned, where a trap, a clone or the owner's death looks for it.
pub(crate) fn add_summoned_npc(world: &mut World, owner_oid: i32, npc_oid: i32) {
    use data::model::components::summons::SummonedNpcs;
    match world.objects.get_component_mut::<SummonedNpcs>(&owner_oid) {
        Some(list) => list.0.push(npc_oid),
        None => world
            .objects
            .add_components(&owner_oid, SummonedNpcs(vec![npc_oid])),
    }
}

/// Re-finalize a live NPC's stats from its buffs — the ECS side of
/// [`data::model::npc_stats::recompute_npc_stats_from_buffs`], which needs
/// four components resolved together. A no-op when the NPC is gone or missing
/// one of them, which is what both callers want: nothing to recompute.
///
/// `template` and `mods` are the caller's, because the two differ on exactly
/// that: a buff landing re-reads the NPC's own champion/raid flags, while a
/// raid minion's promotion recomputes off the plain template with the raid
/// multipliers forced on. `objects` and `data` are taken apart rather than as
/// `&mut World` so a caller can hold a template borrowed out of `data`.
pub(crate) fn recompute_npc_stats(
    objects: &mut data::store::EntityStore,
    data: &data::GameData,
    npc_oid: i32,
    template: &data::npc_data::NpcTemplate,
    mods: data::model::npc_stats::NpcStatMods,
    // A summon's share of its owner's `ABILITY_CHANGE` buff, folded with
    // its own buffs.
    shared: Option<data::model::skill::active_buff::ActiveBuff>,
) {
    let playable = objects.has_component::<data::model::components::summons::ServitorOf>(&npc_oid);
    let mods = data::model::npc_stats::NpcStatMods {
        playable,
        gm_speed: objects
            .get_component::<data::model::components::stats::GmSpeedFixed>(&npc_oid)
            .map(|g| g.0),
        // `creature.isPlayable() && isInsideZone(SWAMP)`: the summon's swamp
        // multiplier, kept on its `Speeds` by `revalidate_npc_zone`.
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

/// `npc.setInvul(value)`.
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

/// Broadcast a freshly spawned NPC's `NpcInfo` to nearby players (Java
/// `Spawn.respawnNpc` → `npc.spawnMe()` visibility). Shared by respawn and the
/// admin `//spawn` path.
/// Move a live NPC to a new point, possibly across regions — Java
/// `Npc.teleToLocation`. Orfen's in-place `Position` mutation is safe only
/// within one region; this also re-indexes `npc_regions` and re-announces
/// (`DeleteObject` near the old region, `NpcInfo` near the new one), so a
/// cross-region teleport (Antharas entering his lair) neither ghosts nor
/// duplicates the NPC.
///
/// Java's `teleToLocation` runs `decayMe()` **before** the move, and
/// `World.removeVisibleObject` there clears the target of every creature in
/// the old 3×3×3 block that was holding this object (`setTarget(null)` →
/// `TargetUnselected` for players) and sends them all a `DeleteObject` —
/// unconditionally, not only when the region index changes. Both halves are
/// load-bearing on this client: without the `TargetUnselected` the ground
/// selection ring is left behind at the old spot (a leashed mob snapping home
/// used to strand one there, same failure family as [`despawn_npc`] and
/// `visibility.rs`), and without the delete/re-add pair the client can keep a
/// ghost of a same-region teleport.
pub(crate) fn relocate_npc(world: &mut World, npc_oid: i32, x: i32, y: i32, z: i32, heading: i32) {
    let Some(old_region) = region_cell_of(world, npc_oid) else {
        return;
    };
    // `teleToLocation`: the z is grounded on the geodata unless the creature
    // flies (`getHeight`), then lifted "a bit" (`z += 5`), and a heading of 0
    // keeps the current one.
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
    // `onTeleported` → `spawnMe(getX(), getY(), getZ())`: a point past a map
    // edge is pulled back inside (the geodata z was read at the asked point).
    let (x, y) = data::model::region::pull_inside_world(x, y);
    let new_region = region_of(x, y, z);
    // `stopMove(null)`, or it would walk on from where it was.
    crate::game_loop::space::position::stop_movement(world, npc_oid);
    // `Creature.decayMe` for an `Attackable`: the attack-by and aggro lists
    // are cleared (one structure here) and the AI drops to rest — a monster
    // sent home by its attack timeout arrives with nobody to run back to.
    // Summons and folk keep theirs.
    let template = npc_template(world, npc_oid);
    let attackable = template.is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    let monster = template.is_some_and(data::npc_data::NpcTemplate::is_monster);
    // `teleToLocation`'s own `setTarget(null)`, ahead of `decayMe`: for an
    // `Attackable` the target's aggro entry goes and a list left empty
    // drops it into the −25 calm window (walking).
    ai::hate::clear_target(world, npc_oid);
    if attackable {
        ai::clear_aggro(world, npc_oid);
        ai::set_active_intention(world, npc_oid);
    }
    // `decayMe()`: release every holder's selection, then un-spawn the NPC for
    // the players around its old position. Only players need the packet.
    // A player AI holding it forgets it first (`FORGET_OBJECT`), and so does
    // an NPC AI.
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
    // `onTeleported` → `revalidateZone(true)`, for the zones whose scripts
    // hear NPCs.
    crate::game_loop::space::zones::revalidate_npc_script_zones(world, npc_oid);
    // `Monster.onTeleported` → `MinionList.onMasterTeleported`: every live
    // minion that can move is teleported to a spot around its leader.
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
    // `Doppelganger.onTeleported`: `deleteMe()`.
    if doppelganger::is_doppelganger(world, npc_oid) {
        doppelganger::remove(world, npc_oid);
    }
}

pub(crate) fn introduce_npc(world: &mut World, object_id: i32) {
    // A summon is never shown with `NpcInfo`: `Summon.sendInfo` gives its
    // owner `PetSummonInfo` and everyone else `SummonInfo`.
    if let Some(owner) = crate::game_loop::servitor::owner_of(world, object_id) {
        crate::game_loop::servitor::show_summon(world, owner, object_id);
        return;
    }
    // `Decoy.onSpawn`/`updateAbnormalVisualEffects`: the owner's `CharInfo`.
    if decoy::owner_of(world, object_id).is_some() {
        if let (Some(pkt), Some(region)) = (
            decoy::char_info_bytes(world, object_id),
            region_cell_of(world, object_id),
        ) {
            broadcast::broadcast_near_region_in(world, region, instance_of(world, object_id), &pkt);
        }
        return;
    }
    // `_isFakePlayer`: `FakePlayerInfo` to each viewer.
    if let (Some(pkt), Some(region)) = (
        fake_player::info_bytes(world, object_id),
        region_cell_of(world, object_id),
    ) {
        broadcast::broadcast_near_region_in(world, region, instance_of(world, object_id), &pkt);
        return;
    }
    // `getRunSpeed() == 0`: each viewer gets its own `ServerObjectInfo`.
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
        // `Trap.broadcastPacket`: only to those it is shown to.
        crate::game_loop::skills::trap::send_to_viewers(world, object_id, &pkt.into());
        return;
    }
    broadcast::broadcast_near_region_in(world, region, instance_of(world, object_id), &pkt);
}

pub(crate) fn set_npc_title(world: &mut World, npc_oid: i32, name: String) {
    // `npc.setTitle(npcTemplate.getName())` — a plain summon wears its own
    // name as its title (the name itself already defaults to the template's).
    world.comp_edit(npc_oid, |npc: &mut Npc| npc.title_override = Some(name));
}

/// The datapack template behind an NPC object — Java `Npc.getTemplate()`.
///
/// `None` covers both "the object has left the world" and "it is not an NPC at
/// all" (a player, a door, a dropped item), which every caller treats the same:
/// there is nothing to read a template fact off, so bail.
///
/// The template is borrowed out of `world.data`, which is immutable after boot,
/// so the returned reference lives as long as the `&World` rather than as long
/// as the component lookup.
pub(crate) fn npc_template(world: &World, object_id: i32) -> Option<&NpcTemplate> {
    world
        .objects
        .get_component::<Npc>(&object_id)
        .and_then(|n| n.template(&world.data))
}

/// Java `Creature.isFlying()` for an NPC: the template's flag (`setFlying`
/// in the constructor), or a flying transform's (`Transform.onTransform`'s
/// `setFlying(true)`). J, fixed: Java's `onUntransform` then sets it false
/// outright, grounding an NPC whose own template flies; here the template's
/// flag stays.
pub(crate) fn npc_is_flying(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Npc>(&object_id)
        .is_some_and(|n| n.transform_flying || n.template(&world.data).is_some_and(|t| t.flying))
}

/// Java `Creature.isRaid()` — true only for a `RaidBoss`/`GrandBoss` NPC. A
/// player, a door, or a plain monster is false, and so is a raid *minion*: Java
/// tracks that separately as `isRaidMinion()`, which the port answers with
/// [`minions::is_raid_minion`]. Callers that gate on either
/// (most of the boss-immunity checks) have to ask both.
pub(crate) fn is_raid_npc(world: &World, object_id: i32) -> bool {
    npc_template(world, object_id).is_some_and(data::npc_data::NpcTemplate::is_raid)
}

/// Java `WorldObject.isCreature()` — a player or an NPC, the only two creature
/// kinds this server models. Doors, static objects and ground items are not
/// creatures, and several handlers (`AdminEffects.performSocial`,
/// `TacticalSignUse`) refuse outright on anything that is not one.
pub(crate) fn is_creature(world: &World, object_id: i32) -> bool {
    world.objects.has_component::<Player>(&object_id)
        || world.objects.has_component::<Npc>(&object_id)
}

/// An NPC's template name, empty when the object is gone or has no template.
///
/// The NPC counterpart of [`clans::player_name_or_empty`] — the pet/servitor persist
/// paths and the summon UI all want a `String` and treat "no template" as no
/// name.
pub(crate) fn npc_name_or_empty(world: &World, object_id: i32) -> String {
    npc_template(world, object_id).map_or_default(|t| t.name.clone())
}

/// A **datapack** NPC's display name by template id — Java
/// `NpcData.getTemplate(npcId).getName()`, empty when no such template exists.
///
/// Distinct from [`npc_name_or_empty`], which takes a spawned object's id; this
/// answers for an NPC that need not be in the world at all (the admin spawn and
/// recall commands name a template before placing it).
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

/// The template id behind an object id, or `None` when there is no [`Npc`]
/// there at all — a player, a dropped item, or an id whose npc has already
/// despawned. Callers that want a sentinel spell it themselves (`.unwrap_or(0)`,
/// `map_or`), since 0 is a legitimate template id in some tables.
pub(crate) fn npc_id_of(world: &World, object_id: i32) -> Option<i32> {
    world.comp_opt::<Npc>(object_id).map(|npc| npc.npc_id)
}

/// Whether the object is an NPC of this template type, Java's `instanceof`.
pub(crate) fn is_of_type(world: &World, object_id: i32, type_name: &str) -> bool {
    npc_template(world, object_id).is_some_and(|t| t.type_name == type_name)
}

/// Where the NPC was spawned, `None` once it is gone.
pub(crate) fn spawn_loc_of(world: &World, object_id: i32) -> Option<(i32, i32, i32)> {
    world.comp_opt::<Npc>(object_id).map(|npc| npc.spawn_loc)
}

/// Whether an object id is a treasure chest — Java's `instanceof Chest`, which
/// the port reads off the template's `type_name`. `false` for anything that
/// isn't an NPC at all.
pub(crate) fn is_chest(world: &World, object_id: i32) -> bool {
    is_of_type(world, object_id, "Chest")
}
