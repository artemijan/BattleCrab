//! `custom/events/Elpies`: 100 Elpies (900100) invade a random town for two
//! minutes; each kill drops one consumable and one crystal stack.
//!
//! # Java quirks kept
//!
//! - The drop roll walks the table in order and takes the first line whose
//!   chance the roll reaches (`chance >= line`), so the highest-chance line
//!   is the likeliest; both tables end on a 0% catch-all.
//! - `eventSetBlockOffensiveSkills` is set and never read: AoE skills still
//!   kill many Elpies at once.
//! - A kill while the event runs counts down even an Elpy a GM spawned, and
//!   the event ends when the count reaches 0 with event Elpies still alive.
//! - `eventStop` deletes the Elpies `SpawnTable` knows, and `addSpawn` does
//!   not register there: the invaders stay until their own 2-minute despawn,
//!   even when the last kill or a GM ends the event early.
//! - With `CustomNpcData` off a scheduled start throws (no event maker to
//!   tell), which also drops that schedule slot.

use crate::game_loop::helpers::announce_to_all_online;
use crate::world::World;

pub(crate) const NAME: &str = "Elpies";
pub(crate) const ELPY: i32 = 900100;
const ELPY_AMOUNT: i32 = 100;
const EVENT_DURATION_MINUTES: u64 = 2;

/// `{ itemId, chance, min, max }`.
const DROPLIST_CONSUMABLES: [[i32; 4]; 9] = [
    [1540, 80, 10, 15], // Quick Healing Potion
    [1538, 60, 5, 10],  // Blessed Scroll of Escape
    [3936, 40, 5, 10],  // Blessed Scroll of Resurrection
    [6387, 25, 5, 10],  // Blessed Scroll of Resurrection Pets
    [22025, 15, 5, 10], // Powerful Healing Potion
    [6622, 10, 1, 1],   // Giant's Codex
    [20034, 5, 1, 1],   // Revita Pop
    [20004, 1, 1, 1],   // Energy Ginseng
    [20004, 0, 1, 1],   // Energy Ginseng
];
const DROPLIST_CRYSTALS: [[i32; 4]; 5] = [
    [1458, 80, 50, 100], // Crystal D-Grade
    [1459, 60, 40, 80],  // Crystal C-Grade
    [1460, 40, 30, 60],  // Crystal B-Grade
    [1461, 20, 20, 30],  // Crystal A-Grade
    [1462, 0, 10, 20],   // Crystal S-Grade
];

/// `EventLocation`: name, x range, y range, z.
const LOCATIONS: [(&str, i32, i32, i32, i32, i32); 5] = [
    ("Aden", 146558, 148341, 26622, 28560, -2200),
    ("Dion", 18564, 19200, 144377, 145782, -3081),
    ("Gludin", -84040, -81420, 150257, 151175, -3125),
    ("Hunters Village", 116094, 117141, 75776, 77072, -2700),
    ("Oren", 82048, 82940, 53240, 54126, -1490),
];

/// `Elpies.eventStart(eventMaker)`.
pub(crate) fn event_start(world: &mut World, event_maker: i32) -> bool {
    if world.events.elpies.active {
        return false;
    }
    if !super::custom_npcs_allowed(
        world,
        event_maker,
        &format!("Event {NAME} can't be started because custom NPC table is disabled!"),
    ) {
        return false;
    }
    world.events.elpies.active = true;
    let (name, min_x, max_x, min_y, max_y, z) =
        LOCATIONS[world.roll(LOCATIONS.len() as i32) as usize];
    world.events.elpies.count = 0;
    let despawn_ms = EVENT_DURATION_MINUTES * 60_000;
    for _ in 0..ELPY_AMOUNT {
        let x = super::random_between(world, min_x, max_x);
        let y = super::random_between(world, min_y, max_y);
        crate::game_loop::quests::add_spawn(world, ELPY, (x, y, z, 0), true, despawn_ms, 0);
        world.events.elpies.count += 1;
    }
    announce_to_all_online(world, "*Squeak Squeak*");
    announce_to_all_online(world, &format!("Elpy invasion in {name}"));
    announce_to_all_online(world, "Help us exterminate them!");
    announce_to_all_online(
        world,
        &format!("You have {EVENT_DURATION_MINUTES} minutes!"),
    );
    world.events.elpies.task_seq = super::schedule_timer(world, NAME, "TimeUp", despawn_ms);
    true
}

/// `Elpies.eventStop()`.
pub(crate) fn event_stop(world: &mut World) -> bool {
    if !world.events.elpies.active {
        return false;
    }
    world.events.elpies.active = false;
    world.events.elpies.task_seq = 0;
    // `SpawnTable.getSpawns(ELPY)`: only spawn-line Elpies.
    for oid in world.npcs_with_id(ELPY).to_vec() {
        if world
            .objects
            .get_component::<crate::model::npc::Npc>(&oid)
            .is_some_and(|n| n.spawn_ref != (0, 0, 0))
        {
            crate::game_loop::npc::despawn_npc_by_oid(world, oid);
        }
    }
    announce_to_all_online(world, "*Squeak Squeak*");
    announce_to_all_online(world, "Elpy Event finished!");
    true
}

/// The `_eventTask`: time is up.
pub(crate) fn on_timer(world: &mut World, timer: &str, seq: u64) {
    if timer == "TimeUp" && seq == world.events.elpies.task_seq {
        announce_to_all_online(world, "Time is up!");
        event_stop(world);
    }
}

/// `Elpies.onKill`.
pub(crate) fn on_kill(world: &mut World, npc: i32, killer: i32) {
    if !world.events.elpies.active {
        return;
    }
    drop_item(world, npc, killer, &DROPLIST_CONSUMABLES);
    drop_item(world, npc, killer, &DROPLIST_CRYSTALS);
    world.events.elpies.count -= 1;
    if world.events.elpies.count <= 0 {
        announce_to_all_online(world, "All elpies have been killed!");
        event_stop(world);
    }
}

/// `Elpies.dropItem`: the first line whose chance the roll reaches. An Elpy
/// is an `EventMonster` dropping on the ground, so the loot is the killer's.
fn drop_item(world: &mut World, npc: i32, player: i32, droplist: &[[i32; 4]]) {
    let chance = world.roll(100);
    if let Some(&[item_id, _, min, max]) = droplist.iter().find(|d| chance >= d[1]) {
        let count = super::random_between(world, min, max);
        super::npc_drop_item(world, npc, player, item_id, i64::from(count), true);
    }
}
