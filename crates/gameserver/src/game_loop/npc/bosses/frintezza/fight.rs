use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, skills};
use commons::number::ToNumber;
use data::model::npc::Npc;

use super::scarlet_ai::arm_scarlet_ai;
use super::{
    DEMON_IDS, FIRST_MORPH_SKILL, FIRST_ROOM_DOORS, FIRST_ROUTE_DOORS, MORPH_CAMERA,
    MOURNFUL_CHORALE_PRELUDE, PORTRAIT_IDS, PORTRAIT_SPAWNS, PRELUDE_SKILL, SCARLET_POS, SCARLET1,
    SCARLET2, SECOND_ROOM_DOORS, SECOND_ROUTE_DOORS, SECOND_SCARLET_WEAPON, STEP_FIRST_MORPH,
    STEP_SECOND_MORPH, alive_in_instance, camera, instance_members, open_doors, set_frozen,
    set_players_frozen, social, spawn_frozen, var_oid,
};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::instances;
use crate::game_loop::world::World;
use data::model::components::space::Position;
use data::model::ticks::ms_to_ticks;
use network::server_packets;

pub(crate) fn on_scarlet_attack(world: &mut World, scarlet_oid: i32, npc_id: i32) {
    let instance_id = helpers::instance_of(world, scarlet_oid);
    if instance_id == 0 {
        return;
    }
    arm_scarlet_ai(world, instance_id);

    if npc_id != SCARLET1 {
        return;
    }
    let Some((cur, max)) = helpers::hp_pair(world, scarlet_oid) else {
        return;
    };
    let mut sv = world
        .objects
        .get_component::<data::model::npc::Npc>(&scarlet_oid)
        .map_or(0, |n| n.script_value);

    // Two separate checks: one blow from above 80% to below 20% arms both
    // morphs.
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

pub(crate) fn on_scarlet_killed(world: &mut World, killer_oid: i32) {
    let instance_id = helpers::instance_of(world, killer_oid);
    if instance_id == 0 {
        return;
    }
    world.instances.set_var(instance_id, "fightActive", 0);
    world
        .instances
        .set_var(instance_id, "finisher", i64::from(killer_oid));
    let frintezza = var_oid(world, instance_id, "frintezza");
    if frintezza != 0 {
        instances::broadcast_to_instance(
            world,
            instance_id,
            &server_packets::magic_skill_canceld(frintezza),
        );
    }
    schedule_finish(world, instance_id, 0, 500);
    for oid in alive_in_instance(world, instance_id, &DEMON_IDS)
        .into_iter()
        .chain(alive_in_instance(world, instance_id, &PORTRAIT_IDS))
    {
        crate::game_loop::npc::death::npc_do_die(world, oid, 0);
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

pub(super) fn hold_weapon(world: &mut World, oid: i32, item_id: i32, left_hand: bool) {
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
    let task = ScheduledTask::FrintezzaFinish { instance_id, step };
    world.schedule_in(ms_to_ticks(delay_ms).max(1), task);
}

/// Frintezza dies 7.4 s in, and the doors reopen 16 s after his last shots
/// start.
pub(crate) fn handle_finish_step(world: &mut World, instance_id: i32, step: u8) {
    if !world.instances.contains(instance_id) {
        return;
    }
    let frintezza = var_oid(world, instance_id, "frintezza");
    let heading = world.instances.get_var(instance_id, "newHeading").to_i32();
    match step {
        0 => {
            let scarlet = var_oid(world, instance_id, "activeScarlet");
            if scarlet != 0 {
                camera(world, instance_id, scarlet, 300, heading - 180, 5, 0, 7000);
                camera(world, instance_id, scarlet, 200, heading, 85, 4000, 10000);
            }
            schedule_finish(world, instance_id, 1, 7400);
            schedule_finish(world, instance_id, 2, 7500);
        }
        1 => {
            if frintezza != 0 {
                set_frozen(world, frintezza, false, false);
                let finisher = var_oid(world, instance_id, "finisher");
                crate::game_loop::npc::death::npc_do_die(world, frintezza, finisher);
            }
        }
        2 => {
            if frintezza != 0 {
                camera(world, instance_id, frintezza, 100, 120, 5, 0, 7000);
                camera(world, instance_id, frintezza, 100, 90, 5, 5000, 15000);
            }
            schedule_finish(world, instance_id, 3, 7000);
        }
        3 => {
            if frintezza != 0 {
                camera(world, instance_id, frintezza, 900, 90, 25, 7000, 10000);
            }
            schedule_finish(world, instance_id, 4, 9000);
        }
        4 => {
            for group in [
                FIRST_ROOM_DOORS,
                FIRST_ROUTE_DOORS,
                SECOND_ROOM_DOORS,
                SECOND_ROUTE_DOORS,
            ] {
                open_doors(world, instance_id, group);
            }
            set_players_frozen(world, instance_id, false);
            world.instances.set_var(instance_id, "cleared", 1);
        }
        _ => {}
    }
}

fn handle_fight_step_inner(world: &mut World, instance_id: i32, step: u8) {
    let scarlet = var_oid(world, instance_id, "activeScarlet");
    let frintezza = var_oid(world, instance_id, "frintezza");
    let heading = world.instances.get_var(instance_id, "newHeading").to_i32();
    match step {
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
        STEP_SECOND_MORPH => {
            set_players_frozen(world, instance_id, true);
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
        s if s == MORPH_CAMERA + 1 => {
            social(world, instance_id, frintezza, 4);
            camera(world, instance_id, frintezza, 250, 120, 15, 0, 1000);
            camera(world, instance_id, frintezza, 250, 120, 15, 0, 10000);
            schedule_fight(world, instance_id, MORPH_CAMERA + 2, 7000);
        }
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
            camera(world, instance_id, frintezza, 500, 70, 15, 3000, 10000);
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
            camera(world, instance_id, frintezza, 2500, 90, 12, 6000, 10000);
            schedule_fight(world, instance_id, MORPH_CAMERA + 4, 3000);
        }
        s if s == MORPH_CAMERA + 4 => {
            let (x, y, z, scarlet_heading) = world
                .objects
                .get_component::<Position>(&scarlet)
                .map_or(SCARLET_POS, |p| (p.x, p.y, p.z, p.heading));
            let heading = facing_heading(scarlet_heading);
            for (key, value) in [
                ("scarletX", x),
                ("scarletY", y),
                ("scarletZ", z),
                ("scarletH", scarlet_heading),
                ("newHeading", heading),
            ] {
                world.instances.set_var(instance_id, key, i64::from(value));
            }
            camera(world, instance_id, scarlet, 250, heading, 12, 0, 1000);
            camera(world, instance_id, scarlet, 250, heading, 12, 0, 10000);
            schedule_fight(world, instance_id, MORPH_CAMERA + 5, 500);
        }
        s if s == MORPH_CAMERA + 5 => {
            if scarlet != 0 {
                crate::game_loop::npc::death::npc_do_die(world, scarlet, scarlet);
            }
            camera(world, instance_id, scarlet, 450, heading, 14, 8000, 8000);
            schedule_fight(world, instance_id, MORPH_CAMERA + 6, 6250);
            schedule_fight(world, instance_id, MORPH_CAMERA + 7, 7200);
        }
        s if s == MORPH_CAMERA + 6 => {
            if scarlet != 0 {
                crate::game_loop::npc::death::despawn_npc_by_oid(world, scarlet);
            }
        }
        s if s == MORPH_CAMERA + 7 => {
            let at = |key: &str| world.instances.get_var(instance_id, key).to_i32();
            let (x, y, z, scarlet_heading) = (
                at("scarletX"),
                at("scarletY"),
                at("scarletZ"),
                at("scarletH"),
            );
            if let Some(scarlet2) =
                spawn_frozen(world, instance_id, SCARLET2, x, y, z, scarlet_heading, true)
            {
                world
                    .instances
                    .set_var(instance_id, "activeScarlet", i64::from(scarlet2));
                hold_weapon(world, scarlet2, SECOND_SCARLET_WEAPON, true);
                camera(world, instance_id, scarlet2, 450, heading, 12, 500, 14000);
            }
            schedule_fight(world, instance_id, MORPH_CAMERA + 8, 8100);
        }
        s if s == MORPH_CAMERA + 8 => {
            social(world, instance_id, scarlet, 2);
            schedule_fight(world, instance_id, MORPH_CAMERA + 9, 9000);
        }
        s if s == MORPH_CAMERA + 9 => {
            if scarlet != 0 {
                set_frozen(world, scarlet, false, false);
            }
            set_players_frozen(world, instance_id, false);
            set_demons_frozen(world, instance_id, false);
            play_song(world, instance_id);
        }
        _ => {}
    }
}

fn facing_heading(heading: i32) -> i32 {
    let degrees = (f64::from(heading) / 182.044_444_444).to_i32();
    if heading < 32768 {
        (180 - degrees).abs()
    } else {
        (540 - degrees).abs()
    }
}

fn set_demons_frozen(world: &mut World, instance_id: i32, frozen: bool) {
    for demon in alive_in_instance(world, instance_id, &DEMON_IDS) {
        let invul = world.admin_flags(demon).invul;
        set_frozen(world, demon, frozen, invul);
    }
}

pub(crate) fn handle_fight_step(world: &mut World, instance_id: i32, step: u8) {
    if !world.instances.contains(instance_id) {
        return;
    }
    handle_fight_step_inner(world, instance_id, step);
}

fn schedule_fight(world: &mut World, instance_id: i32, step: u8, delay_ms: u64) {
    let task = ScheduledTask::FrintezzaFight { instance_id, step };
    world.schedule_in(ms_to_ticks(delay_ms).max(1), task);
}

fn set_script_value(world: &mut World, oid: i32, value: i32) {
    world.comp_edit(oid, |n: &mut Npc| n.script_value = value);
}

const SONG_INTERVAL_MS: u64 = 90_000;
const DEMON_INTERVAL_MS: u64 = 20_000;
const MAX_DEMONS: i64 = 24;
const SONG_SKILL: i32 = 5007;
const SONG_EFFECT_SKILL: i32 = 5008;
const SONG_MSGS: [i32; 5] = [1_000_522, 1_000_527, 1_000_524, 1_000_523, 1_000_525];

/// The due tick is kept so that a re-arm leaves the older song timer stale.
pub(super) fn schedule_song(world: &mut World, instance_id: i32) {
    let at = world.tick + ms_to_ticks(SONG_INTERVAL_MS);
    world.instances.set_var(instance_id, "songAt", at.to_i64());
    world
        .scheduler
        .schedule(at, ScheduledTask::FrintezzaSong { instance_id });
}

pub(super) fn schedule_demons(world: &mut World, instance_id: i32) {
    let task = ScheduledTask::FrintezzaDemons { instance_id };
    world.schedule_in(ms_to_ticks(DEMON_INTERVAL_MS), task);
}

/// Separate from [`play_song`] because the morph steps also call it and must
/// not start a second song timer.
pub(crate) fn handle_song(world: &mut World, instance_id: i32) {
    if world.instances.get_var(instance_id, "fightActive") == 0
        || world.tick.to_i64() < world.instances.get_var(instance_id, "songAt")
    {
        return;
    }
    play_song(world, instance_id);
    schedule_song(world, instance_id);
}

pub(super) fn play_song(world: &mut World, instance_id: i32) {
    let frintezza = var_oid(world, instance_id, "frintezza");
    let n = world.roll_index(SONG_MSGS.len());
    instances::broadcast_to_instance(
        world,
        instance_id,
        &server_packets::ex_show_screen_message_npc_string_effect(SONG_MSGS[n], 2, 4000, true, &[]),
    );
    if frintezza != 0 {
        if let Some(p) = maybe_position(world, frintezza) {
            let hit_time =
                skills::skill_by_id(world, SONG_SKILL, n.to_i32() + 1).map_or(0, |s| s.hit_time);
            let src = (frintezza, p.x, p.y, p.z);
            instances::broadcast_to_instance(
                world,
                instance_id,
                &server_packets::magic_skill_use_raw(
                    src,
                    src,
                    SONG_SKILL,
                    n.to_i32() + 1,
                    hit_time,
                    0,
                    None,
                ),
            );
        }
        // Every player in the instance gets the debuff with their own land
        // roll.
        let level = n.to_i32() + 1;
        if let Some(skill) = skills::skill_by_id(world, SONG_EFFECT_SKILL, level) {
            for player in instance_members(world, instance_id) {
                skills::effects::apply_skill_effects(world, frintezza, player, &skill);
            }
        }
    }
}

pub(crate) fn handle_demon_spawn(world: &mut World, instance_id: i32) {
    if world.instances.get_var(instance_id, "fightActive") == 0 {
        return;
    }
    let mut any_portrait = false;
    for (i, s) in PORTRAIT_SPAWNS.iter().enumerate() {
        if var_oid(world, instance_id, &format!("portrait{i}")) == 0 {
            continue;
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
