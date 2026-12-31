use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::npc::Npc;
use network::server_packets;

pub(crate) const SIN_EATER: i32 = 12564;

const TALK_BEAT_TICKS: u64 = 600;

pub(crate) fn on_spawn(world: &mut World, pet_oid: i32) {
    if !is_sin_eater(world, pet_oid) {
        return;
    }
    let line = if world.roll(2) == 0 { 42231 } else { 42232 };
    say(world, pet_oid, line);
    world.scheduler.schedule(
        world.tick + TALK_BEAT_TICKS,
        ScheduledTask::SinEaterTalk { pet_oid },
    );
}

pub(crate) fn handle_talk_beat(world: &mut World, pet_oid: i32) {
    if !is_sin_eater(world, pet_oid) {
        return;
    }
    if world.roll(100) < 30 {
        say_by_chance(
            world,
            pet_oid,
            &[
                (20, 42243),
                (40, 42244),
                (60, 42245),
                (80, 42246),
                (100, 42247),
            ],
        );
    }
    world.scheduler.schedule(
        world.tick + TALK_BEAT_TICKS,
        ScheduledTask::SinEaterTalk { pet_oid },
    );
}

pub(crate) fn on_attacked(world: &mut World, pet_oid: i32) {
    if !is_sin_eater(world, pet_oid) || world.roll(100) >= 30 {
        return;
    }
    say_by_chance(world, pet_oid, &[(35, 42233), (70, 42234), (100, 42235)]);
}

pub(crate) fn on_death(world: &mut World, pet_oid: i32) {
    if !is_sin_eater(world, pet_oid) {
        return;
    }
    say_by_chance(world, pet_oid, &[(30, 42236), (70, 42237), (100, 42238)]);
}

pub(crate) fn on_summon_talk(world: &mut World, pet_oid: i32) {
    if !is_sin_eater(world, pet_oid) {
        return;
    }
    if world.roll(100) >= 10 {
        return;
    }
    say_by_chance(
        world,
        pet_oid,
        &[(25, 42239), (50, 42240), (75, 42241), (100, 42242)],
    );
}

pub(crate) fn is_sin_eater(world: &World, pet_oid: i32) -> bool {
    world.comp_is(pet_oid, |n: &Npc| n.npc_id == SIN_EATER)
}

/// One roll of a hundred says the first line whose bound is above it; the last
/// bound must be a hundred.
fn say_by_chance(world: &World, pet_oid: i32, lines: &[(i32, i32)]) {
    let roll = world.roll(100);
    if let Some(&(_, line)) = lines.iter().find(|&&(below, _)| roll < below) {
        say(world, pet_oid, line);
    }
}

fn say(world: &World, pet_oid: i32, npc_string_id: i32) {
    let pkt = server_packets::npc_say(pet_oid, SIN_EATER, npc_string_id);
    broadcast::broadcast_from(world, pet_oid, &pkt);
}
