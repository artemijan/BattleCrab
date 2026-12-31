//! `ai/others/Servitors/SinEater` — the Sin Eater's running commentary.
//!
//! Pure flavour, but it is the one pet in the game with a voice, and the
//! hooks are all one-liners on paths that already exist: the pet summon, the
//! damage entry, the pet-death penalty, plus a 60 s chatter beat.
//!
//! Java hangs these off `addSummonSpawnId` / `ON_CREATURE_ATTACKED` /
//! `ON_CREATURE_DEATH` / `onSummonTalk`; this port has no summon-event
//! registry, so each site calls in directly.

use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::npc::Npc;
use network::server_packets;

/// The Sin Eater's npc/display id.
pub(crate) const SIN_EATER: i32 = 12564;

/// `startQuestTimer("TALK", 60000, …)`, in ticks.
const TALK_BEAT_TICKS: u64 = 600;

/// `onSummonSpawn` — one of two greetings, then the chatter beat starts.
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

/// The `"TALK"` beat: a 30 % chance of one of five gripes, then re-arm. Stops
/// when the pet is gone (Java cancels the timer when the owner has no pet).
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

/// `ON_CREATURE_ATTACKED` — a 30 % chance of complaining about the hit.
pub(crate) fn on_attacked(world: &mut World, pet_oid: i32) {
    if !is_sin_eater(world, pet_oid) || world.roll(100) >= 30 {
        return;
    }
    say_by_chance(world, pet_oid, &[(35, 42233), (70, 42234), (100, 42235)]);
}

/// `ON_CREATURE_DEATH` — always one of three parting shots.
pub(crate) fn on_death(world: &mut World, pet_oid: i32) {
    if !is_sin_eater(world, pet_oid) {
        return;
    }
    say_by_chance(world, pet_oid, &[(30, 42236), (70, 42237), (100, 42238)]);
}

/// Java's `onSummonTalk` — the owner interacting with their own Sin Eater
/// has a 10 % chance of one of four more lines, 25 % each (strings
/// 42239–42242). Reached from `interact_with_npc`'s own-summon branch, the
/// port's `ON_PLAYER_SUMMON_TALK`.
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

/// Rolls a hundred once and says the first of `lines` whose bound is above the
/// roll; the last bound is a hundred.
fn say_by_chance(world: &World, pet_oid: i32, lines: &[(i32, i32)]) {
    let roll = world.roll(100);
    if let Some(&(_, line)) = lines.iter().find(|&&(below, _)| roll < below) {
        say(world, pet_oid, line);
    }
}

/// `summon.broadcastPacket(new NpcSay(objectId, NPC_GENERAL, id, string))`.
fn say(world: &World, pet_oid: i32, npc_string_id: i32) {
    let pkt = server_packets::npc_say(pet_oid, SIN_EATER, npc_string_id);
    broadcast::broadcast_from(world, pet_oid, &pkt);
}
