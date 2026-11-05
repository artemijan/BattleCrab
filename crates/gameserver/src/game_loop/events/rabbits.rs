//! `custom/events/Rabbits`: Snowden (900101) on Fantasy Isle turns players
//! into rabbits who sniff out (Magic Eye, 629) and kick open (Rabbit
//! Tornado, 630) 76 hidden Event Treasure Chests (900102) for ten minutes.
//!
//! # Java quirks kept
//!
//! - **This dist cannot play it.** Neither the Rabbit Transformation skill
//!   (2428) nor Magic Eye (629) exists in the Essence skill data, so
//!   "transform" throws after the untransform and stand-up (the player is
//!   never listed), and nothing can reveal a chest. Tornado only opens a
//!   visible chest.
//! - The chests' y range is given high-to-low (`getRandom(-55830, -58146)`),
//!   and `Rnd.get` answers `origin` for that: every chest stands on
//!   y = -55830.
//! - The loop spawns `TOTAL_CHEST_COUNT + 1` chests (`i <= 75`), and the
//!   event ends when one NPC (the manager) is left.
//! - The drop roll needs `chance > line` (strictly), unlike Elpies.
//! - Any hit on a chest while the event runs — not only the opening kick —
//!   puts Raid Curse on the attacker.
//! - Starting it while it runs tells the event maker it already started; a
//!   schedule firing then throws (no event maker), dropping that slot.

use crate::game_loop::helpers::announce_to_all_online;
use crate::model::components::combat::{CoreAiDisabled, Immobilized};
use crate::world::World;

pub(crate) const NAME: &str = "Rabbits";
pub(crate) const NPC_MANAGER: i32 = 900101;
pub(crate) const CHEST: i32 = 900102;
pub(crate) const RABBIT_MAGIC_EYE: i32 = 629;
pub(crate) const RABBIT_TORNADO: i32 = 630;
const RABBIT_TRANSFORMATION: i32 = 2428;
pub(crate) const RAID_CURSE: i32 = 4515;
const EVENT_TIME: u64 = 10;
const TOTAL_CHEST_COUNT: i32 = 75;
const TRANSFORMATION_ID: i32 = 105;

/// `{ itemId, chance, min, max }`.
const DROPLIST: [[i32; 4]; 9] = [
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

/// `Rabbits.eventStart(eventMaker)`.
pub(crate) fn event_start(world: &mut World, event_maker: i32) -> bool {
    if world.events.rabbits.active {
        crate::game_loop::helpers::send_message_to_player(
            world,
            event_maker,
            &format!("Event {NAME} is already started!"),
        );
        return false;
    }
    if !super::custom_npcs_allowed(
        world,
        event_maker,
        &format!("Event {NAME} can't be started because custom NPCs are disabled!"),
    ) {
        return false;
    }
    world.events.rabbits.active = true;
    record_spawn(world, NPC_MANAGER, (-59227, -56939, -2039, 64106), 0);
    for _ in 0..=TOTAL_CHEST_COUNT {
        let x = super::random_between(world, -60653, -58772);
        let y = super::random_between(world, -55830, -58146);
        record_spawn(world, CHEST, (x, y, -2030, 0), EVENT_TIME * 60_000);
    }
    announce_to_all_online(world, "Rabbits Event: Chests spawned!");
    announce_to_all_online(
        world,
        "Rabbits Event: Go to Fantasy Isle and grab some rewards!",
    );
    announce_to_all_online(
        world,
        &format!("Rabbits Event: You have {EVENT_TIME} minuntes!"),
    );
    announce_to_all_online(
        world,
        "Rabbits Event: After that time all chests will disappear...",
    );
    world.events.rabbits.end_seq =
        super::schedule_timer(world, NAME, "END_RABBITS_EVENT", EVENT_TIME * 60_000);
    true
}

/// `Rabbits.eventStop()`.
pub(crate) fn event_stop(world: &mut World) -> bool {
    if !world.events.rabbits.active {
        return false;
    }
    world.events.rabbits.active = false;
    world.events.rabbits.end_seq = 0;
    for oid in std::mem::take(&mut world.events.rabbits.npcs) {
        crate::game_loop::npc::despawn_npc_by_oid(world, oid);
    }
    for player in std::mem::take(&mut world.events.rabbits.players) {
        let transformed = world
            .objects
            .get_component::<crate::model::Player>(&player)
            .is_some_and(|p| p.transform_id == TRANSFORMATION_ID);
        if transformed {
            crate::game_loop::admin::transforms::remove_transform(world, player);
        }
    }
    announce_to_all_online(world, "Rabbits Event: Event has finished.");
    true
}

/// `END_RABBITS_EVENT`.
pub(crate) fn on_timer(world: &mut World, timer: &str, seq: u64) {
    if timer == "END_RABBITS_EVENT" && seq == world.events.rabbits.end_seq {
        announce_to_all_online(world, "Rabbits Event: Time up!");
        event_stop(world);
    }
}

/// `onEvent("transform")`: drop any other form, stand up, take the rabbit's.
pub(crate) fn transform(world: &mut World, player: i32) {
    crate::game_loop::admin::transforms::remove_transform(world, player);
    if crate::game_loop::character::sit_stand::is_sitting(world, player) {
        crate::game_loop::character::sit_stand::stand_up(world, player);
    }
    // `RABBIT_TRANSFORMATION.getSkill()` is null on this dist: Java throws
    // here, before listing the player.
    let Some(skill) = world.data.skill_data.get(RABBIT_TRANSFORMATION, 1).cloned() else {
        return;
    };
    crate::game_loop::skills::effects::apply_skill_effects(world, player, player, &skill);
    world.events.rabbits.players.push(player);
}

/// `Rabbits.onSkillSee`: the Tornado opens a visible chest it hit; Magic Eye
/// reveals a hidden one within its affect range.
pub(crate) fn on_skill_see(world: &mut World, npc: i32, caster: i32, skill_id: i32) {
    let invisible = crate::game_loop::space::visibility::is_hidden(world, npc);
    if skill_id == RABBIT_TORNADO {
        if !invisible && world.quest_skill_see_targets.contains(&npc) {
            drop_item(world, npc, caster);
            crate::game_loop::npc::despawn_npc_by_oid(world, npc);
            world.events.rabbits.npcs.retain(|&n| n != npc);
            if world.events.rabbits.npcs.len() <= 1 {
                announce_to_all_online(world, "Rabbits Event: No more chests...");
                event_stop(world);
            }
        }
    } else if skill_id == RABBIT_MAGIC_EYE && invisible {
        let range = world
            .data
            .skill_data
            .get(RABBIT_MAGIC_EYE, 1)
            .map_or(0, |s| s.affect_range);
        if crate::geo::distance::within_2d(world, npc, caster, f64::from(range)) {
            crate::game_loop::space::visibility::set_invisible(world, npc, false);
        }
    }
}

/// `Rabbits.onAttack`: Raid Curse on whoever hits a chest by other means.
pub(crate) fn on_attack(world: &mut World, npc: i32, attacker: i32, skill_id: Option<i32>) {
    if world.events.rabbits.active
        && skill_id != Some(RABBIT_TORNADO)
        && let Some(skill) = world.data.skill_data.get(RAID_CURSE, 1).cloned()
    {
        crate::game_loop::skills::effects::apply_skill_effects(world, npc, attacker, &skill);
    }
}

/// `Rabbits.dropItem`: the first line the roll beats.
fn drop_item(world: &mut World, npc: i32, player: i32) {
    let chance = world.roll(100);
    if let Some(&[item_id, _, min, max]) = DROPLIST.iter().find(|d| chance > d[1]) {
        let count = super::random_between(world, min, max);
        super::npc_drop_item(world, npc, player, item_id, i64::from(count), false);
    }
}

/// `recordSpawn`: a chest is immobile, without AI, and hidden.
fn record_spawn(world: &mut World, npc_id: i32, loc: (i32, i32, i32, i32), despawn_ms: u64) {
    let Some(npc) = crate::game_loop::quests::add_spawn(world, npc_id, loc, false, despawn_ms, 0)
    else {
        return;
    };
    if npc_id == CHEST {
        world.objects.add_components(&npc, Immobilized);
        world.objects.add_components(&npc, CoreAiDisabled);
        crate::game_loop::space::visibility::set_invisible(world, npc, true);
    }
    world.events.rabbits.npcs.push(npc);
}
