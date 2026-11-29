//! The timed half of the `events/HolidayOutOfSchedule` script: the
//! Christmas trees' buff and Santa's twice-daily visit. Rudolph's and
//! Santa's dialogs live in `scripts/long_time_events.rs`.
//!
//! Every seven seconds each tree casts its buff on the players within 300
//! of it. At 11:00 and 21:00 Santa and a tree of his own appear at one of
//! thirteen hunting grounds, an hour later they go.
//!
//! Java quirks kept:
//! - The script registers only when the event is current at boot; an event
//!   that starts later spawns its NPCs with nothing behind them.
//! - The tree casts on each player near it in turn, and each of them also
//!   gets a launch packet naming all of them.
//! - The gift is keyed on the day of the month alone: an account that took
//!   it on the 5th and comes back on the 5th of a later month, without
//!   taking it on any day between, is refused.
//! - Town trees stay on the buff list after the event despawns them; a
//!   missing tree just finds no one around.
//!
//! Not kept:
//! - Times and the day of the month are UTC (the port keeps no time zone).
//! - Java's spawn handler re-checks a Santa already out, which never
//!   happens (the spawn timer is armed only by the despawn).
//! - The gift's order is the declared one, not Java's `HashSet` order.

use crate::network::server_packets as sp;
use crate::scheduler::ScheduledTask;
use crate::world::World;

pub(crate) const RUDOLPH: i32 = 34338;
pub(crate) const TREE: i32 = 34278;
pub(crate) const SANTA: i32 = 34339;
const TREE_SKILL: i32 = 48596;
/// `SANTA_CLAUS_HAS_ARRIVED_ON_THE_ADEN_TERRITORY_FIND_RUDOLPH_IN_THE_CITY_HE_WILL_SEND_YOU_TO_SANTA`.
const MSG_SANTA_ARRIVED: i32 = 1804574;
const SPAWN_PATTERN: &str = "0 11,21 * * *";
const DESPAWN_PATTERN: &str = "0 12,22 * * *";
const BUFF_PERIOD_MS: i64 = 7_000;
/// The account variable holding the day of the month of the last gift.
pub(crate) const GIFT_VAR: &str = "HolidayOutOfSchedule_SANTA_GIFT";
pub(crate) const SANTA_GIFT: [(i32, i64); 6] = [
    (97147, 1),
    (71856, 1),
    (96731, 1),
    (72359, 1),
    (94269, 10),
    (94271, 10),
];

/// Per hunting ground: Santa (with heading), his tree, the players' landing.
pub(crate) const SANTA_LOCATIONS: [[(i32, i32, i32, i32); 3]; 13] = [
    [
        (17294, 114772, -3440, 27293),
        (17144, 114731, -3440, 0),
        (17146, 114176, -3440, 0),
    ],
    [
        (183910, 46823, -5952, 9784),
        (184009, 46713, -5952, 0),
        (184222, 46666, -5936, 0),
    ],
    [
        (79446, 74089, -3192, 3355),
        (79276, 74018, -3192, 0),
        (81160, 75068, -3592, 0),
    ],
    [
        (118854, 116910, -3720, 45575),
        (118924, 117063, -3720, 0),
        (119029, 116799, -3728, 0),
    ],
    [
        (84847, 109373, -3200, 45344),
        (84938, 109535, -3200, 0),
        (85021, 109046, -3200, 0),
    ],
    [
        (112980, 10122, -5144, 9574),
        (112830, 10009, -5128, 0),
        (114649, 11115, -5120, 0),
    ],
    [
        (-91975, 106440, -3680, 8528),
        (-92132, 106468, -3672, 0),
        (-91509, 107149, -3688, 0),
    ],
    [
        (-48112, 139994, -2920, 34492),
        (-48073, 139840, -2904, 0),
        (-48363, 140230, -2944, 0),
    ],
    [
        (177391, 50459, -3984, 17216),
        (177391, 50337, -3984, 0),
        (178024, 52164, -3984, 0),
    ],
    [
        (149537, -112910, -2064, 18106),
        (149466, -113060, -2064, 0),
        (149370, -112869, -2064, 0),
    ],
    [
        (164359, -49245, -3536, 22516),
        (164443, -49394, -3536, 0),
        (164389, -47956, -3528, 0),
    ],
    [
        (128157, -40225, -3504, 60759),
        (128026, -40054, -3520, 0),
        (127226, -40970, -3584, 0),
    ],
    [
        (145493, -68714, -3656, 2058),
        (145356, -68603, -3656, 0),
        (146782, -68944, -3656, 0),
    ],
];

/// The script's state.
#[derive(Debug, Default)]
pub struct Holiday {
    /// The script registered its hooks (in period at boot).
    pub registered: bool,
    /// `TREE_NPCs`, in first-spawn order.
    pub trees: Vec<i32>,
    /// `SCHEDULE_NPCS`: Santa and his tree.
    pub santa: Option<i32>,
    pub santa_tree: Option<i32>,
    /// `_santaActive`.
    pub santa_active: bool,
    /// `_santaLocation`: an index into [`SANTA_LOCATIONS`].
    pub santa_location: Option<usize>,
}

/// The constructor: in period, arm the buff and the first Santa.
///
/// Java registers its spawn listener before the event's own NPCs come out
/// (at server start); here they are already out, so the town trees are
/// picked up from the index.
pub(crate) fn init(world: &mut World, now: i64) {
    if !world
        .long_time_events
        .is_event_period("HolidayOutOfSchedule")
    {
        return;
    }
    world.holiday.registered = true;
    let trees: Vec<i32> = world.npcs_by_id.get(&TREE).cloned().unwrap_or_default();
    for tree in trees {
        on_tree_spawn(world, tree);
    }
    crate::game_loop::time::schedule_in_ms(world, BUFF_PERIOD_MS, ScheduledTask::HolidayTreeBuff);
    despawn_santa(world, now);
}

/// `onSpawn` for a tree.
pub(crate) fn on_tree_spawn(world: &mut World, oid: i32) {
    if world.holiday.registered && !world.holiday.trees.contains(&oid) {
        world.holiday.trees.push(oid);
    }
}

/// `BUFF_AROUND_PLAYERS`, every seven seconds.
pub(crate) fn handle_tree_buff(world: &mut World) {
    crate::game_loop::time::schedule_in_ms(world, BUFF_PERIOD_MS, ScheduledTask::HolidayTreeBuff);
    let trees = world.holiday.trees.clone();
    for tree in trees {
        let around = crate::game_loop::helpers::visible_players_in_range(world, tree, 300);
        if around.is_empty() {
            continue;
        }
        let Some(skill) = crate::game_loop::skills::skill_by_id(world, TREE_SKILL, 1) else {
            return;
        };
        let launched = sp::magic_skill_launched(tree, TREE_SKILL, 1, &around);
        for &player in &around {
            crate::game_loop::skills::cast::trigger_cast(world, tree, player, skill.clone());
            crate::game_loop::helpers::send_to_player(world, player, launched.clone());
        }
    }
}

/// The delay to the pattern's next match, as Java's `next(now) - now`.
fn delay_to(pattern: &str, now: i64) -> i64 {
    commons::cron::SchedulingPattern::parse(pattern)
        .and_then(|p| p.delay_from(now))
        .unwrap_or(i64::MAX / 4)
}

/// `SANTA_SPAWN` → `activateSanta`.
pub(crate) fn handle_santa_spawn(world: &mut World) {
    let now = commons::util::now_millis();
    world.holiday.santa_active = true;
    let idx = world.roll(SANTA_LOCATIONS.len() as i32) as usize;
    world.holiday.santa_location = Some(idx);
    let [santa, tree, _] = SANTA_LOCATIONS[idx];
    let santa_oid =
        crate::game_loop::npc::spawn_npc_at(world, SANTA, santa.0, santa.1, santa.2, santa.3);
    if let Some(oid) = santa_oid {
        crate::game_loop::npc::introduce_npc(world, oid);
    }
    let tree_oid = crate::game_loop::npc::spawn_npc_at(world, TREE, tree.0, tree.1, tree.2, tree.3);
    if let Some(oid) = tree_oid {
        crate::game_loop::npc::introduce_npc(world, oid);
        on_tree_spawn(world, oid);
    }
    world.holiday.santa = santa_oid;
    world.holiday.santa_tree = tree_oid;
    // `World.getPlayers().forEach(p -> p.sendPacket(new
    // ExShowScreenMessage(...)))`: each in its own language.
    let pkt = sp::ex_show_screen_message_npc_string_effect(MSG_SANTA_ARRIVED, 2, 10000, true, &[]);
    world.send_to_all_online(&pkt);
    crate::game_loop::time::schedule_in_ms(
        world,
        delay_to(DESPAWN_PATTERN, now),
        ScheduledTask::HolidaySantaDespawn,
    );
}

/// `SANTA_DESPAWN`.
pub(crate) fn handle_santa_despawn(world: &mut World) {
    despawn_santa(world, commons::util::now_millis());
}

/// `despawnSanta`: Santa and his tree go, the next visit is armed.
fn despawn_santa(world: &mut World, now: i64) {
    if let Some(santa) = world.holiday.santa.take() {
        if let Some(tree) = world.holiday.santa_tree.take() {
            world.holiday.trees.retain(|&t| t != tree);
            crate::game_loop::npc::despawn_npc_by_oid(world, tree);
        }
        world.holiday.santa_active = false;
        crate::game_loop::npc::despawn_npc_by_oid(world, santa);
    }
    world.holiday.santa_location = None;
    crate::game_loop::time::schedule_in_ms(
        world,
        delay_to(SPAWN_PATTERN, now),
        ScheduledTask::HolidaySantaSpawn,
    );
}

/// The day of the month (UTC) for the gift check.
pub(crate) fn day_of_month(now: i64) -> i32 {
    commons::util::civil_from_days(now.div_euclid(crate::game_loop::time::MILLIS_PER_DAY)).2 as i32
}
