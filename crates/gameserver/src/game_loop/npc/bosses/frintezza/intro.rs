//! The intro cinematic: the camera steps from the first entry into the hall
//! until the fight starts.

use crate::game_loop::space::position::maybe_position;

use super::fight::{hold_weapon, play_song, schedule_demons, schedule_song};
use super::{
    CUBE, CUBE_POS, DUMMY, DUMMY2, FIRST_ROOM_DOORS, FIRST_ROUTE_DOORS, FIRST_SCARLET_WEAPON,
    FRINTEZZA, FRINTEZZA_DUMMY_POS, FRINTEZZA_POS, INTRO_SKILL, INTRO_WAIT_MS,
    MOURNFUL_CHORALE_PRELUDE, OVERHEAD_DUMMY_POS, PORTRAIT_DUMMY1_POS, PORTRAIT_DUMMY3_POS,
    PORTRAIT_SPAWNS, PORTRAIT_SPLIT_X, PRELUDE_SKILL, SCARLET_POS, SCARLET_RISE_SKILL, SCARLET1,
    SECOND_ROOM_DOORS, SECOND_ROUTE_DOORS, camera, camera_packet, delete_dummy, disable_players,
    enable_players, send_packet_x, set_frozen, social, spawn_frozen, var_oid,
};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::instances;
use crate::game_loop::world::World;
use data::model::ticks::ms_to_ticks;
use network::server_packets;

/// Arm the intro (Java `startQuestTimer("FRINTEZZA_INTRO_START", 10 min)`).
pub(super) fn begin_intro(world: &mut World, instance_id: i32) {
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
