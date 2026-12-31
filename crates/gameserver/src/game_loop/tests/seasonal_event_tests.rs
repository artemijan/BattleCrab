//! The seasonal events (R21): the `LongTimeEvent` frame and the scripts.

use super::*;
use crate::game_loop::character::inventory::{add_inventory_item, count_of};
use crate::game_loop::combat::DamageHit;
use crate::game_loop::events::long_time_event as lte;
use crate::game_loop::quests::process_script_event;
use data::model::components::player::LastFolkNpc;
use network::server_packets::{opcodes, sm_ids};

pub(super) const ME: i32 = 8421;
const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
/// Noon of 24 December 2026, UTC.
const NOON: i64 = 20_811 * DAY + 12 * HOUR;
const ADENA: i32 = 57;

fn setup() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    setup_at(83_400, 148_600, -3400)
}

pub(super) fn setup_at(
    x: i32,
    y: i32,
    z: i32,
) -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, db_rx, _) = quest_test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4700_0000..0x4700_1000;
    let mut rx = ingame_player(&mut world, 1, ME, x, y, z);
    drain(&mut rx);
    (world, db_rx, rx)
}

fn date(now: i64, days: i64) -> String {
    let (y, m, d, ..) = commons::util::civil_from_millis(now + days * DAY);
    format!("{d:02} {m:02} {y:04}")
}

/// A config of `script` from `from` days hence to `to`, at the real now.
fn config(
    script: &'static str,
    from: i64,
    to: i64,
    drops: Option<(i64, i64)>,
) -> lte::LongTimeEvent {
    let now = commons::util::now_millis();
    let drop_period = drops.map_or(String::new(), |(a, b)| {
        format!(" dropPeriod=\"{}-{}\"", date(now, a), date(now, b))
    });
    let xml = format!(
        r#"<event name="Test" active="{}-{}"{drop_period} enableShrines="true">
        <droplist><add item="34863" min="2" max="2" chance="100%" maxLevel="90" /></droplist>
        <spawnlist><add npc="33687" x="83450" y="148600" z="-3400" heading="0" /></spawnlist>
        <destroyItemsOnEnd><item id="34863" /></destroyItemsOnEnd>
        <messages><add type="onEnd" text="over" /><add type="onEnter" text="on" /></messages></event>"#,
        date(now, from),
        date(now, to),
    );
    lte::parse_config(script, &xml, now, &|_| true, &|_| true)
}

pub(super) fn begin(world: &mut World, script: &'static str) -> usize {
    let ev = config(script, -1, 5, None);
    lte::init_one(world, ev, commons::util::now_millis())
}

/// An NPC beside the player, who last spoke to it.
fn beside(world: &mut World, npc_id: i32) -> i32 {
    let (x, y, z) = game_loop::space::position::pos_of(world, ME).unwrap();
    let oid = game_loop::npc::spawn::spawn_npc_at(world, npc_id, x + 40, y, z, 0).unwrap();
    world.objects.add_components(&ME, LastFolkNpc(oid));
    oid
}

/// The page a button opens, or nothing.
fn press(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    script: &str,
    button: &str,
) -> (String, Vec<Vec<u8>>) {
    drain(rx);
    process_script_event(world, 1, ME, script, button);
    let out = drain(rx);
    let html = out.iter().find_map(|p| decode_npc_html(p));
    (html.unwrap_or_default(), out)
}

fn give(world: &mut World, item: i32, count: i64) {
    add_inventory_item(world, ME, item, count).unwrap();
}

#[test]
fn an_event_runs_between_its_dates() {
    let (mut world, mut db, mut rx) = setup();
    let now = commons::util::now_millis();
    let idx = begin(&mut world, "BirthOfDraco");
    assert!(world.long_time_events.is_event_period("BirthOfDraco"));
    assert!(world.long_time_events.shrines_enabled());
    assert_eq!(world.npcs_with_id(33687).len(), 1);
    assert_eq!(lte::live_drops(&world, now).len(), 1);
    drain(&mut rx);
    lte::greet(&world, 1, "");
    assert!(drain(&mut rx).iter().any(|p| p[0] == opcodes::SAY2));

    give(&mut world, 34863, 3);
    // F262: another that ends does not put out its shrines.
    let other = begin(&mut world, "Halloween");
    lte::stop_event(&mut world, other);
    assert!(world.long_time_events.shrines_enabled());
    assert_eq!(count_of(&world, ME, 34863), 0);
    assert!(
        drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteItemsByItemId { item_id: 34863 }))
    );
    lte::stop_event(&mut world, idx);
    assert!(!world.long_time_events.shrines_enabled());
    commons::assert_empty!(lte::live_drops(&world, now));
}

/// F262: Java looked at the drop period only when the event began.
#[test]
fn the_drops_keep_to_their_own_dates() {
    let (mut world, ..) = setup();
    let now = commons::util::now_millis();
    let ev = config("Halloween", -1, 9, Some((2, 4)));
    lte::init_one(&mut world, ev, now);
    commons::assert_empty!(lte::live_drops(&world, now));
    assert_eq!(lte::live_drops(&world, now + 3 * DAY).len(), 1);
    commons::assert_empty!(lte::live_drops(&world, now + 6 * DAY));

    let later = config("HungryHorse", 3, 9, None);
    lte::init_one(&mut world, later, now);
    assert!(!world.long_time_events.is_event_period("HungryHorse"));
}

/// Guard: every event the code names has its `config.xml` in the datapack and
/// its script in the registry.
#[test]
fn every_named_event_has_its_config_and_script() {
    let (mut world, ..) = setup();
    lte::init_all(&mut world, commons::util::now_millis());
    let read: Vec<&str> = world
        .long_time_events
        .events
        .iter()
        .map(|ev| ev.script)
        .collect();
    assert_eq!(read, lte::EVENT_SCRIPTS);
    for script in lte::EVENT_SCRIPTS {
        assert!(world.quests.by_name(script).is_some(), "{script}");
    }
}

/// An event's NPC that a GM spawned out of season neither sells nor gives: not
/// by its buttons, nor by its menu.
#[test]
fn an_event_that_is_not_on_answers_no_press() {
    let (mut world, _db, mut rx) = setup();
    give(&mut world, ADENA, 10_000);
    beside(&mut world, 4305);
    press(&mut world, &mut rx, "LoversJubilee", "50020_6");
    assert_eq!(count_of(&world, ME, 20906), 0, "never begun");
    let idx = begin(&mut world, "LoversJubilee");
    press(&mut world, &mut rx, "LoversJubilee", "50020_6");
    assert_eq!(count_of(&world, ME, 20906), 10, "on");
    lte::stop_event(&mut world, idx);
    press(&mut world, &mut rx, "LoversJubilee", "50020_6");
    assert_eq!(count_of(&world, ME, 20906), 10, "over");
    assert_eq!(count_of(&world, ME, ADENA), 5_000);

    let dandy = beside(&mut world, 33930);
    let scrolls = |world: &World| count_of(world, ME, 38847) + count_of(world, ME, 38848);
    let ask = |world: &mut World| {
        let command = "menu_select?ask=-10001001&reply=1";
        game_loop::quests::dispatch::notify_menu_select(world, 1, ME, dandy, command);
    };
    ask(&mut world);
    assert_eq!(scrolls(&world), 0);
    begin(&mut world, "DandysDragonWeapons");
    ask(&mut world);
    assert_eq!(scrolls(&world), 1);
}

/// Java answers only the pages of its `case "….htm"` list; Halloween has no
/// `onEvent` at all.
#[test]
fn a_page_off_the_scripts_list_answers_nothing() {
    let (mut world, _db, mut rx) = setup();
    for (event, npc, page, opens) in [
        ("RedLibra", 34211, "34211-2.htm", true),
        // The agathion page is not on the list.
        ("BirthOfDraco", 33687, "33687-02.htm", false),
        ("Halloween", 13135, "13135-01.htm", false),
        // A script that echoes its event still does.
        ("GiftOfVitality", 4306, "4306-02.htm", true),
    ] {
        begin(&mut world, event);
        beside(&mut world, npc);
        let (html, _) = press(&mut world, &mut rx, event, page);
        assert_eq!(!html.is_empty(), opens, "{event}: {html}");
    }
}

/// `doEventDrop(lastAttacker, this)`: the event's item goes to the killing
/// blow, the monster's own drops to the top damage dealer.
#[test]
fn the_event_drop_goes_to_the_killing_blow() {
    const OTHER: i32 = 8422;
    const EVENT_ITEM: i32 = 34863;
    let (mut world, _db, _rx) = setup();
    world.forced_now_millis = Some(NOON);
    let xml = format!(
        r#"<event name="Test" active="{}-{}">
        <droplist><add item="{EVENT_ITEM}" min="2" max="2" chance="100%" /></droplist></event>"#,
        date(NOON, -1),
        date(NOON, 5),
    );
    let ev = lte::parse_config("BirthOfDraco", &xml, NOON, &|_| true, &|_| true);
    lte::init_one(&mut world, ev, NOON);
    world.cfg.character.auto_loot = true;
    let (x, y, z) = at(&world, ME);
    let _other_rx = ingame_player(&mut world, 2, OTHER, x + 20, y, z);
    let level = world.data.npc_data.get(20_001).unwrap().level;
    for oid in [ME, OTHER] {
        set_level(&mut world, oid, level);
    }
    let wolf = beside(&mut world, 20_001);
    let whole = hp(&world, wolf);
    combat::npc_receive_damage(&mut world, wolf, ME, whole - 1.0, DamageHit::default());
    combat::npc_receive_damage(&mut world, wolf, OTHER, 5.0, DamageHit::default());
    assert_eq!(count_of(&world, OTHER, EVENT_ITEM), 2, "the killer's");
    assert_eq!(count_of(&world, ME, EVENT_ITEM), 0);
}

/// The whole drop path: a monster dies and the event's item is looted.
#[test]
fn a_monster_of_an_event_drops_its_item() {
    let (mut world, _db, _rx) = setup();
    begin(&mut world, "BirthOfDraco");
    world.cfg.character.auto_loot = true;
    let level = world.data.npc_data.get(20_001).unwrap().level;
    let set = |world: &mut World, level: i32| {
        world.player_mut(ME).level = level;
    };
    for (mine, expected) in [(level + 10, 0), (level + 9, 2)] {
        set(&mut world, mine);
        let wolf = beside(&mut world, 20_001);
        game_loop::combat::npc_receive_damage(&mut world, wolf, ME, 1e9, DamageHit::default());
        assert_eq!(count_of(&world, ME, 34863), expected, "at {mine}");
    }
}

/// `getRandom(100) > 50` loses: a roll of 50 wins, 51 only costs the stake.
#[test]
fn the_heavy_medal_game_climbs_and_ends_at_the_wolf() {
    const MEDAL: i32 = 6393;
    const BADGES: [i32; 4] = [6399, 6400, 6401, 6402];
    let (mut world, _db, mut rx) = setup();
    begin(&mut world, "HeavyMedal");
    beside(&mut world, 31229);
    give(&mut world, MEDAL, 80);
    // The roll, the medals left, and the badge held after it: each takes the
    // place of the last.
    for (roll, medals, badge) in [
        (51, 75, None),
        (50, 70, Some(6399)),
        (0, 60, Some(6400)),
        (0, 40, Some(6401)),
        (0, 0, Some(6402)),
    ] {
        world.force_roll(roll);
        press(&mut world, &mut rx, "HeavyMedal", "heads");
        assert_eq!(count_of(&world, ME, MEDAL), medals, "{badge:?} on {roll}");
        for id in BADGES {
            let held = i64::from(badge == Some(id));
            assert_eq!(count_of(&world, ME, id), held, "{id} on {roll}");
        }
    }
    // F262: the next one threw.
    for button in ["game", "tails", "talk"] {
        let (html, _) = press(&mut world, &mut rx, "HeavyMedal", button);
        assert!(html.contains("highest level possible"), "{button}: {html}");
    }
}

/// Freya's potion, for one Adena, waits twenty hours on the game's clock.
#[test]
fn freyas_potion_costs_an_adena_and_waits_twenty_hours() {
    const POTION: i32 = 15440;
    let (mut world, _db, mut rx) = setup();
    begin(&mut world, "FreyaCelebration");
    beside(&mut world, 13296);
    give(&mut world, ADENA, 1);
    // When, the Adena given first, the refusal, and the potions had by then.
    let wait = sm_ids::S1_WILL_BE_AVAILABLE_FOR_RE_USE_AFTER_S2_HR_S3_MIN;
    for (case, now, adena, refusal, potions) in [
        ("the first", NOON, 0, None, 1),
        ("no Adena", NOON, 0, Some(sm_ids::YOU_NEED_S2_S1_S), 1),
        ("at once", NOON, 1, Some(wait), 1),
        (
            "a minute early",
            NOON + 20 * HOUR - 60_000,
            0,
            Some(wait),
            1,
        ),
        ("twenty hours on", NOON + 20 * HOUR + 1, 0, None, 2),
    ] {
        world.forced_now_millis = Some(now);
        if adena > 0 {
            give(&mut world, ADENA, adena);
        }
        let (_, out) = press(&mut world, &mut rx, "FreyaCelebration", "give_potion");
        for sm in [wait, sm_ids::YOU_NEED_S2_S1_S] {
            assert_eq!(has_sm(&out, sm), refusal == Some(sm), "{case}: line {sm}");
        }
        assert_eq!(count_of(&world, ME, POTION), potions, "{case}");
    }
}

/// Master Yogi's 24, at his price and once in six hours.
#[test]
fn master_yogis_scrolls_come_once_in_six_hours() {
    let (mut world, _db, mut rx) = setup();
    begin(&mut world, "MasterOfEnchanting");
    beside(&mut world, 32599);
    give(&mut world, ADENA, 10_000_000);
    press(&mut world, &mut rx, "MasterOfEnchanting", "buy_scroll_24");
    let (_, out) = press(&mut world, &mut rx, "MasterOfEnchanting", "buy_scroll_24");
    assert_eq!(count_of(&world, ME, 13540), 24);
    assert_eq!(count_of(&world, ME, ADENA), 5_000_000);
    assert!(has_sm(
        &out,
        sm_ids::THERE_ARE_S1_HR_AND_S2_MIN_REMAINING_UNTIL_THE_ITEM_CAN_BE_OBTAINED_AGAIN
    ));
}

#[test]
fn the_necklaces_of_the_jubilee_come_once_each() {
    let (mut world, _db, mut rx) = setup();
    begin(&mut world, "LoversJubilee");
    beside(&mut world, 4305);
    let (_, out) = press(&mut world, &mut rx, "LoversJubilee", "50020_6");
    assert!(has_sm(&out, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA));
    give(&mut world, ADENA, 5000);
    press(&mut world, &mut rx, "LoversJubilee", "50020_6");
    assert_eq!(count_of(&world, ME, 20906), 10, "ten blue buds");
    for _ in 0..2 {
        press(&mut world, &mut rx, "LoversJubilee", "50020_9");
        press(&mut world, &mut rx, "LoversJubilee", "50020_20");
    }
    assert_eq!(count_of(&world, ME, 20908), 1);
    assert_eq!(count_of(&world, ME, 20920), 0, "without a ticket");
    give(&mut world, 20914, 1);
    press(&mut world, &mut rx, "LoversJubilee", "50020_20");
    assert_eq!(count_of(&world, ME, 20920), 1);
}

#[test]
fn the_words_of_the_letter_collector() {
    let (mut world, _db, mut rx) = setup();
    begin(&mut world, "LetterCollector");
    beside(&mut world, 33873);
    for letter in [3887, 3884, 3879, 3877, 3880, 3885] {
        give(&mut world, letter, 1);
    }
    press(&mut world, &mut rx, "LetterCollector", "together");
    assert_eq!(count_of(&world, ME, 3884), 1, "one T and one E short");
    give(&mut world, 3887, 1);
    give(&mut world, 3877, 1);
    // Not Tauti, then the last Specter.
    world.force_rolls([1, 2, 13]);
    press(&mut world, &mut rx, "LetterCollector", "together");
    assert_eq!(count_of(&world, ME, 18048), 1);
    assert_eq!(count_of(&world, ME, 3884), 0);
}

/// F262: all three were paid for when Noelle had refused them.
#[test]
fn a_fairys_blessing_leaves_a_mark_when_borne_to_its_end() {
    const MARK: i32 = 40313;
    const TWO_HOURS: u64 = 72_010;
    let (mut world, _db, mut rx) = setup();
    begin(&mut world, "HuntForSanta");
    beside(&mut world, 34008);
    press(&mut world, &mut rx, "HuntForSanta", "receiveBuffAll");
    advance_ticks(&mut world, TWO_HOURS);
    assert_eq!(count_of(&world, ME, MARK), 0);

    press(&mut world, &mut rx, "HuntForSanta", "receiveBuffTree");
    advance_ticks(&mut world, 5);
    let blessed = |world: &World, skill: i32| {
        game_loop::skills::effects::maybe_buff_level(world, ME, skill).is_some()
    };
    assert!(blessed(&world, 16420));
    // Another one instead: the first does not count.
    press(&mut world, &mut rx, "HuntForSanta", "receiveBuffSnowman");
    advance_ticks(&mut world, 5);
    assert!(!blessed(&world, 16420) && blessed(&world, 16421));
    advance_ticks(&mut world, TWO_HOURS);
    assert_eq!(count_of(&world, ME, MARK), 1);
}

#[test]
fn alegria_comes_for_the_hat() {
    let (mut world, _db, mut rx) = setup();
    let gatekeeper = beside(&mut world, 30080);
    let call = |world: &mut World| {
        world.objects.add_components(&ME, LastFolkNpc(gatekeeper));
        bypass(world, 1, "Script CharacterBirthday");
    };
    call(&mut world);
    let alegria = world.npcs_with_id(32600).to_vec();
    assert_eq!(alegria.len(), 1);
    // `addSpawn(…, isSummonSpawn = true)`: she appears as one summoned.
    let npc = world.comp::<model::npc::Npc>(alegria[0]);
    assert!(npc.show_summon_animation);
    world.objects.add_components(&ME, LastFolkNpc(alegria[0]));
    let (html, _) = press(&mut world, &mut rx, "CharacterBirthday", "change");
    assert!(html.contains("Explorer Hat"), "{html}");
    give(&mut world, 10250, 1);
    press(&mut world, &mut rx, "CharacterBirthday", "change");
    assert_eq!(count_of(&world, ME, 21594), 1);

    // She is gone, and the three places are free again.
    for _ in 0..4 {
        call(&mut world);
    }
    assert_eq!(living(&world, 32600).len(), 3);
}

/// Four wins over the turkey, and Santa visits the fighter.
#[test]
fn santa_is_saved_and_says_thanks() {
    const THOMAS: i32 = 13183;
    let (mut world, _db, mut rx) = setup_at(118_035, -126_003, -2585);
    begin(&mut world, "SavingSanta");
    advance_ticks(&mut world, 12);
    let thomas = world.npcs_with_id(THOMAS)[0];
    world.player_mut(ME).level = 85;
    let cast = |world: &mut World, skill: i32| {
        game_loop::quests::notify_skill_see(world, ME, thomas, THOMAS, skill, 1, &[ME], false);
    };
    // Before he has challenged, a throw is nothing.
    cast(&mut world, 21014);
    let thrown = |world: &World| game_loop::skills::effects::maybe_buff_level(world, ME, 23019);
    assert_eq!(thrown(&world), None);

    // He shows his hand by himself, and it is over.
    advance_ticks(&mut world, 160);
    assert!(world.saving_santa.is_open());
    advance_ticks(&mut world, 80);
    assert!(!world.saving_santa.is_open());

    for win in 1..=4 {
        // His challenge, then his hand four seconds later.
        for _ in 0..200 {
            if world.saving_santa.is_open() {
                break;
            }
            advance_ticks(&mut world, 1);
        }
        assert!(world.saving_santa.is_open(), "challenge {win}");
        cast(&mut world, 21015);
        assert_eq!(thrown(&world), Some(2));
        // Rock; and scissors is what he is about to show.
        advance_ticks(&mut world, 50);
        world.saving_santa.set_choice(1);
        advance_ticks(&mut world, 40);
        assert!(!world.saving_santa.is_open());
        let wins = game_loop::skills::effects::maybe_buff_level(&world, ME, 23022);
        assert_eq!(wins, Some(win));
    }
    advance_ticks(&mut world, 2);
    assert!(!world.objects.has_component::<Vitals>(&thomas), "he left");
    assert_eq!(count_of(&world, ME, 20101) + count_of(&world, ME, 20102), 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_DEFEATED_THOMAS_D_TURKEY_AND_RESCUED_SANTA
    ));

    // Two minutes later he finds the player fighting.
    advance_ticks(&mut world, 1150);
    game_loop::combat::refresh_attack_stance(&mut world, ME);
    advance_ticks(&mut world, 60);
    assert_eq!(world.npcs_with_id(104).len(), 1);
    advance_ticks(&mut world, 210);
    assert_eq!(count_of(&world, ME, 20101) + count_of(&world, ME, 20102), 2);
}

#[test]
fn santas_helper_trades() {
    let (mut world, _db, mut rx) = setup();
    beside(&mut world, 31863);
    let (html, _) = press(&mut world, &mut rx, "SavingSanta", "Tree");
    assert!(html.is_empty(), "not outside the event");
    begin(&mut world, "SavingSanta");
    for (item, count) in [(5556, 4), (5557, 4), (5558, 10)] {
        give(&mut world, item, count);
    }
    let (html, _) = press(&mut world, &mut rx, "SavingSanta", "Tree");
    assert!(html.contains("do not have enough"), "{html}");
    press(&mut world, &mut rx, "SavingSanta", "buyTree");
    assert_eq!(count_of(&world, ME, 5560), 0);
    give(&mut world, 5559, 1);
    let (html, _) = press(&mut world, &mut rx, "SavingSanta", "Tree");
    assert!(html.contains("buyTree"), "{html}");
    press(&mut world, &mut rx, "SavingSanta", "buyTree");
    assert_eq!(count_of(&world, ME, 5560), 1);
    assert_eq!(count_of(&world, ME, 5558), 0);

    // F262: the weapons, for a ticket.
    let (html, _) = press(&mut world, &mut rx, "SavingSanta", "getWeapon");
    assert!(html.contains("First get"), "{html}");
    give(&mut world, 20108, 1);
    press(&mut world, &mut rx, "SavingSanta", "weapon_15");
    assert_eq!(count_of(&world, ME, 20108), 1, "there are fourteen");
    press(&mut world, &mut rx, "SavingSanta", "weapon_1");
    assert_eq!(count_of(&world, ME, 20108), 0);
    let inv = world.bag(ME);
    let sword = inv.items().iter().find(|i| i.item_id == 14621).unwrap();
    assert_eq!(sword.enchant_level, 10);
}
