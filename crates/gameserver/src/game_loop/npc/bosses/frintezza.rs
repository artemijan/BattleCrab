//! Last Imperial Tomb (Frintezza), an instanced boss encounter
//! (Java `ai/bosses/Frintezza/LastImperialTomb`). Native state machine driven by
//! the thin `last_imperial_tomb` QuestScript (talk/kill hooks),
//! mirroring Java's `LastImperialTomb extends AbstractInstance`.
//!
//! Playable end-to-end: entry + the room-crawl (`onKill` status 0→4, slice 1),
//! per-instance doors (slice 2), the intro cinematic (slice 3), Scarlet's
//! 80%/20% morphs → final form (slice 4), the fight loops — songs + demon/portrait
//! ecosystem + Dewdrop suicide (slice 4b) — and the finish cinematic (Frintezza's
//! death → doors reopen, slice 5), Scarlet's custom daemon-skill AI (Java
//! `ScarletVanHalisha`), and the crawl polish — the room aggro-nudge, the 5%
//! Dewdrop drop, and the song debuff (5008). Songs play at all four of Java's
//! sites — the intro, the first morph, the end of the second, and the 90 s
//! timer. The second morph and the finish run Java's camera steps one for one.

use crate::game_loop::helpers;
use crate::game_loop::space::position::maybe_position;

use crate::game_loop::space::instances;
use crate::game_loop::world::World;
use data::model::components::player::AdminFlags;
use data::model::components::space::{Movement, Position};
use network::server_packets;

pub(crate) mod fight;
pub(crate) mod intro;
pub(crate) mod scarlet_ai;

use intro::begin_intro;

pub(crate) const TEMPLATE_ID: i32 = 136;
/// The instance guide who lets a scroll-holder in.
pub(crate) const GUIDE: i32 = 32011;
/// The teleport cube spawned on victory; talking to it exits the instance.
pub(crate) const CUBE: i32 = 29061;
/// The alarm whose death opens the first room (Java `HALL_ALARM`).
const HALL_ALARM: i32 = 18328;

// The four door groups the crawl opens as each room is cleared.
const FIRST_ROOM_DOORS: &[i32] = &[
    17130051, 17130052, 17130053, 17130054, 17130055, 17130056, 17130057, 17130058,
];
const SECOND_ROOM_DOORS: &[i32] = &[
    17130061, 17130062, 17130063, 17130064, 17130065, 17130066, 17130067, 17130068, 17130069,
    17130070,
];
const FIRST_ROUTE_DOORS: &[i32] = &[17130042, 17130043];
const SECOND_ROUTE_DOORS: &[i32] = &[17130045, 17130046];

/// Open every door in a group for this instance (Java `world.openCloseDoor`).
fn open_doors(world: &mut World, instance_id: i32, doors: &[i32]) {
    for &door_id in doors {
        instances::open_close_door(world, instance_id, door_id, true);
    }
}

/// Build instance 136 and move one player in, with none of the template's
/// conditions — the tests' shortcut to the crawl. Play goes through
/// `enterInstance` (`scripts::ai::bosses::frintezza::last_imperial_tomb`).
#[cfg(test)]
pub(crate) fn try_enter(world: &mut World, player_oid: i32) -> bool {
    let Some(instance_id) = instances::create_from_template(world, TEMPLATE_ID) else {
        return false;
    };
    instances::enter(world, player_oid, instance_id);
    true
}

/// Java `onKill` for the crawl monsters — advance the room progression. Only the
/// dungeon status machine (0→4) is handled here; the boss-fight kill branches
/// (Scarlet2, demons, portraits) arrive with slice 4.
pub(crate) fn on_monster_killed(world: &mut World, killer_oid: i32, npc_oid: i32, npc_id: i32) {
    let instance_id = helpers::instance_of(world, killer_oid);
    if instance_id == 0 {
        return;
    }
    let status = world.instances.status(instance_id);

    // The alarm falls: open the first room and pour its guards out.
    if npc_id == HALL_ALARM && status == 0 {
        world.instances.set_status(instance_id, 1);
        let spawned = instances::spawn_group(world, instance_id, "room1");
        set_monsters_count(world, instance_id, spawned.len());
        open_doors(world, instance_id, FIRST_ROOM_DOORS);
        aggro_room(world, instance_id, &spawned, FIRST_ROOM_CENTER);
        return;
    }

    // A room-trash kill: Java reads the counter, decrements it, and advances the
    // status when the *old* value has already reached 0 (the last mob).
    let kill_count = world.instances.get_var(instance_id, "monstersCount");
    world
        .instances
        .set_var(instance_id, "monstersCount", kill_count - 1);
    if kill_count <= 0 {
        match status {
            1 => {
                world.instances.set_status(instance_id, 2);
                let spawned = instances::spawn_group(world, instance_id, "room2_part1");
                set_monsters_count(world, instance_id, spawned.len());
                open_doors(world, instance_id, FIRST_ROUTE_DOORS);
            }
            2 => {
                world.instances.set_status(instance_id, 3);
                let spawned = instances::spawn_group(world, instance_id, "room2_part2");
                set_monsters_count(world, instance_id, spawned.len());
                open_doors(world, instance_id, SECOND_ROOM_DOORS);
                aggro_room(world, instance_id, &spawned, SECOND_ROOM_CENTER);
            }
            3 => {
                world.instances.set_status(instance_id, 4);
                open_doors(world, instance_id, SECOND_ROUTE_DOORS);
                // The arena is cleared: after the wait, Frintezza's entrance.
                begin_intro(world, instance_id);
            }
            _ => {}
        }
    }

    // Java `if (getRandom(100) < 5) npc.dropItem(killer, DEWDROP, 1)` — the crawl
    // trash sometimes yields a Dewdrop of Destruction (used on the portraits).
    if world.roll(100) < 5
        && let Some(pos) = maybe_position(world, npc_oid)
    {
        crate::game_loop::items::ground_items::spawn_ground_item(
            world,
            DEWDROP_ITEM,
            1,
            0,
            pos.x,
            pos.y,
            pos.z,
            npc_oid,
            crate::game_loop::items::ground_items::DropSource::Npc,
        );
    }
}

/// `FIRST_ROOM_CENTER` / `SECOND_ROOM_CENTER`: where a room's guards go when
/// there is no one to attack.
const FIRST_ROOM_CENTER: (i32, i32, i32) = (-87904, -141296, -9168);
const SECOND_ROOM_CENTER: (i32, i32, i32) = (-87919, -147013, -9214);

/// Java `attackPlayer` for each guard of a fresh room: a random living,
/// visible member of the instance gets 500 hate and the guard runs at him;
/// with no one, it walks to the room's centre.
fn aggro_room(world: &mut World, instance_id: i32, room: &[i32], center: (i32, i32, i32)) {
    for &mob in room {
        let players: Vec<i32> = instance_members(world, instance_id)
            .into_iter()
            .filter(|&p| !helpers::is_dead(world, p) && !admin_flags(world, p).hidden)
            .collect();
        if players.is_empty() {
            crate::game_loop::ai::move_npc_to(world, mob, center.0, center.1, center.2);
            continue;
        }
        let target = players[world.roll(players.len() as i32) as usize];
        crate::game_loop::npc::minions::add_hate(world, mob, target, 500.0);
        crate::game_loop::ai::set_attack_intention(world, mob);
        crate::game_loop::ai::set_running(world, mob);
    }
}

/// Dewdrop of Destruction — the portrait-slaying consumable dropped by the crawl.
const DEWDROP_ITEM: i32 = 8556;

/// Java sets `monstersCount = getAliveNpcs().size() - 1`; right after a
/// `spawnGroup` the alive NPCs are exactly the group just spawned.
fn set_monsters_count(world: &mut World, instance_id: i32, spawned: usize) {
    let count = (spawned as i64 - 1).max(0);
    world.instances.set_var(instance_id, "monstersCount", count);
}

// ---------------------------------------------------------------------------
// The intro cinematic (Java `FRINTEZZA_INTRO_*`).
//
// A step-for-step port of Java's `FRINTEZZA_INTRO_START` and `_1`..`_20`, on a
// `ScheduledTask::FrintezzaIntro` machine: the 10-minute wait, the player
// freeze, the five camera dummies, the staged spawns (Frintezza → demons →
// Scarlet → portraits), all 20 `SpecialCamera` shots, the prelude skill and
// social beats, and the hand-back that starts the fight.
//
// Two things to know before touching the shots: their numbers are in the wire's
// order (see [`camera`]), and most of them are anchored on invisible `DUMMY`
// actors that are deleted the moment their last shot lands.
// ---------------------------------------------------------------------------

const FRINTEZZA: i32 = 29045;
/// `PORTRAIT_SPAWNS` — portrait `(id,x,y,z,heading)` then its demon (`id + 2`)
/// `(x,y,z,heading)`.
const PORTRAIT_SPAWNS: [[i32; 9]; 4] = [
    [
        29048, -89381, -153981, -9168, 3368, -89378, -153968, -9168, 3368,
    ],
    [
        29048, -86234, -152467, -9168, 37656, -86261, -152492, -9168, 37656,
    ],
    [
        29049, -89342, -152479, -9168, -5152, -89311, -152491, -9168, -5152,
    ],
    [
        29049, -86189, -153968, -9168, 29456, -86217, -153956, -9168, 29456,
    ],
];
const CUBE_POS: (i32, i32, i32) = (-87904, -141296, -9168);
/// Java `DUMMY` / `DUMMY2` — invisible actors that exist only to anchor camera
/// shots. The cinematic frames Frintezza's hall from points no real NPC stands
/// at, so the shots hang off these and Java deletes each one the moment its
/// last shot has played.
const DUMMY: i32 = 29052;
const DUMMY2: i32 = 29053;
const FRINTEZZA_DUMMY_POS: (i32, i32, i32, i32) = (-87784, -155083, -9087, 16048);
const OVERHEAD_DUMMY_POS: (i32, i32, i32, i32) = (-87784, -153298, -9175, 16384);
const PORTRAIT_DUMMY1_POS: (i32, i32, i32, i32) = (-89566, -153168, -9165, 16048);
const PORTRAIT_DUMMY3_POS: (i32, i32, i32, i32) = (-86004, -153168, -9165, 16048);
/// `sendPacketX`'s pivot — players west of this x get the left-hand shot.
const PORTRAIT_SPLIT_X: i32 = -87784;
/// The skill `scarletDummy` casts at `overheadDummy` as Scarlet rises.
const SCARLET_RISE_SKILL: i32 = 5004;
const FRINTEZZA_POS: (i32, i32, i32, i32) = (-87780, -155086, -9080, 16384);
const SCARLET_POS: (i32, i32, i32, i32) = (-87789, -153295, -9176, 16384);
const PRELUDE_SKILL: i32 = 5006;
/// NpcString 1000526 `MOURNFUL_CHORALE_PRELUDE`, the prelude's banner.
const MOURNFUL_CHORALE_PRELUDE: i32 = 1_000_526;
/// Java `FRINTEZZA_WAIT_TIME` — 10 minutes after the arena is cleared.
const INTRO_WAIT_MS: u64 = 10 * 60 * 1000;

/// One `SpecialCamera` shot to the instance, its numbers in the order the
/// script writes them, which is the order the client reads them in: force, two
/// angles, time, duration, turn, rise, wide screen, relative angle, and one
/// nobody knows.
///
/// F232. Java's overload for these ten names the fifth `range` and the sixth
/// `duration`, and hands them on one place off: the turn was lost, the rise
/// went out as the turn and the wide-screen mark as the rise.
#[allow(clippy::too_many_arguments)]
fn camera(
    world: &World,
    instance_id: i32,
    oid: i32,
    force: i32,
    a1: i32,
    a2: i32,
    time: i32,
    lasts: i32,
    turn: i32,
    rise: i32,
    wide: i32,
    rangle: i32,
    unk: i32,
) {
    instances::broadcast_to_instance(
        world,
        instance_id,
        &camera_packet(
            oid, force, a1, a2, time, lasts, turn, rise, wide, rangle, unk,
        ),
    );
}

/// [`camera`]'s packet, for the one shot that is not broadcast to everyone.
#[allow(clippy::too_many_arguments)]
fn camera_packet(
    oid: i32,
    force: i32,
    a1: i32,
    a2: i32,
    time: i32,
    lasts: i32,
    turn: i32,
    rise: i32,
    wide: i32,
    rangle: i32,
    unk: i32,
) -> Vec<u8> {
    server_packets::special_camera(
        oid, force, a1, a2, time, 0, lasts, turn, rise, wide, rangle, unk,
    )
}

/// Java's `sendPacketX`: members west of `x` get `left`, everyone else `right`.
/// Used once, to swing the portrait shot from whichever side the player is
/// standing on.
fn send_packet_x(world: &World, instance_id: i32, left: &[u8], right: &[u8], x: i32) {
    for member in instance_members(world, instance_id) {
        let Some(client_id) = helpers::client_for_player(world, member) else {
            continue;
        };
        let west = world
            .objects
            .get_component::<Position>(&member)
            .is_some_and(|p| p.x < x);
        helpers::send_to_client(
            world,
            client_id,
            if west { left.to_vec() } else { right.to_vec() },
        );
    }
}

/// Delete a cinematic dummy (Java `npc.deleteMe()`), clearing the instance var
/// so a torn-down cinematic cannot double-delete.
fn delete_dummy(world: &mut World, instance_id: i32, key: &str) {
    let oid = var_oid(world, instance_id, key);
    if oid == 0 {
        return;
    }
    world.instances.set_var(instance_id, key, 0);
    // Through the oid-deriving despawn — the old raw read fell back to region
    // (0, 0), silently corrupting that bucket of the npc-region index.
    crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
}

/// `SocialAction` to the instance.
fn social(world: &World, instance_id: i32, oid: i32, action: i32) {
    if oid == 0 {
        return;
    }
    instances::broadcast_to_instance(
        world,
        instance_id,
        &server_packets::social_action(oid, action),
    );
}

/// `disablePlayers` — freeze every member for the cinematic (Java also aborts
/// their cast/attack and clears the target; the paralyze flag blocks both).
fn disable_players(world: &mut World, instance_id: i32) {
    for member in instance_members(world, instance_id) {
        world.objects.remove_component::<Movement>(&member);
        set_paralyzed(world, member, true);
    }
}

/// `enablePlayers` — give control back once the cinematic ends.
fn enable_players(world: &mut World, instance_id: i32) {
    for member in instance_members(world, instance_id) {
        set_paralyzed(world, member, false);
    }
}

fn instance_members(world: &World, instance_id: i32) -> Vec<i32> {
    world
        .instances
        .get(instance_id)
        .map(|i| i.members.keys().copied().collect())
        .unwrap_or_default()
}

/// Spawn a cinematic actor already frozen (immobilized, and optionally
/// invulnerable) so it holds its pose until the fight begins.
fn spawn_frozen(
    world: &mut World,
    instance_id: i32,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
    invul: bool,
) -> Option<i32> {
    let oid = instances::spawn_npc(world, instance_id, npc_id, x, y, z, heading)?;
    set_frozen(world, oid, true, invul);
    Some(oid)
}

/// Set an NPC's paralyze + invulnerability directly (Java `setImmobilized` /
/// `disableAllSkills` + `setInvul`). The hand-back clears both, so an actor
/// spawned invulnerable actually becomes killable.
fn set_frozen(world: &mut World, oid: i32, paralyzed: bool, invul: bool) {
    let mut flags = admin_flags(world, oid);
    flags.paralyzed = paralyzed;
    flags.invul = invul;
    world.objects.add_components(&oid, flags);
}

fn set_paralyzed(world: &mut World, player_oid: i32, on: bool) {
    let mut flags = admin_flags(world, player_oid);
    flags.paralyzed = on;
    world.objects.add_components(&player_oid, flags);
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

fn admin_flags(world: &World, oid: i32) -> AdminFlags {
    world
        .objects
        .get_component::<AdminFlags>(&oid)
        .copied()
        .unwrap_or_default()
}

/// Read an object-ref parameter stored as an object id (0 when unset).
fn var_oid(world: &World, instance_id: i32, key: &str) -> i32 {
    world.instances.get_var(instance_id, key) as i32
}

// ---------------------------------------------------------------------------
// The boss fight (Java the `SCARLET_*_MORPH` / `onKill SCARLET2` branches).
//
// Scarlet's two morphs — at 80 % HP a first-morph cast, at 20 % the second
// morph that replaces Scarlet1 (29046) with its final form Scarlet2 (29047) —
// and the finish when Scarlet2 falls.
// ---------------------------------------------------------------------------

/// Scarlet's first form (morphs) and final form (Java `SCARLET1`/`SCARLET2`).
pub(crate) const SCARLET1: i32 = 29046;
pub(crate) const SCARLET2: i32 = 29047;
const FIRST_MORPH_SKILL: i32 = 5017;
/// `INTRO_SKILL`: Scarlet's cast as she wakes at `FRINTEZZA_INTRO_20`.
const INTRO_SKILL: i32 = 5004;
/// `FIRST_SCARLET_WEAPON` (right hand) and `SECOND_SCARLET_WEAPON` (left).
const FIRST_SCARLET_WEAPON: i32 = 8204;
const SECOND_SCARLET_WEAPON: i32 = 7903;
/// `PORTRAITS` and `DEMONS`.
const PORTRAIT_IDS: [i32; 2] = [29048, 29049];
const DEMON_IDS: [i32; 2] = [29050, 29051];

// (`SCARLET1` is also the intro spawn id above.)

// Fight step ids.
const STEP_FIRST_MORPH: u8 = 1;
const STEP_SECOND_MORPH: u8 = 2;
/// `SCARLET_SECOND_MORPH_CAMERA_n` is step `MORPH_CAMERA + n` (1-9).
pub(crate) const MORPH_CAMERA: u8 = 10;

/// `world.getAliveNpcs(ids)`.
fn alive_in_instance(world: &World, instance_id: i32, ids: &[i32]) -> Vec<i32> {
    world
        .instances
        .get(instance_id)
        .map(|i| {
            i.npcs
                .iter()
                .copied()
                .filter(|&oid| {
                    crate::game_loop::npc::npc_id_of(world, oid).is_some_and(|id| ids.contains(&id))
                        && !helpers::is_dead(world, oid)
                })
                .collect()
        })
        .unwrap_or_default()
}
