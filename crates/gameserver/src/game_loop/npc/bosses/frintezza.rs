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

use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, skills};

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::instances;
use crate::game_loop::world::World;
use data::model::components::player::AdminFlags;
use data::model::components::space::{Movement, Position};
use data::model::ticks::ms_to_ticks;
use network::server_packets;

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

/// Arm the intro (Java `startQuestTimer("FRINTEZZA_INTRO_START", 10 min)`).
fn begin_intro(world: &mut World, instance_id: i32) {
    schedule_intro(world, instance_id, 0, INTRO_WAIT_MS);
}

fn schedule_intro(world: &mut World, instance_id: i32, step: u8, delay_ms: u64) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms).max(1),
        ScheduledTask::FrintezzaIntro { instance_id, step },
    );
}

/// One beat of the intro — Java's `FRINTEZZA_INTRO_START` and `_1`..`_20`, one
/// step each and with Java's own delays, so the whole cinematic runs to the
/// same 82 s it does upstream. (It used to collapse into six functional
/// milestones with the camera work abbreviated; the collapse also drifted the
/// total by about 14 s.)
pub(crate) fn handle_intro_step(world: &mut World, instance_id: i32, step: u8) {
    if !world.instances.contains(instance_id) {
        return; // the instance was torn down mid-cinematic
    }
    let frintezza = || var_oid(world, instance_id, "frintezza");
    match step {
        // INTRO_START: the earth shakes. Java arms _1 and _2 as two independent
        // timers off this one, so the door/cube beat and the actor spawn are not
        // chained — they are 17 s and 20 s from here.
        0 => {
            instances::broadcast_to_instance(
                world,
                instance_id,
                &server_packets::earthquake(-87784, -155083, -9087, 45, 27),
            );
            schedule_intro(world, instance_id, 1, 17_000);
            schedule_intro(world, instance_id, 2, 20_000);
        }
        // INTRO_1: the arena seals and the teleport cube appears for anyone who
        // wants out.
        1 => {
            for group in [
                FIRST_ROOM_DOORS,
                FIRST_ROUTE_DOORS,
                SECOND_ROOM_DOORS,
                SECOND_ROUTE_DOORS,
            ] {
                for &door_id in group {
                    instances::open_close_door(world, instance_id, door_id, false);
                }
            }
            instances::spawn_npc(
                world,
                instance_id,
                CUBE,
                CUBE_POS.0,
                CUBE_POS.1,
                CUBE_POS.2,
                0,
            );
        }
        // INTRO_2: the camera dummies go up, the party freezes, and Frintezza
        // rises with the four immobilised demons.
        2 => {
            for (key, id, pos) in [
                ("frintezzaDummy", DUMMY, FRINTEZZA_DUMMY_POS),
                ("overheadDummy", DUMMY, OVERHEAD_DUMMY_POS),
                ("portraitDummy1", DUMMY, PORTRAIT_DUMMY1_POS),
                ("portraitDummy3", DUMMY, PORTRAIT_DUMMY3_POS),
                ("scarletDummy", DUMMY2, OVERHEAD_DUMMY_POS),
            ] {
                if let Some(oid) =
                    instances::spawn_npc(world, instance_id, id, pos.0, pos.1, pos.2, pos.3)
                {
                    world.instances.set_var(instance_id, key, oid as i64);
                }
            }
            // `overheadDummy.setCollisionHeight(600)` + its `NpcInfo` resend —
            // the shot that looks down the hall is framed off this inflated
            // box, so without it the angle is wrong rather than merely missing.
            let overhead = var_oid(world, instance_id, "overheadDummy");
            if overhead != 0 {
                if let Some(c) = world
                    .objects
                    .get_component_mut::<data::model::components::space::Collision>(&overhead)
                {
                    c.height = 600.0;
                }
                if let Some(pkt) =
                    crate::game_loop::space::visibility::npc_info_bytes(world, overhead)
                {
                    instances::broadcast_to_instance(world, instance_id, &pkt);
                }
            }
            disable_players(world, instance_id);
            camera(
                world,
                instance_id,
                overhead,
                0,
                75,
                89,
                0,
                100,
                0,
                0,
                1,
                0,
                0,
            );
            camera(
                world,
                instance_id,
                overhead,
                300,
                90,
                10,
                6500,
                7000,
                0,
                0,
                1,
                0,
                0,
            );

            if let Some(f) = spawn_frozen(
                world,
                instance_id,
                FRINTEZZA,
                FRINTEZZA_POS.0,
                FRINTEZZA_POS.1,
                FRINTEZZA_POS.2,
                FRINTEZZA_POS.3,
                true,
            ) {
                world.instances.set_var(instance_id, "frintezza", f as i64);
            }
            for (i, sp) in PORTRAIT_SPAWNS.iter().enumerate() {
                if let Some(demon) = spawn_frozen(
                    world,
                    instance_id,
                    sp[0] + 2,
                    sp[5],
                    sp[6],
                    sp[7],
                    sp[8],
                    false,
                ) {
                    world
                        .instances
                        .set_var(instance_id, &format!("demon{i}"), demon as i64);
                }
            }
            schedule_intro(world, instance_id, 3, 6_500);
        }
        // INTRO_3/_4: the long push down the hall onto Frintezza's dais.
        3 => {
            let d = var_oid(world, instance_id, "frintezzaDummy");
            camera(
                world,
                instance_id,
                d,
                1800,
                90,
                8,
                6500,
                7000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_intro(world, instance_id, 4, 900);
        }
        4 => {
            let d = var_oid(world, instance_id, "frintezzaDummy");
            camera(
                world,
                instance_id,
                d,
                140,
                90,
                10,
                2500,
                4500,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_intro(world, instance_id, 5, 4_000);
        }
        // INTRO_5: cut to Frintezza himself. Java sends the same framing twice,
        // a 1 s shot and a 12 s one — the first snaps, the second holds.
        5 => {
            let f = frintezza();
            camera(world, instance_id, f, 40, 75, 10, 0, 1000, 0, 0, 1, 0, 0);
            camera(world, instance_id, f, 40, 75, 10, 0, 12000, 0, 0, 1, 0, 0);
            schedule_intro(world, instance_id, 6, 1_350);
        }
        // INTRO_6: Frintezza stirs, and the dummy that framed the approach goes.
        6 => {
            social(world, instance_id, frintezza(), 2);
            delete_dummy(world, instance_id, "frintezzaDummy");
            schedule_intro(world, instance_id, 7, 8_000);
        }
        // INTRO_7/_8: the demons wake in pairs — the inner two, then the outer
        // two under a shot that swings from whichever side the viewer stands.
        7 => {
            for i in [1, 2] {
                social(
                    world,
                    instance_id,
                    var_oid(world, instance_id, &format!("demon{i}")),
                    1,
                );
            }
            schedule_intro(world, instance_id, 8, 400);
        }
        8 => {
            for i in [0, 3] {
                social(
                    world,
                    instance_id,
                    var_oid(world, instance_id, &format!("demon{i}")),
                    1,
                );
            }
            let d1 = var_oid(world, instance_id, "portraitDummy1");
            let d3 = var_oid(world, instance_id, "portraitDummy3");
            for dur in [1000, 10000] {
                let left = camera_packet(d1, 1000, 118, 0, 0, dur, 0, 0, 1, 0, 0);
                let right = camera_packet(d3, 1000, 62, 0, 0, dur, 0, 0, 1, 0, 0);
                send_packet_x(world, instance_id, &left, &right, PORTRAIT_SPLIT_X);
            }
            schedule_intro(world, instance_id, 9, 2_000);
        }
        // INTRO_9: back to Frintezza, who raises the baton; the portrait dummies
        // have played their part.
        9 => {
            let f = frintezza();
            camera(world, instance_id, f, 240, 90, 0, 0, 1000, 0, 0, 1, 0, 0);
            camera(
                world,
                instance_id,
                f,
                240,
                90,
                25,
                5500,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            social(world, instance_id, f, 3);
            delete_dummy(world, instance_id, "portraitDummy1");
            delete_dummy(world, instance_id, "portraitDummy3");
            schedule_intro(world, instance_id, 10, 4_500);
        }
        // INTRO_10/_11: the same over-the-shoulder framing held twice.
        10 => {
            camera(
                world,
                instance_id,
                frintezza(),
                100,
                195,
                35,
                0,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_intro(world, instance_id, 11, 700);
        }
        11 => {
            camera(
                world,
                instance_id,
                frintezza(),
                100,
                195,
                35,
                0,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_intro(world, instance_id, 12, 1_300);
        }
        // INTRO_12: the Mournful Chorale Prelude — screen text, the pull-back,
        // and the 34 s cast that carries the rest of the cinematic.
        12 => {
            let f = frintezza();
            instances::broadcast_to_instance(
                world,
                instance_id,
                &server_packets::ex_show_screen_message_npc_string(
                    MOURNFUL_CHORALE_PRELUDE,
                    2,
                    5000,
                    &[],
                ),
            );
            camera(
                world,
                instance_id,
                f,
                120,
                180,
                45,
                1500,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            if f != 0
                && let Some(p) = maybe_position(world, f)
            {
                let src = (f, p.x, p.y, p.z);
                instances::broadcast_to_instance(
                    world,
                    instance_id,
                    &server_packets::magic_skill_use_raw(
                        src,
                        src,
                        PRELUDE_SKILL,
                        1,
                        34000,
                        0,
                        None,
                    ),
                );
            }
            schedule_intro(world, instance_id, 13, 1_500);
        }
        13 => {
            camera(
                world,
                instance_id,
                frintezza(),
                520,
                135,
                45,
                8000,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_intro(world, instance_id, 14, 7_500);
        }
        14 => {
            camera(
                world,
                instance_id,
                frintezza(),
                1500,
                110,
                25,
                10000,
                13000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_intro(world, instance_id, 15, 9_500);
        }
        // INTRO_15: the camera lifts overhead and `scarletDummy` casts at it —
        // the effect that reads as the floor breaking open.
        15 => {
            let overhead = var_oid(world, instance_id, "overheadDummy");
            let scarlet_dummy = var_oid(world, instance_id, "scarletDummy");
            camera(
                world,
                instance_id,
                overhead,
                930,
                160,
                10,
                0,
                1000,
                0,
                0,
                1,
                0,
                0,
            );
            camera(
                world,
                instance_id,
                overhead,
                1000,
                180,
                0,
                0,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            if overhead != 0
                && scarlet_dummy != 0
                && let (Some(sp), Some(tp)) = (
                    maybe_position(world, scarlet_dummy),
                    maybe_position(world, overhead),
                )
            {
                instances::broadcast_to_instance(
                    world,
                    instance_id,
                    &server_packets::magic_skill_use_raw(
                        (scarlet_dummy, sp.x, sp.y, sp.z),
                        (overhead, tp.x, tp.y, tp.z),
                        SCARLET_RISE_SKILL,
                        1,
                        5800,
                        0,
                        None,
                    ),
                );
            }
            schedule_intro(world, instance_id, 16, 5_000);
        }
        // INTRO_16: Scarlet takes the field, still invulnerable and immobile.
        16 => {
            if let Some(scarlet) = spawn_frozen(
                world,
                instance_id,
                SCARLET1,
                SCARLET_POS.0,
                SCARLET_POS.1,
                SCARLET_POS.2,
                SCARLET_POS.3,
                true,
            ) {
                world
                    .instances
                    .set_var(instance_id, "activeScarlet", scarlet as i64);
                hold_weapon(world, scarlet, FIRST_SCARLET_WEAPON, false);
                social(world, instance_id, scarlet, 3);
            }
            let d = var_oid(world, instance_id, "scarletDummy");
            camera(
                world,
                instance_id,
                d,
                800,
                180,
                10,
                1000,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_intro(world, instance_id, 17, 2_100);
        }
        17 => {
            let scarlet = var_oid(world, instance_id, "activeScarlet");
            camera(
                world,
                instance_id,
                scarlet,
                300,
                60,
                8,
                0,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_intro(world, instance_id, 18, 2_000);
        }
        // INTRO_18: the last shot, and the song starts under it.
        18 => {
            let scarlet = var_oid(world, instance_id, "activeScarlet");
            camera(
                world,
                instance_id,
                scarlet,
                500,
                90,
                10,
                3000,
                5000,
                0,
                0,
                1,
                0,
                0,
            );
            play_song(world, instance_id);
            schedule_intro(world, instance_id, 19, 3_000);
        }
        // INTRO_19: the four portrait pillars appear and the last dummies go.
        19 => {
            for (i, sp) in PORTRAIT_SPAWNS.iter().enumerate() {
                if let Some(portrait) =
                    instances::spawn_npc(world, instance_id, sp[0], sp[1], sp[2], sp[3], sp[4])
                {
                    world
                        .instances
                        .set_var(instance_id, &format!("portrait{i}"), portrait as i64);
                }
            }
            delete_dummy(world, instance_id, "overheadDummy");
            delete_dummy(world, instance_id, "scarletDummy");
            schedule_intro(world, instance_id, 20, 2_000);
        }
        // INTRO_20: hand control back — Scarlet and the demons wake, Frintezza
        // keeps its invulnerability, and the fight is on.
        20 => {
            for i in 0..PORTRAIT_SPAWNS.len() {
                let demon = var_oid(world, instance_id, &format!("demon{i}"));
                if demon != 0 {
                    set_frozen(world, demon, false, false);
                }
            }
            let scarlet = var_oid(world, instance_id, "activeScarlet");
            if scarlet != 0 {
                set_frozen(world, scarlet, false, false);
                // `setRunning()` and `doCast(INTRO_SKILL)`: she rises casting.
                crate::game_loop::ai::set_running(world, scarlet);
                crate::game_loop::npc::cast::cast_skill(world, scarlet, scarlet, INTRO_SKILL, 1);
            }
            enable_players(world, instance_id);
            world.instances.set_var(instance_id, "fightActive", 1);
            // The four intro demons seed the count; the portraits emit the rest.
            world
                .instances
                .set_var(instance_id, "demonCount", PORTRAIT_SPAWNS.len() as i64);
            // The song itself already started at INTRO_18; this only arms the
            // 90 s repeat.
            schedule_song(world, instance_id);
            schedule_demons(world, instance_id);
        }
        _ => {}
    }
}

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
    crate::game_loop::npc::despawn_npc_by_oid(world, oid);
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

/// Java `onAttack(SCARLET1)`: cross the 80 % / 20 % HP thresholds once each,
/// arming the morphs. `scarlet_oid` is the struck Scarlet.
pub(crate) fn on_scarlet_attack(world: &mut World, scarlet_oid: i32, npc_id: i32) {
    let instance_id = helpers::instance_of(world, scarlet_oid);
    if instance_id == 0 {
        return;
    }
    // Both forms wake their skill AI on the first blow (Java `onAttack` arms the
    // ATTACK/RANDOM_TARGET timers).
    arm_scarlet_ai(world, instance_id);

    if npc_id != SCARLET1 {
        return; // only the first form morphs
    }
    let Some((cur, max)) = helpers::hp_pair(world, scarlet_oid) else {
        return;
    };
    let mut sv = world
        .objects
        .get_component::<data::model::npc::Npc>(&scarlet_oid)
        .map_or(0, |n| n.script_value);

    // Two checks, not one: a blow that takes her from above 80 % to below
    // 20 % arms both morphs, as Java's two separate `if`s do.
    if sv == 0 && cur < max * 0.80 {
        sv = 1;
        set_script_value(world, scarlet_oid, sv);
        schedule_fight(world, instance_id, STEP_FIRST_MORPH, 1000);
    }
    if sv == 1 && cur < max * 0.20 {
        set_script_value(world, scarlet_oid, 2);
        schedule_fight(world, instance_id, STEP_SECOND_MORPH, 1000);
    }
}

/// Java `onKill(SCARLET2)`: the final form falls — cut Frintezza's song and roll
/// the finish cinematic (its death, then the doors reopen).
pub(crate) fn on_scarlet_killed(world: &mut World, killer_oid: i32) {
    let instance_id = helpers::instance_of(world, killer_oid);
    if instance_id == 0 {
        return;
    }
    // The song loops stop the moment the fight is won.
    world.instances.set_var(instance_id, "fightActive", 0);
    world
        .instances
        .set_var(instance_id, "finisher", killer_oid as i64);
    let frintezza = var_oid(world, instance_id, "frintezza");
    if frintezza != 0 {
        instances::broadcast_to_instance(
            world,
            instance_id,
            &server_packets::magic_skill_canceld(frintezza),
        );
    }
    schedule_finish(world, instance_id, 0, 500);
    // `killPortraitsAndDemons`, then `finishInstance()`: the instance closes
    // after the configured minutes.
    for oid in alive_in_instance(world, instance_id, &DEMON_IDS)
        .into_iter()
        .chain(alive_in_instance(world, instance_id, &PORTRAIT_IDS))
    {
        crate::game_loop::npc::npc_do_die(world, oid, 0);
    }
    for i in 0..PORTRAIT_SPAWNS.len() {
        world
            .instances
            .set_var(instance_id, &format!("portrait{i}"), 0);
    }
    world.instances.set_var(instance_id, "demonCount", 0);
    let minutes = world.cfg.general.instance_finish_time_min;
    instances::finish_instance(world, instance_id, minutes);
}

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

/// `setRHandId` / `setLHandId`, and her `NpcInfo` again so it shows.
fn hold_weapon(world: &mut World, oid: i32, item_id: i32, left_hand: bool) {
    if let Some(n) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&oid)
    {
        if left_hand {
            n.lhand_override = Some(item_id);
        } else {
            n.rhand_override = Some(item_id);
        }
    }
    crate::game_loop::npc::introduce_npc(world, oid);
}

fn schedule_finish(world: &mut World, instance_id: i32, step: u8, delay_ms: u64) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms).max(1),
        ScheduledTask::FrintezzaFinish { instance_id, step },
    );
}

/// The finish cinematic, Java's `FINISH_CAMERA_1` .. `_5`: two shots of the
/// fallen Scarlet; 7.4 s later Frintezza dies by the hand that felled her,
/// and from 7.5 s three more shots of him; the doors reopen 16 s after that.
pub(crate) fn handle_finish_step(world: &mut World, instance_id: i32, step: u8) {
    if !world.instances.contains(instance_id) {
        return;
    }
    let frintezza = var_oid(world, instance_id, "frintezza");
    let heading = world.instances.get_var(instance_id, "newHeading") as i32;
    match step {
        0 => {
            let scarlet = var_oid(world, instance_id, "activeScarlet");
            if scarlet != 0 {
                camera(
                    world,
                    instance_id,
                    scarlet,
                    300,
                    heading - 180,
                    5,
                    0,
                    7000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
                camera(
                    world,
                    instance_id,
                    scarlet,
                    200,
                    heading,
                    85,
                    4000,
                    10000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
            }
            schedule_finish(world, instance_id, 1, 7400);
            schedule_finish(world, instance_id, 2, 7500);
        }
        // `frintezza.doDie(player)`; his invulnerability does not stop it.
        1 => {
            if frintezza != 0 {
                set_frozen(world, frintezza, false, false);
                let finisher = var_oid(world, instance_id, "finisher");
                crate::game_loop::npc::npc_do_die(world, frintezza, finisher);
            }
        }
        2 => {
            if frintezza != 0 {
                camera(
                    world,
                    instance_id,
                    frintezza,
                    100,
                    120,
                    5,
                    0,
                    7000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
                camera(
                    world,
                    instance_id,
                    frintezza,
                    100,
                    90,
                    5,
                    5000,
                    15000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
            }
            schedule_finish(world, instance_id, 3, 7000);
        }
        3 => {
            if frintezza != 0 {
                camera(
                    world,
                    instance_id,
                    frintezza,
                    900,
                    90,
                    25,
                    7000,
                    10000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
            }
            schedule_finish(world, instance_id, 4, 9000);
        }
        // Every door opens again and control returns for the way out.
        4 => {
            for group in [
                FIRST_ROOM_DOORS,
                FIRST_ROUTE_DOORS,
                SECOND_ROOM_DOORS,
                SECOND_ROUTE_DOORS,
            ] {
                open_doors(world, instance_id, group);
            }
            enable_players(world, instance_id);
            world.instances.set_var(instance_id, "cleared", 1);
        }
        _ => {}
    }
}

fn handle_fight_step_inner(world: &mut World, instance_id: i32, step: u8) {
    let scarlet = var_oid(world, instance_id, "activeScarlet");
    let frintezza = var_oid(world, instance_id, "frintezza");
    let heading = world.instances.get_var(instance_id, "newHeading") as i32;
    match step {
        // SCARLET_FIRST_MORPH: she casts 5017, and Frintezza plays.
        STEP_FIRST_MORPH => {
            if scarlet != 0 {
                crate::game_loop::npc::cast::cast_skill(
                    world,
                    scarlet,
                    scarlet,
                    FIRST_MORPH_SKILL,
                    1,
                );
            }
            play_song(world, instance_id);
        }
        // SCARLET_SECOND_MORPH: the party, the demons and Scarlet freeze; the
        // song is cut and its 90 s timer starts over.
        STEP_SECOND_MORPH => {
            disable_players(world, instance_id);
            set_demons_frozen(world, instance_id, true);
            if scarlet != 0 {
                crate::game_loop::combat::abort_attack(world, scarlet);
                crate::game_loop::skills::cast::abort_cast(world, scarlet);
                set_frozen(world, scarlet, true, true);
            }
            if frintezza != 0 {
                instances::broadcast_to_instance(
                    world,
                    instance_id,
                    &server_packets::magic_skill_canceld(frintezza),
                );
            }
            schedule_song(world, instance_id);
            schedule_fight(world, instance_id, MORPH_CAMERA + 1, 2000);
        }
        // `_CAMERA_1`: Frintezza gestures; the shot snaps in, then holds.
        s if s == MORPH_CAMERA + 1 => {
            social(world, instance_id, frintezza, 4);
            camera(
                world,
                instance_id,
                frintezza,
                250,
                120,
                15,
                0,
                1000,
                0,
                0,
                1,
                0,
                0,
            );
            camera(
                world,
                instance_id,
                frintezza,
                250,
                120,
                15,
                0,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_fight(world, instance_id, MORPH_CAMERA + 2, 7000);
        }
        // `_CAMERA_2`: the Mournful Chorale Prelude again.
        s if s == MORPH_CAMERA + 2 => {
            instances::broadcast_to_instance(
                world,
                instance_id,
                &server_packets::ex_show_screen_message_npc_string(
                    MOURNFUL_CHORALE_PRELUDE,
                    2,
                    5000,
                    &[],
                ),
            );
            camera(
                world,
                instance_id,
                frintezza,
                500,
                70,
                15,
                3000,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            if let Some(p) = maybe_position(world, frintezza) {
                let src = (frintezza, p.x, p.y, p.z);
                instances::broadcast_to_instance(
                    world,
                    instance_id,
                    &server_packets::magic_skill_use_raw(
                        src,
                        src,
                        PRELUDE_SKILL,
                        1,
                        34000,
                        0,
                        None,
                    ),
                );
            }
            schedule_fight(world, instance_id, MORPH_CAMERA + 3, 3000);
        }
        s if s == MORPH_CAMERA + 3 => {
            camera(
                world,
                instance_id,
                frintezza,
                2500,
                90,
                12,
                6000,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_fight(world, instance_id, MORPH_CAMERA + 4, 3000);
        }
        // `_CAMERA_4`: the shot turns to face Scarlet; where she stands is
        // kept for her final form.
        s if s == MORPH_CAMERA + 4 => {
            let (x, y, z, h) = world
                .objects
                .get_component::<Position>(&scarlet)
                .map(|p| (p.x, p.y, p.z, p.heading))
                .unwrap_or(SCARLET_POS);
            let heading = facing_heading(h);
            for (key, value) in [
                ("scarletX", x),
                ("scarletY", y),
                ("scarletZ", z),
                ("scarletH", h),
                ("newHeading", heading),
            ] {
                world.instances.set_var(instance_id, key, i64::from(value));
            }
            camera(
                world,
                instance_id,
                scarlet,
                250,
                heading,
                12,
                0,
                1000,
                0,
                0,
                1,
                0,
                0,
            );
            camera(
                world,
                instance_id,
                scarlet,
                250,
                heading,
                12,
                0,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_fight(world, instance_id, MORPH_CAMERA + 5, 500);
        }
        // `_CAMERA_5`: the first form dies by her own hand.
        s if s == MORPH_CAMERA + 5 => {
            if scarlet != 0 {
                crate::game_loop::npc::npc_do_die(world, scarlet, scarlet);
            }
            camera(
                world,
                instance_id,
                scarlet,
                450,
                heading,
                14,
                8000,
                8000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_fight(world, instance_id, MORPH_CAMERA + 6, 6250);
            schedule_fight(world, instance_id, MORPH_CAMERA + 7, 7200);
        }
        s if s == MORPH_CAMERA + 6 => {
            if scarlet != 0 {
                crate::game_loop::npc::despawn_npc_by_oid(world, scarlet);
            }
        }
        // `_CAMERA_7`: the final form rises where the first one fell.
        s if s == MORPH_CAMERA + 7 => {
            let at = |key: &str| world.instances.get_var(instance_id, key) as i32;
            let (x, y, z, h) = (
                at("scarletX"),
                at("scarletY"),
                at("scarletZ"),
                at("scarletH"),
            );
            if let Some(scarlet2) = spawn_frozen(world, instance_id, SCARLET2, x, y, z, h, true) {
                world
                    .instances
                    .set_var(instance_id, "activeScarlet", scarlet2 as i64);
                hold_weapon(world, scarlet2, SECOND_SCARLET_WEAPON, true);
                camera(
                    world,
                    instance_id,
                    scarlet2,
                    450,
                    heading,
                    12,
                    500,
                    14000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
            }
            schedule_fight(world, instance_id, MORPH_CAMERA + 8, 8100);
        }
        s if s == MORPH_CAMERA + 8 => {
            social(world, instance_id, scarlet, 2);
            schedule_fight(world, instance_id, MORPH_CAMERA + 9, 9000);
        }
        // `_CAMERA_9`: she wakes, the party and the demons with her, and
        // Frintezza plays.
        s if s == MORPH_CAMERA + 9 => {
            if scarlet != 0 {
                set_frozen(world, scarlet, false, false);
            }
            enable_players(world, instance_id);
            set_demons_frozen(world, instance_id, false);
            play_song(world, instance_id);
        }
        _ => {}
    }
}

/// `_CAMERA_4`'s turn: the reverse of Scarlet's heading, in degrees.
fn facing_heading(heading: i32) -> i32 {
    let degrees = (f64::from(heading) / 182.044444444) as i32;
    if heading < 32768 {
        (180 - degrees).abs()
    } else {
        (540 - degrees).abs()
    }
}

/// `deactivateDemons` / `activateDemons`: rooted and silenced, or free.
fn set_demons_frozen(world: &mut World, instance_id: i32, frozen: bool) {
    for demon in alive_in_instance(world, instance_id, &DEMON_IDS) {
        let invul = admin_flags(world, demon).invul;
        set_frozen(world, demon, frozen, invul);
    }
}

/// Dispatch entry (guards a torn-down instance).
pub(crate) fn handle_fight_step(world: &mut World, instance_id: i32, step: u8) {
    if !world.instances.contains(instance_id) {
        return;
    }
    handle_fight_step_inner(world, instance_id, step);
}

fn schedule_fight(world: &mut World, instance_id: i32, step: u8, delay_ms: u64) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms).max(1),
        ScheduledTask::FrintezzaFight { instance_id, step },
    );
}

fn set_script_value(world: &mut World, oid: i32, value: i32) {
    if let Some(n) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&oid)
    {
        n.script_value = value;
    }
}

// ---------------------------------------------------------------------------
// The fight loops (Java `PLAY_RANDOM_SONG`, `SPAWN_DEMONS`, the Dewdrop suicide
// and the demon/portrait `onKill` bookkeeping). Slice 4b.
// ---------------------------------------------------------------------------

const SONG_INTERVAL_MS: u64 = 90_000;
const DEMON_INTERVAL_MS: u64 = 20_000;
/// Java `MAX_DEMONS`.
const MAX_DEMONS: i64 = 24;
const SONG_SKILL: i32 = 5007;
/// The song's matching debuff (Java `skillEffect = SkillHolder(5008, random)`).
const SONG_EFFECT_SKILL: i32 = 5008;
/// The five songs' banners (Java `SKILL_MSG`, by song level 1-5): NpcStrings
/// 1000522 Requiem of Hatred, 1000527 Rondo of Solitude, 1000524 Frenetic
/// Toccata, 1000523 Fugue of Jubilation, 1000525 Hypnotic Mazurka.
const SONG_MSGS: [i32; 5] = [1_000_522, 1_000_527, 1_000_524, 1_000_523, 1_000_525];

/// `startQuestTimer("PLAY_RANDOM_SONG", 90 s)`. The tick it is due on is kept
/// so a re-arm (`cancelQuestTimer` + `startQuestTimer` at the second morph)
/// leaves the older one stale.
fn schedule_song(world: &mut World, instance_id: i32) {
    let at = world.tick + ms_to_ticks(SONG_INTERVAL_MS);
    world.instances.set_var(instance_id, "songAt", at as i64);
    world
        .scheduler
        .schedule(at, ScheduledTask::FrintezzaSong { instance_id });
}

fn schedule_demons(world: &mut World, instance_id: i32) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(DEMON_INTERVAL_MS),
        ScheduledTask::FrintezzaDemons { instance_id },
    );
}

/// The `PLAY_RANDOM_SONG` **timer**: play a song, then re-arm while the fight
/// lasts.
///
/// Kept separate from [`play_song`] on purpose. Java's `playRandomSong` only
/// performs; the 90 s re-arm lives in the timer case that calls it. The morph
/// steps call it too, and folding the re-arm in here would give every morph its
/// own duplicate song timer.
pub(crate) fn handle_song(world: &mut World, instance_id: i32) {
    if world.instances.get_var(instance_id, "fightActive") == 0
        || (world.tick as i64) < world.instances.get_var(instance_id, "songAt")
    {
        return; // over, or cancelled and re-armed
    }
    play_song(world, instance_id);
    schedule_song(world, instance_id);
}

/// Java `playRandomSong` — Frintezza performs one of five songs: the name on
/// screen, the 5007 animation, and the matching 5008 debuff on every player in
/// the instance.
///
/// Java's `isPlayingSong` guard is not ported because it cannot fire: the flag
/// is set true on entry and false again before the method returns, and nothing
/// else ever sets it, so the check only ever sees `false`.
fn play_song(world: &mut World, instance_id: i32) {
    let frintezza = var_oid(world, instance_id, "frintezza");
    let n = world.roll(SONG_MSGS.len() as i32) as usize;
    instances::broadcast_to_instance(
        world,
        instance_id,
        &server_packets::ex_show_screen_message_npc_string_effect(SONG_MSGS[n], 2, 4000, true, &[]),
    );
    if frintezza != 0 {
        if let Some(p) = maybe_position(world, frintezza) {
            // `skill.getSkill().getHitTime()`: the song's own length.
            let hit_time =
                skills::skill_by_id(world, SONG_SKILL, n as i32 + 1).map_or(0, |s| s.hit_time);
            let src = (frintezza, p.x, p.y, p.z);
            instances::broadcast_to_instance(
                world,
                instance_id,
                &server_packets::magic_skill_use_raw(
                    src,
                    src,
                    SONG_SKILL,
                    n as i32 + 1,
                    hit_time,
                    0,
                    None,
                ),
            );
        }
        // Java `for player: frintezza.setTarget(player); frintezza.doCast(5008)`
        // — the song's matching debuff is meant for everyone (the animation
        // above is the 5007 half). Java's casts come back to back, so the first
        // occupies him and the rest are refused: only one player is ever sung
        // to (J, fixed). Each player gets the effect, with his own land roll
        // (`activateRate` 10 for the two hostile songs), as a cast would.
        let level = n as i32 + 1;
        if let Some(skill) = skills::skill_by_id(world, SONG_EFFECT_SKILL, level) {
            for player in instance_members(world, instance_id) {
                skills::effects::apply_skill_effects(world, frintezza, player, &skill);
            }
        }
    }
}

/// `SPAWN_DEMONS`: each still-standing portrait emits one demon (capped at
/// `MAX_DEMONS` alive), then the timer re-arms while any portrait remains.
pub(crate) fn handle_demon_spawn(world: &mut World, instance_id: i32) {
    if world.instances.get_var(instance_id, "fightActive") == 0 {
        return;
    }
    let mut any_portrait = false;
    for (i, s) in PORTRAIT_SPAWNS.iter().enumerate() {
        if var_oid(world, instance_id, &format!("portrait{i}")) == 0 {
            continue; // that portrait is down
        }
        any_portrait = true;
        if world.instances.get_var(instance_id, "demonCount") >= MAX_DEMONS {
            break;
        }
        if instances::spawn_npc(world, instance_id, s[0] + 2, s[5], s[6], s[7], s[8]).is_some() {
            let count = world.instances.get_var(instance_id, "demonCount");
            world
                .instances
                .set_var(instance_id, "demonCount", count + 1);
        }
    }
    if any_portrait {
        schedule_demons(world, instance_id);
    }
}

/// Java `onKill(PORTRAITS)`: a fallen portrait stops emitting demons.
pub(crate) fn on_portrait_killed(world: &mut World, killer_oid: i32, portrait_oid: i32) {
    let instance_id = helpers::instance_of(world, killer_oid);
    if instance_id == 0 {
        return;
    }
    for i in 0..PORTRAIT_SPAWNS.len() {
        if var_oid(world, instance_id, &format!("portrait{i}")) == portrait_oid {
            world
                .instances
                .set_var(instance_id, &format!("portrait{i}"), 0);
        }
    }
}

/// Java `onKill(DEMONS)`: one fewer demon counts against the cap.
pub(crate) fn on_demon_killed(world: &mut World, killer_oid: i32) {
    let instance_id = helpers::instance_of(world, killer_oid);
    if instance_id == 0 {
        return;
    }
    let count = world.instances.get_var(instance_id, "demonCount");
    world
        .instances
        .set_var(instance_id, "demonCount", (count - 1).max(0));
}

// ---------------------------------------------------------------------------
// Scarlet's combat skill AI (Java `ScarletVanHalisha`). A recurring tick, armed
// on the first blow, picks one of the daemon skills by the per-form probability
// table and casts it at a random in-range player. The daemon skills aren't in
// Scarlet's template skill list, so this drives them explicitly (the generic
// NPC AI can't).
// ---------------------------------------------------------------------------

const DAEMON_ATTACK: i32 = 5014;
const DAEMON_CHARGE: i32 = 5015;
const YOKE_OF_SCARLET: i32 = 5016;
const DAEMON_MORPH: i32 = 5018;
const DAEMON_FIELD: i32 = 5019;
/// Java `RANGED_SKILL_MIN_COOLTIME` (1 min) between the field/morph casts.
const RANGED_COOLDOWN_TICKS: u64 = 600;
/// Java's `ATTACK` timer: `getSkillAI` every 500 ms.
const SCARLET_TICK_MS: u64 = 500;
/// Java's `RANDOM_TARGET` timer, every 5 s. With no skill to measure by,
/// `getRandomTarget(npc, null)` finds no one, so all it does is drop the
/// target she holds; the next `getSkillAI` picks a fresh one.
const RETARGET_MS: u64 = 5_000;

/// Arm the skill AI once (idempotent — repeated hits don't stack timers).
fn arm_scarlet_ai(world: &mut World, instance_id: i32) {
    if world.instances.get_var(instance_id, "scarletAi") == 1 {
        return;
    }
    world.instances.set_var(instance_id, "scarletAi", 1);
    let retarget = world.tick + ms_to_ticks(RETARGET_MS);
    world
        .instances
        .set_var(instance_id, "scarletRetargetAt", retarget as i64);
    schedule_scarlet(world, instance_id);
}

fn schedule_scarlet(world: &mut World, instance_id: i32) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(SCARLET_TICK_MS).max(1),
        ScheduledTask::ScarletSkill { instance_id },
    );
}

/// The `ATTACK` and `RANDOM_TARGET` timers: while she stands and the fight
/// lasts, `getSkillAI`, then re-arm.
pub(crate) fn handle_scarlet_skill(world: &mut World, instance_id: i32) {
    if world.instances.get_var(instance_id, "scarletAi") == 0
        || world.instances.get_var(instance_id, "fightActive") == 0
    {
        return; // the fight ended — stop ticking
    }
    let scarlet = var_oid(world, instance_id, "activeScarlet");
    if scarlet == 0 || helpers::is_dead(world, scarlet) {
        world.instances.set_var(instance_id, "scarletAi", 0);
        return;
    }
    if world.tick as i64 >= world.instances.get_var(instance_id, "scarletRetargetAt") {
        world.instances.set_var(instance_id, "scarletTarget", 0);
        let next = world.tick + ms_to_ticks(RETARGET_MS);
        world
            .instances
            .set_var(instance_id, "scarletRetargetAt", next as i64);
    }
    scarlet_skill_ai(world, instance_id, scarlet);
    schedule_scarlet(world, instance_id);
}

/// `onSpellFinished`: the next `getSkillAI` does not wait for the timer.
pub(crate) fn on_scarlet_spell_finished(world: &mut World, scarlet: i32) {
    let instance_id = helpers::instance_of(world, scarlet);
    if instance_id != 0 && var_oid(world, instance_id, "activeScarlet") == scarlet {
        scarlet_skill_ai(world, instance_id, scarlet);
    }
}

/// Java `getSkillAI`. One time in three (or with no living target) she
/// picks a new skill and a target in that skill's reach, else keeps both;
/// within the skill's cast range she stops and casts it (and lets the target
/// go), otherwise she goes after the target.
fn scarlet_skill_ai(world: &mut World, instance_id: i32, scarlet: i32) {
    let invul = admin_flags(world, scarlet).invul;
    let casting = world
        .objects
        .has_component::<data::model::components::combat::Casting>(&scarlet);
    if invul || casting {
        return;
    }
    let npc_id = crate::game_loop::npc::npc_id_of(world, scarlet).unwrap_or(0);
    let mut target = var_oid(world, instance_id, "scarletTarget");
    if world.roll(100) < 30 || target == 0 || helpers::is_dead(world, target) {
        let (id, level) = pick_daemon_skill(world, instance_id, npc_id);
        world.instances.set_var(
            instance_id,
            "scarletSkill",
            i64::from(id) * 100 + i64::from(level),
        );
        target = pick_target(world, instance_id, scarlet, skill_range(id)).unwrap_or(0);
        world
            .instances
            .set_var(instance_id, "scarletTarget", i64::from(target));
    }
    let kept = world.instances.get_var(instance_id, "scarletSkill");
    let (id, level) = if kept != 0 {
        ((kept / 100) as i32, (kept % 100) as i32)
    } else {
        pick_daemon_skill(world, instance_id, npc_id)
    };
    if crate::game_loop::skills::abnormal::is_physical_muted(world, scarlet)
        || target == 0
        || helpers::is_dead(world, target)
    {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, id, level) else {
        return;
    };
    if crate::game_loop::space::distance::within_3d_collision(
        world,
        scarlet,
        target,
        f64::from(skill.cast_range),
    ) {
        crate::game_loop::ai::stop_npc(world, scarlet);
        world.instances.set_var(instance_id, "scarletTarget", 0);
        crate::game_loop::npc::cast::start_cast(world, scarlet, target, &skill);
    } else {
        crate::game_loop::ai::force_attack_target(world, scarlet, target);
    }
}

/// Java `getRndSkills` — the per-form probability table.
pub(crate) fn pick_daemon_skill(world: &mut World, instance_id: i32, npc_id: i32) -> (i32, i32) {
    if npc_id == SCARLET1 {
        if world.roll(100) < 10 {
            (DAEMON_CHARGE, 2)
        } else if world.roll(100) < 10 {
            (DAEMON_CHARGE, 5)
        } else if world.roll(100) < 2 {
            (YOKE_OF_SCARLET, 1)
        } else {
            (DAEMON_ATTACK, 2)
        }
    } else {
        // SCARLET2 — richer table, with the two ranged skills gated by cooldown.
        let ranged_ready = {
            let last = world.instances.get_var(instance_id, "scarletRanged") as u64;
            world.tick.saturating_sub(last) >= RANGED_COOLDOWN_TICKS
        };
        if world.roll(100) < 10 {
            (DAEMON_CHARGE, 3)
        } else if world.roll(100) < 10 {
            (DAEMON_CHARGE, 6)
        } else if world.roll(100) < 10 {
            (DAEMON_CHARGE, 2)
        } else if ranged_ready && world.roll(100) < 10 {
            world
                .instances
                .set_var(instance_id, "scarletRanged", world.tick as i64);
            (DAEMON_FIELD, 1)
        } else if ranged_ready && world.roll(100) < 10 {
            world
                .instances
                .set_var(instance_id, "scarletRanged", world.tick as i64);
            (DAEMON_MORPH, 1)
        } else if world.roll(100) < 2 {
            (YOKE_OF_SCARLET, 1)
        } else {
            (DAEMON_ATTACK, 3)
        }
    }
}

/// Java `getRandomTarget`'s per-skill range.
fn skill_range(skill_id: i32) -> f64 {
    match skill_id {
        DAEMON_CHARGE => 400.0,
        YOKE_OF_SCARLET => 200.0,
        DAEMON_MORPH | DAEMON_FIELD => 550.0,
        _ => 150.0, // DAEMON_ATTACK
    }
}

/// Java `getRandomTarget(npc, skill)`: a random instance member who is not
/// hidden, alive, in sight and within the skill's reach (3D, both collision
/// radii added). Java also means to skip anyone more than 100 above or below
/// her, but writes the test with `&&` so it never holds; the port skips them.
fn pick_target(world: &mut World, instance_id: i32, scarlet: i32, range: f64) -> Option<i32> {
    let origin = maybe_position(world, scarlet)?;
    let candidates: Vec<i32> = instance_members(world, instance_id)
        .into_iter()
        .filter(|&m| {
            let Some(p) = maybe_position(world, m) else {
                return false;
            };
            !admin_flags(world, m).hidden
                && (p.z - origin.z).abs() <= 100
                && world
                    .geo_of(scarlet)
                    .can_see_target(p.x, p.y, p.z, origin.x, origin.y, origin.z)
                && crate::game_loop::space::distance::within_3d_collision(world, scarlet, m, range)
                && !helpers::is_dead(world, m)
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    Some(candidates[world.roll(candidates.len() as i32) as usize])
}
