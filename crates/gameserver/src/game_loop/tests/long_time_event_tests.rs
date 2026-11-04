//! The `LongTimeEvent` framework and its first scripts: Legend of the Water
//! Temple, Leona's Dungeon and the Letter Collector.

use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::events::{leonas_dungeon, letter_collector, long_time_event as lte};
use crate::network::server_packets::opcodes;

const ME: i32 = 6401;
const DAY: i64 = 86_400_000;
/// 2026-11-04 00:00 UTC.
const NOW: i64 = 20_761 * DAY;

fn setup() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db_tx, db_rx, _link_rx) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4700_0000..0x4700_1000;
    let rx = ingame_player(&mut world, 1, ME, 83400, 148600, -3400);
    (world, db_rx, rx)
}

fn parse(content: &str, now: i64) -> lte::LongTimeEvent {
    lte::parse_config("Test", content, now, &|_| true, &|_| true)
}

fn standing(world: &mut World, npc_id: i32) -> usize {
    let mut n = 0;
    world
        .objects
        .for_each_mut::<&crate::model::npc::Npc>(|npc| {
            if npc.npc_id == npc_id {
                n += 1;
            }
        });
    n
}

const CURRENT: &str = r#"<event name="Test Event" active="01 11 2026-30 11 2026">
    <droplist>
        <add item="57" min="2" max="5" chance="50%" minLevel="10" monsterIds="20001,20002" />
        <add item="58" min="1" max="1" chance="7" />
    </droplist>
    <spawnlist>
        <add npc="34456" x="83755" y="147598" z="-3382" heading="32767" />
    </spawnlist>
    <messages>
        <add type="onEnd" text="Test: end!" />
        <add type="onEnter" text="Test: ongoing!" />
    </messages>
    <destroyItemsOnEnd>
        <item id="6391" />
    </destroyItemsOnEnd>
</event>"#;

/// The config's dates are midnight UTC; a chance needs its `%`, else it is
/// 0; the lists load for a current event.
#[test]
fn a_current_config_loads_every_list() {
    let ev = parse(CURRENT, NOW);
    assert_eq!(ev.name, "Test Event");
    assert_eq!(ev.start, Some(20_758 * DAY));
    assert_eq!(ev.end, Some(20_787 * DAY));
    assert_eq!((ev.drop_start, ev.drop_end), (ev.start, ev.end));
    assert_eq!(ev.drops.len(), 2);
    assert_eq!(ev.drops[0].chance, 50.0);
    assert_eq!(ev.drops[0].monster_ids, vec![20001, 20002]);
    assert_eq!(ev.drops[0].max_level, i32::MAX);
    assert_eq!(ev.drops[1].chance, 0.0, "no % reads as 0");
    assert_eq!(ev.spawns.len(), 1);
    assert_eq!(ev.on_enter_msg, "Test: ongoing!");
    assert_eq!(ev.end_msg, "Test: end!");
    assert_eq!(ev.destroy_items_on_end, vec![6391]);
}

/// A passed event keeps only its destroy list.
#[test]
fn a_passed_config_keeps_only_its_destroy_list() {
    let ev = parse(CURRENT, 20_900 * DAY);
    assert!(ev.drops.is_empty() && ev.spawns.is_empty());
    assert!(ev.on_enter_msg.is_empty());
    assert_eq!(ev.destroy_items_on_end, vec![6391]);
}

/// `dd MM-dd MM` takes the current year, and a day past the month's end
/// resolves to its last day.
#[test]
fn the_short_period_takes_this_year_and_days_clamp() {
    let ev = parse(r#"<event name="X" active="31 02-01 03"></event>"#, NOW);
    let feb_28 = commons::util::days_from_civil(2026, 2, 28) * DAY;
    assert_eq!(ev.start, Some(feb_28));
    assert_eq!(ev.end, Some(feb_28 + DAY));
}

/// A drop period outside the active one stops the load after the dates.
#[test]
fn a_drop_period_outside_stops_the_load() {
    let ev = parse(
        r#"<event name="X" active="01 11 2026-30 11 2026" dropPeriod="01 10 2026-30 11 2026"><messages><add type="onEnter" text="t" /></messages></event>"#,
        NOW,
    );
    assert!(ev.start.is_some());
    assert!(ev.on_enter_msg.is_empty());
}

/// Starting spawns the NPCs, registers the drops, broadcasts and keeps the
/// enter message; the end undoes it and destroys the listed items.
#[test]
fn a_current_event_starts_and_ends() {
    let (mut world, mut db_rx, mut rx) = setup();
    inventory::add_inventory_item(&mut world, ME, 6391, 3).unwrap();
    drain(&mut rx);
    let before = standing(&mut world, 34456);
    let ev = parse(CURRENT, NOW);
    let idx = lte::init_one(&mut world, ev, NOW);
    assert!(world.long_time_events.is_event_period("Test"));
    assert_eq!(world.long_time_events.drops_live, vec![idx]);
    assert_eq!(standing(&mut world, 34456), before + 1);
    assert_eq!(
        world.long_time_events.item_deletion_dates.get(&6391),
        Some(&((20_787 * DAY / 1000) as i32))
    );
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| p[0] == opcodes::SAY2));
    let login = lte::login_announcements(&world, "Me", NOW);
    assert_eq!(login.len(), 1);

    lte::stop_event(&mut world, idx);
    assert!(!world.long_time_events.is_event_period("Test"));
    assert!(world.long_time_events.drops_live.is_empty());
    assert!(lte::login_announcements(&world, "Me", NOW).is_empty());
    assert_eq!(inventory::count_of(&world, ME, 6391), 0);
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteItemsByItemId { item_id: 6391 }))
    );
}

/// A passed event destroys its items at once; one still to come waits.
#[test]
fn passed_events_destroy_and_future_ones_wait() {
    let (mut world, mut db_rx, _rx) = setup();
    inventory::add_inventory_item(&mut world, ME, 6391, 1).unwrap();
    let passed = parse(CURRENT, 20_900 * DAY);
    lte::init_one(&mut world, passed, 20_900 * DAY);
    assert_eq!(inventory::count_of(&world, ME, 6391), 0);
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteItemsByItemId { item_id: 6391 }))
    );
    let early = 20_600 * DAY;
    let future = parse(CURRENT, early);
    let idx = lte::init_one(&mut world, future, early);
    assert!(!world.long_time_events.events[idx].active);
    assert!(!world.long_time_events.events[idx].drops.is_empty());
}

/// The boot reads every dist config; on 2026-11-04 Water Temple, Leona's
/// Dungeon and the Letter Collector are current, and their NPCs stand.
#[test]
fn the_dist_boot_starts_the_current_events() {
    let (mut world, _db_rx, _rx) = setup();
    lte::init_all(&mut world, NOW);
    letter_collector::init(&mut world);
    assert_eq!(
        world.long_time_events.events.len(),
        lte::EVENT_SCRIPTS.len()
    );
    let active: Vec<&str> = world
        .long_time_events
        .events
        .iter()
        .filter(|e| e.active)
        .map(|e| e.script)
        .collect();
    assert_eq!(
        active,
        [
            "LegendOfTheWaterTemple",
            "LeonasDungeonEvent",
            "LetterCollector"
        ]
    );
    assert_eq!(standing(&mut world, 34456), 2);
    assert_eq!(standing(&mut world, 15985), 2);
    assert_eq!(world.letter_collector.words.len(), 3);
    // Java registers every started event's list, empty or not.
    assert_eq!(world.long_time_events.drops_live.len(), 3);
    let letters = world.long_time_events.get("LetterCollector").unwrap();
    assert_eq!(letters.drops.len(), 3);
}

/// A live drop list rolls for a player kill.
#[test]
fn a_kill_rolls_the_live_event_drops() {
    const MOB: i32 = 0x2300_0001;
    let (mut world, _db_rx, mut rx) = setup();
    world.cfg.character.auto_loot = true;
    let ev = parse(
        r#"<event name="X" active="01 11 2026-30 11 2026"><droplist>
            <add item="57" min="3" max="3" chance="100%" monsterIds="20001" />
            <add item="57" min="5" max="5" chance="100%" monsterIds="20002" />
            <add item="57" min="7" max="7" chance="100%" minLevel="21" />
        </droplist></event>"#,
        NOW,
    );
    lte::init_one(&mut world, ev, NOW);
    let mut t = crate::data::npc_data::default_template(20001);
    t.type_name = "Monster".into();
    t.level = 20;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, MOB, 20001, "Monster", 20, 83400, 148600, 0);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .level = 20;
    let adena = inventory::adena(&world, ME);
    add_hate(&mut world, MOB, ME, 100.0, 300.0);
    drain(&mut rx);
    // Only the first entry fits a level-20 monster 20001.
    crate::game_loop::death::calculate_rewards(&mut world, MOB, ME);
    assert_eq!(inventory::adena(&world, ME) - adena, 3);
}

/// The Monday reset: next Monday 00:00 UTC.
#[test]
fn the_leona_reset_is_next_monday() {
    // 2026-11-04 is a Wednesday; the next Monday is the 9th.
    assert_eq!(leonas_dungeon::next_monday(NOW + 1), 20_766 * DAY);
    assert_eq!(leonas_dungeon::next_monday(20_766 * DAY), 20_766 * DAY);
}

/// The reset mails the ranking its packs, first place ten, and wipes it.
#[test]
fn the_leona_reset_rewards_and_wipes() {
    let (mut world, mut db_rx, _rx) = setup();
    leonas_dungeon::on_ranking_loaded(&mut world, vec![(ME, 10, 40), (ME + 1, 30, 50)]);
    assert_eq!(
        leonas_dungeon::top_players(&world, 20),
        vec![(ME + 1, 30), (ME, 10)]
    );
    assert!(leonas_dungeon::ranking_html(&world).contains("<td FIXWIDTH=40 align=center>50</td>"));
    assert_eq!(leonas_dungeon::reward_for_rank(1), (97366, 10));
    assert_eq!(leonas_dungeon::reward_for_rank(2), (99849, 1));
    assert_eq!(leonas_dungeon::reward_for_rank(150), (99845, 1));
    leonas_dungeon::handle_monday_reset(&mut world);
    assert_eq!(world.mail.inbox_size(ME), 1);
    assert_eq!(world.mail.inbox_size(ME + 1), 1);
    assert!(world.leonas_dungeon.points.is_empty());
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::ClearLeonasRanking))
    );
}

/// The login listener takes 97508 and 97509, event or not.
#[test]
fn the_leona_login_takes_the_dungeon_items() {
    let (mut world, _db_rx, _rx) = setup();
    inventory::add_inventory_item(&mut world, ME, 97508, 2).unwrap();
    leonas_dungeon::on_enter_world(&mut world, ME);
    assert_eq!(inventory::count_of(&world, ME, 97508), 0);
}

/// The dist rewards: three words, a repeated letter counted and moved to
/// the end.
#[test]
fn the_letter_rewards_parse() {
    let (mut world, _db_rx, _rx) = setup();
    let content = std::fs::read_to_string(format!(
        "{}data/scripts/events/LetterCollector/rewards.xml",
        world.data.root
    ))
    .unwrap();
    letter_collector::load_rewards(&mut world, &content);
    let summer = &world.letter_collector.words[&1];
    // S U M M E R → S, U, M×2, E, R.
    assert_eq!(
        summer.letters,
        vec![(3886, 1), (93413, 1), (34956, 2), (3877, 1), (3885, 1)]
    );
    assert_eq!(summer.chance, 100.0);
    assert_eq!(world.letter_collector.min_level, 40);
    assert_eq!(
        world.letter_collector.max_level,
        world.cfg.character.maximum_player_level
    );
    assert_eq!(letter_collector::ui_minimum_level(&world, 50), 40);
}

/// Turning a word in takes its letters and gives the reward; a missing
/// letter does nothing.
#[test]
fn a_word_turns_into_its_reward() {
    let (mut world, _db_rx, mut rx) = setup();
    let content = std::fs::read_to_string(format!(
        "{}data/scripts/events/LetterCollector/rewards.xml",
        world.data.root
    ))
    .unwrap();
    letter_collector::load_rewards(&mut world, &content);
    for id in [3880, 3884] {
        inventory::add_inventory_item(&mut world, ME, id, 1).unwrap();
    }
    let take = |world: &mut World| {
        let mut body = Vec::new();
        body.extend_from_slice(&0i32.to_le_bytes());
        letter_collector::handle_take_reward(world, 1, &body);
    };
    take(&mut world);
    assert_eq!(
        inventory::count_of(&world, ME, 3880),
        1,
        "no T: nothing taken"
    );
    inventory::add_inventory_item(&mut world, ME, 3887, 1).unwrap();
    drain(&mut rx);
    world.force_rolls([500_000]);
    take(&mut world);
    assert_eq!(inventory::count_of(&world, ME, 3880), 0);
    assert_eq!(inventory::count_of(&world, ME, 104478), 10);
}
