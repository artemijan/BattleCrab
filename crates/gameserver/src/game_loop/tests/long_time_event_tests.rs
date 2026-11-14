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
    let login = crate::game_loop::social::announcements::login_packets(&world, "Me", NOW);
    assert_eq!(login.len(), 1);

    lte::stop_event(&mut world, idx);
    assert!(!world.long_time_events.is_event_period("Test"));
    assert!(world.long_time_events.drops_live.is_empty());
    assert!(crate::game_loop::social::announcements::login_packets(&world, "Me", NOW).is_empty());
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
    assert_eq!(
        crate::game_loop::time::next_monday_utc(NOW + 1),
        20_766 * DAY
    );
    assert_eq!(
        crate::game_loop::time::next_monday_utc(20_766 * DAY),
        20_766 * DAY
    );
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

/// An event config current on [`NOW`], under `script`'s name.
fn current_event(world: &mut World, script: &'static str) -> usize {
    let ev = lte::parse_config(
        script,
        r#"<event name="X" active="01 11 2026-30 11 2026"></event>"#,
        NOW,
        &|_| true,
        &|_| true,
    );
    lte::init_one(world, ev, NOW)
}

/// Spawn `npc_id` next to me and make it the bypass origin.
fn npc_by_me(world: &mut World, npc_id: i32) -> i32 {
    let oid = crate::game_loop::npc::spawn_npc_at(world, npc_id, 83450, 148600, -3400, 0).unwrap();
    world.objects.add_components(&ME, LastFolkNpc(oid));
    oid
}

fn script(world: &mut World, name: &str, event: &str) {
    handle_request_bypass_to_server(world, 1, &bypass_body(&format!("Script {name} {event}")));
}

/// Where I stand, x and y (a teleport lands a little above its z).
fn my_pos(world: &World) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&ME).unwrap();
    (p.x, p.y)
}

/// Makhi's buff takes the first trial item held, in Java's order; with none
/// it says so.
#[test]
fn makhi_takes_the_first_trial_item() {
    let (mut world, _db_rx, mut rx) = setup();
    npc_by_me(&mut world, 34194);
    inventory::add_inventory_item(&mut world, ME, 97785, 1).unwrap();
    inventory::add_inventory_item(&mut world, ME, 97786, 1).unwrap();
    script(&mut world, "ContinuedRaid", "BUFF");
    assert_eq!(inventory::count_of(&world, ME, 97785), 0);
    assert_eq!(inventory::count_of(&world, ME, 97786), 1);
    script(&mut world, "ContinuedRaid", "BUFF");
    assert_eq!(inventory::count_of(&world, ME, 97786), 0);
    drain(&mut rx);
    script(&mut world, "ContinuedRaid", "BUFF");
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| sysmsg_text(p).is_some_and(|t| t.contains("required item")))
    );
}

/// The daily flag resets only inside the event period.
#[test]
fn the_continued_raid_reset_waits_for_its_period() {
    let (mut world, mut db_rx, _rx) = setup();
    drain_db(&mut db_rx);
    crate::scripts::long_time_events::continued_raid_daily_reset(&mut world);
    assert!(drain_db(&mut db_rx).is_empty());
    current_event(&mut world, "ContinuedRaid");
    drain_db(&mut db_rx);
    crate::scripts::long_time_events::continued_raid_daily_reset(&mut world);
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteCharVarForAll { var } if var == "DAILY_CONTINUED_RAID_GET_REWARD"
    )));
}

/// Antri's links are dead outside the period; Jio turns the low levels away.
#[test]
fn defeat_the_queen_links_need_the_period() {
    let (mut world, _db_rx, mut rx) = setup();
    let antri = npc_by_me(&mut world, 34184);
    let before = my_pos(&world);
    script(&mut world, "DefeatTheQueen", "TeleportToAntNest");
    assert_eq!(my_pos(&world), before);
    current_event(&mut world, "DefeatTheQueen");
    world.objects.add_components(&ME, LastFolkNpc(antri));
    script(&mut world, "DefeatTheQueen", "TeleportToAntNest");
    assert_eq!(my_pos(&world), (-9997, 175533));

    let jio = npc_by_me(&mut world, 34185);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .level = 64;
    drain(&mut rx);
    crate::game_loop::quests::notify_first_talk(&mut world, 1, ME, jio, 34185);
    let html = served_html(&mut rx).expect("html");
    assert!(html.contains("Only level 65 and higher!"), "{html}");
}

/// The stage times: the next whole hour, then ten and five minutes past the
/// current minute.
#[test]
fn the_keber_stages_fall_on_the_hour_and_minute() {
    use crate::game_loop::events::keber::stage_delay;
    let now = NOW + 12 * 60_000 + 34_000;
    assert_eq!(stage_delay(now, 1), 47 * 60_000 + 26_000);
    assert_eq!(stage_delay(now, 2), 10 * 60_000 - 34_000);
    assert_eq!(stage_delay(now, 3), 5 * 60_000 - 34_000);
}

/// The hourly cycle: the minions fill the fields, a field past 200 kills
/// respawns elites, the bosses come and the end clears it all.
#[test]
fn the_keber_battle_runs_its_hour() {
    use crate::game_loop::events::keber::{self, KeberStage};
    let (mut world, _db_rx, _rx) = setup();
    keber::init(&mut world, NOW);
    assert!(!world.keber.registered, "out of period, nothing registers");
    current_event(&mut world, "BattleWithKeber");
    keber::init(&mut world, NOW);
    assert!(world.keber.registered);
    assert_eq!(world.keber.stage, KeberStage::Pending);
    assert_eq!(world.keber.max_count, vec![100, 120, 80]);

    keber::handle_start(&mut world);
    assert_eq!(world.keber.stage, KeberStage::Minions);
    assert_eq!(standing(&mut world, 18539), 100);
    assert_eq!(standing(&mut world, 18543), 120);
    assert_eq!(standing(&mut world, 18547), 80);

    // A respawn into a full field is deleted and re-armed.
    let spawn_idx = world
        .data
        .spawn_data
        .spawns
        .iter()
        .position(|s| s.name.as_deref() == Some("KEBER_MINIONS"))
        .unwrap();
    crate::game_loop::npc::handle_npc_respawn(&mut world, spawn_idx, 0, 0);
    assert_eq!(standing(&mut world, 18539), 100);
    // Past 200 kills a respawn comes back elite.
    world.keber.kills[0] = 200;
    let one = world.npcs_by_id[&18539][0];
    crate::game_loop::npc::despawn_npc_by_oid(&mut world, one);
    crate::game_loop::npc::handle_npc_respawn(&mut world, spawn_idx, 0, 0);
    assert_eq!(standing(&mut world, 18539), 99);
    assert_eq!(standing(&mut world, 18540), 1);

    // Keber, Noma, Keber.
    world.force_rolls([0, 1, 0]);
    keber::handle_boss_stage(&mut world);
    assert_eq!(world.keber.stage, KeberStage::Boss);
    assert_eq!(standing(&mut world, 18537), 1);
    assert_eq!(standing(&mut world, 18542), 1);
    assert_eq!(standing(&mut world, 18553), 1);
    assert_eq!(
        world.spawn_respawn_overrides.get(&(spawn_idx, 0)),
        Some(&(0, 0))
    );

    keber::handle_end(&mut world);
    assert_eq!(world.keber.stage, KeberStage::Pending);
    for id in [18539, 18540, 18543, 18547, 18537, 18542, 18553] {
        assert_eq!(standing(&mut world, id), 0, "{id}");
    }
}

/// A boss kill pays inside the level window (clan XP as an item for a
/// clanless killer) and clears its field's minions.
#[test]
fn a_keber_kill_pays_and_clears_the_field() {
    use crate::game_loop::events::keber;
    let (mut world, _db_rx, mut rx) = setup();
    current_event(&mut world, "BattleWithKeber");
    keber::init(&mut world, NOW);
    keber::handle_start(&mut world);
    let boss =
        crate::game_loop::npc::spawn_npc_at(&mut world, 18537, 132573, 7865, -4300, 0).unwrap();
    let level = world.data.npc_data.get(18537).unwrap().level;
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .level = level;
    let adena = inventory::adena(&world, ME);
    drain(&mut rx);
    keber::on_kill(&mut world, boss, 18537, ME, 1);
    assert_eq!(inventory::adena(&world, ME) - adena, 525000);
    assert_eq!(inventory::count_of(&world, ME, 91767), 1);
    assert_eq!(inventory::count_of(&world, ME, 94481), 150);
    assert_eq!(standing(&mut world, 18539), 0);
    assert_eq!(standing(&mut world, 18543), 120, "other fields stay");

    // Past the window, nothing.
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .level = level + 15;
    let adena = inventory::adena(&world, ME);
    keber::on_kill(&mut world, boss, 18537, ME, 1);
    assert_eq!(inventory::adena(&world, ME), adena);
}

/// Bonnie checks the fare but never takes it.
#[test]
fn bonnie_checks_the_fare_and_keeps_it() {
    let (mut world, _db_rx, mut rx) = setup();
    world.keber.registered = true;
    npc_by_me(&mut world, 34216);
    let adena = inventory::adena(&world, ME);
    if adena > 0 {
        inventory::destroy_item_by_item_id(&mut world, 1, ME, 57, adena, false);
    }
    drain(&mut rx);
    script(&mut world, "BattleWithKeber", "TELEPORT_02");
    assert!(served_html(&mut rx).is_some());
    assert_ne!(my_pos(&world), (161658, 21299));
    inventory::add_inventory_item(&mut world, ME, 57, 2500).unwrap();
    script(&mut world, "BattleWithKeber", "TELEPORT_02");
    assert_eq!(my_pos(&world), (161658, 21299));
    assert_eq!(inventory::adena(&world, ME), 2500);
}

/// Santa comes with his tree, gives one gift per account per day, and goes.
#[test]
fn santa_visits_and_gives_once_a_day() {
    use crate::game_loop::events::holiday;
    let (mut world, _db_rx, mut rx) = setup();
    holiday::init(&mut world, NOW);
    assert!(!world.holiday.registered);
    current_event(&mut world, "HolidayOutOfSchedule");
    holiday::init(&mut world, NOW);
    assert!(world.holiday.registered);

    world.force_rolls([6]);
    holiday::handle_santa_spawn(&mut world);
    assert!(world.holiday.santa_active);
    assert_eq!(world.holiday.santa_location, Some(6));
    let santa = world.holiday.santa.unwrap();
    let tree = world.holiday.santa_tree.unwrap();
    assert!(world.holiday.trees.contains(&tree));

    let (x, y, z, _) = holiday::SANTA_LOCATIONS[6][0];
    crate::game_loop::death::teleport_player(&mut world, ME, x + 50, y, z);
    world.objects.add_components(&ME, LastFolkNpc(santa));
    script(&mut world, "HolidayOutOfSchedule", "GET_SANTA_GIFT");
    assert_eq!(inventory::count_of(&world, ME, 94269), 10);
    drain(&mut rx);
    script(&mut world, "HolidayOutOfSchedule", "GET_SANTA_GIFT");
    assert_eq!(inventory::count_of(&world, ME, 94269), 10);
    assert!(has_sm(&drain(&mut rx), 3289));

    holiday::handle_santa_despawn(&mut world);
    assert!(!world.holiday.santa_active);
    assert!(!world.holiday.trees.contains(&tree));
    assert!(!world.objects.contains_id(&santa));
}

fn play(world: &mut World, game_type: i32, reading: i32) {
    let mut body = Vec::new();
    body.extend_from_slice(&game_type.to_le_bytes());
    body.extend_from_slice(&reading.to_le_bytes());
    crate::game_loop::events::lucky_game::handle_play(world, 1, &body);
}

/// The dist's two lucky games: the normal one, and the luxury one with its
/// unique and rare tables.
#[test]
fn the_lucky_game_tables_load() {
    let (world, _db_rx, _rx) = setup();
    let data = &world.data.lucky_game;
    assert_eq!(data.len(), 2);
    let normal = data.get(2).unwrap();
    assert_eq!(normal.common.len(), 10);
    assert!(normal.unique.is_empty() && normal.modify.is_empty());
    let luxury = data.get(102).unwrap();
    assert_eq!(luxury.unique[0].points, 10000);
    assert_eq!((luxury.min_modify_game, luxury.max_modify_game), (40, 50));
    assert_eq!(luxury.modify[0].item_id, 6660);
}

/// A play spends a ticket per reading and rolls the common table each time;
/// a roll past the table's tiny total gives nothing.
#[test]
fn a_lucky_game_reading_spends_tickets() {
    use crate::game_loop::events::lucky_game as lg;
    let (mut world, _db_rx, mut rx) = setup();
    inventory::add_inventory_item(&mut world, ME, lg::FORTUNE_READING_TICKET, 3).unwrap();
    drain(&mut rx);
    play(&mut world, lg::NORMAL, 5);
    assert!(has_sm(&drain(&mut rx), 6139));
    assert_eq!(
        inventory::count_of(&world, ME, lg::FORTUNE_READING_TICKET),
        3
    );

    world.force_rolls([0, 999_999]);
    play(&mut world, lg::NORMAL, 2);
    assert_eq!(
        inventory::count_of(&world, ME, lg::FORTUNE_READING_TICKET),
        1
    );
    assert_eq!(inventory::count_of(&world, ME, 29564), 50);
    assert_eq!(
        crate::game_loop::helpers::player_var_int(&world, ME, lg::FORTUNE_TELLING_VARIABLE, 0),
        2
    );
    // Type 3 is past the enum and dropped.
    play(&mut world, 3, 1);
    assert_eq!(
        inventory::count_of(&world, ME, lg::FORTUNE_READING_TICKET),
        1
    );
}

/// The 10 000th game server-wide wins the luxury unique; the fiftieth of a
/// player's run gives a rare outright and restarts the run.
#[test]
fn the_luxury_game_pays_its_unique_and_rare() {
    use crate::game_loop::events::lucky_game as lg;
    let (mut world, _db_rx, mut rx) = setup();
    inventory::add_inventory_item(&mut world, ME, lg::LUXURY_FORTUNE_READING_TICKET, 2).unwrap();
    world.lucky_game_plays = 9_999;
    world.force_rolls([999_999]);
    drain(&mut rx);
    play(&mut world, lg::LUXURY, 1);
    assert_eq!(inventory::count_of(&world, ME, 6656), 1);
    assert!(has_sm(&drain(&mut rx), 6142));

    crate::game_loop::helpers::set_player_var_int(&mut world, ME, lg::FORTUNE_TELLING_VARIABLE, 49);
    // Common misses, the rare roll misses, the fiftieth picks the rare.
    world.force_rolls([999_999, 999_999, 0]);
    play(&mut world, lg::LUXURY, 1);
    assert_eq!(inventory::count_of(&world, ME, 6660), 1);
    assert_eq!(
        crate::game_loop::helpers::player_var_int(&world, ME, lg::FORTUNE_TELLING_VARIABLE, -1),
        0
    );
    assert_eq!(
        crate::game_loop::helpers::player_var(&world, ME, lg::FORTUNE_TELLING_BLACK_CAT_VARIABLE),
        None,
        "the fiftieth game leaves the cat unset"
    );
}

/// Eve opens the game window with the tickets held.
#[test]
fn eve_opens_the_lucky_game() {
    let (mut world, _db_rx, mut rx) = setup();
    npc_by_me(&mut world, 31855);
    inventory::add_inventory_item(&mut world, ME, 23768, 4).unwrap();
    drain(&mut rx);
    script(
        &mut world,
        "EveTheFortuneTeller",
        "LuxuryFortuneReadingGame",
    );
    let out = drain(&mut rx);
    let start = out
        .iter()
        .find(|p| {
            p.len() >= 11
                && p[0] == opcodes::EX
                && i16::from_le_bytes([p[1], p[2]]) == opcodes::EX_START_LUCKY_GAME
        })
        .expect("ExStartLuckyGame");
    assert_eq!(i32::from_le_bytes(start[3..7].try_into().unwrap()), 2);
    assert_eq!(i32::from_le_bytes(start[7..11].try_into().unwrap()), 4);
}

/// Augustina gives level 60 and up one reward per 24 hours.
#[test]
fn augustina_rewards_once_a_day() {
    let (mut world, _db_rx, mut rx) = setup();
    npc_by_me(&mut world, 34163);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .level = 59;
    drain(&mut rx);
    script(&mut world, "BlossomFestival", "reward");
    assert!(served_html(&mut rx).is_some());
    assert_eq!(inventory::count_of(&world, ME, 94448), 0);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .level = 60;
    script(&mut world, "BlossomFestival", "reward");
    assert_eq!(inventory::count_of(&world, ME, 94448), 1);
    script(&mut world, "BlossomFestival", "reward");
    assert_eq!(inventory::count_of(&world, ME, 94448), 1);
}

/// Verlin's protection: once, then the wait page.
#[test]
fn verlins_protection_waits_a_day() {
    let (mut world, _db_rx, mut rx) = setup();
    npc_by_me(&mut world, 9034);
    drain(&mut rx);
    script(&mut world, "FortuneHunters", "buff");
    assert!(served_html(&mut rx).is_none());
    assert!(crate::game_loop::helpers::player_var(&world, ME, "VERLIN_REWARD_VAR").is_some());
    script(&mut world, "FortuneHunters", "buff");
    assert!(served_html(&mut rx).is_some());
}

/// `calculateRewards`' `mostDamageParty`: a party whose members' damage adds up
/// to more than the best single dealer's gives its leader the drops.
#[test]
fn a_party_that_out_damages_the_top_dealer_loots_through_its_leader() {
    use crate::model::party::LootRule;
    const MOB: i32 = 0x2300_0002;
    const SOLO: i32 = 6402;
    const MATE: i32 = 6403;
    let (mut world, _db_rx, mut rx) = setup();
    world.cfg.character.auto_loot = true;
    let ev = parse(
        r#"<event name="X" active="01 11 2026-30 11 2026"><droplist>
            <add item="57" min="3" max="3" chance="100%" monsterIds="20001" />
        </droplist></event>"#,
        NOW,
    );
    lte::init_one(&mut world, ev, NOW);
    let mut t = crate::data::npc_data::default_template(20001);
    t.type_name = "Monster".into();
    t.level = 20;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, MOB, 20001, "Monster", 20, 83400, 148600, -3400);
    let _s = ingame_player(&mut world, 2, SOLO, 83400, 148600, -3400);
    let _m = ingame_player(&mut world, 3, MATE, 83400, 148600, -3400);
    for p in [ME, SOLO, MATE] {
        world.objects.get_component_mut::<Player>(&p).unwrap().level = 20;
    }
    // ME leads a party with MATE: 400 + 400 together beat SOLO's 700.
    make_party(&mut world, &[ME, MATE], LootRule::FindersKeepers);
    add_hate(&mut world, MOB, ME, 100.0, 400.0);
    add_hate(&mut world, MOB, MATE, 100.0, 400.0);
    add_hate(&mut world, MOB, SOLO, 100.0, 700.0);
    drain(&mut rx);
    let (me, solo) = (inventory::adena(&world, ME), inventory::adena(&world, SOLO));

    crate::game_loop::death::calculate_rewards(&mut world, MOB, SOLO);

    // The adena is split across the party that looted; the top solo dealer,
    // who landed the kill, gets none.
    assert!(
        inventory::adena(&world, ME) > me,
        "the leader's party loots (the remainder of the split goes to either member)"
    );
    assert_eq!(
        inventory::adena(&world, SOLO),
        solo,
        "not the top solo dealer"
    );
}

/// `doItemDrop`'s fortune block: a corpse carrying Fortune Seeker's Mark
/// (47202) also rolls the template's fortune list.
#[test]
fn a_marked_corpse_rolls_its_fortune_drops() {
    use crate::data::npc_data::DropHolder;
    const MOB: i32 = 0x2300_0003;
    let (mut world, _db_rx, mut rx) = setup();
    world.cfg.character.auto_loot = true;
    let mut t = crate::data::npc_data::default_template(20001);
    t.type_name = "Monster".into();
    t.level = 20;
    t.drop_list_fortune = vec![DropHolder {
        item_id: 57,
        min: 7,
        max: 7,
        chance: 100.0,
    }];
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, MOB, 20001, "Monster", 20, 83400, 148600, -3400);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .level = 20;
    add_hate(&mut world, MOB, ME, 100.0, 300.0);
    let adena = inventory::adena(&world, ME);
    drain(&mut rx);

    crate::game_loop::death::calculate_rewards(&mut world, MOB, ME);
    assert_eq!(
        inventory::adena(&world, ME),
        adena,
        "no mark, no fortune drop"
    );

    world
        .objects
        .get_component_mut::<crate::model::components::skills::Buffs>(&MOB)
        .unwrap()
        .0
        .push(crate::model::skill::active_buff::ActiveBuff::passive_pump(
            47202,
            1,
            Vec::new(),
        ));
    add_hate(&mut world, MOB, ME, 100.0, 300.0);
    crate::game_loop::death::calculate_rewards(&mut world, MOB, ME);
    assert_eq!(
        inventory::adena(&world, ME) - adena,
        7,
        "the fortune list pays"
    );
}
