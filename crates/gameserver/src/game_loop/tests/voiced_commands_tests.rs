//! The voiced commands' internals — `ChatAdmin`, the `ChatGeneral`
//! split, `Offline`'s registration, `Banking`, `Premium`, and `AutoPlay`'s
//! panel, pages and login/logout listeners.

use super::*;
use crate::game_loop::automation::play;
use crate::game_loop::automation::use_items;
use crate::game_loop::moderation::punishment;
use data::model::components::player::{AdminVisuals, AutoPlaySettings, AutoUseSettings};
use data::model::components::skills::SkillBook;

const MOD: i32 = 3001;
const TARGET: i32 = 3002;

/// A level-30 moderator on client 1 and an ordinary player on client 2, both
/// known to `CharInfoTable` by name, with the dist's admin rights.
fn moderation_world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = test_world();
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    world.cfg.custom_npc.chat_admin = true;
    let mut m = ingame_player_access(&mut world, 1, MOD, 30);
    let mut t = ingame_player(&mut world, 2, TARGET, 0, 0, 0);
    world.char_ids_by_name.insert("p3001".into(), MOD);
    world.char_ids_by_name.insert("p3002".into(), TARGET);
    drain(&mut m);
    drain(&mut t);
    (world, m, t)
}

/// A level-30 moderator may `.banchat`: Java looks the bare command up in
/// `AdminCommands.xml` (`banchat`, level 30), not `admin_banchat`. The target
/// is told who did it and wears the `NO_CHAT` visual.
#[test]
fn a_level_30_moderator_chat_bans_by_the_bare_command_right() {
    let (mut world, mut m, mut t) = moderation_world();
    say(&mut world, ".banchat P3002 10");
    assert!(punishment::is_chat_banned(&world, TARGET));
    assert!(
        texts(&drain(&mut m)).contains(&"Player P3002 chat banned for 10 minutes.".to_string())
    );
    assert!(texts(&drain(&mut t)).contains(&"Chat banned by moderator P3001".to_string()));
    assert!(
        world
            .objects
            .get_component::<AdminVisuals>(&TARGET)
            .is_some_and(|v| v.0.contains(&68)),
        "NO_CHAT over the head"
    );

    // Lifted again with `.chatunban`.
    say(&mut world, ".chatunban P3002");
    assert!(!punishment::is_chat_banned(&world, TARGET));
    assert!(texts(&drain(&mut m)).contains(&"Player P3002 chat unbanned.".to_string()));
    assert!(texts(&drain(&mut t)).contains(&"Chat unbanned by moderator P3001".to_string()));
    say(&mut world, ".unbanchat P3002");
    assert!(texts(&drain(&mut m)).contains(&"Player is not chat banned!".to_string()));
}

/// J, fixed: no minutes is "forever" and stays — Java's `now + 0` ended the
/// ban the moment it began.
#[test]
fn a_chat_ban_without_minutes_is_permanent() {
    let (mut world, mut m, _t) = moderation_world();
    say(&mut world, ".chatban P3002");
    assert!(texts(&drain(&mut m)).contains(&"Player P3002 chat banned forever.".to_string()));
    advance_world(&mut world, 50);
    assert!(punishment::is_chat_banned(&world, TARGET), "still banned");
}

/// `ChatAdmin`'s refusals, in Java's words.
#[test]
fn chat_admin_refuses_in_javas_words() {
    let (mut world, mut m, _t) = moderation_world();
    let reply = |world: &mut World, m: &mut UnboundedReceiver<bytes::Bytes>, line: &str| {
        say(world, line);
        texts(&drain(m))
    };
    assert_eq!(
        reply(&mut world, &mut m, ".banchat"),
        vec!["Usage: .banchat name [minutes]".to_string()]
    );
    assert_eq!(
        reply(&mut world, &mut m, ".unbanchat"),
        vec!["Usage: .unbanchat name".to_string()]
    );
    assert_eq!(
        reply(&mut world, &mut m, ".banchat Nobody"),
        vec!["Player not found!".to_string()]
    );
    assert_eq!(
        reply(&mut world, &mut m, ".banchat P3001"),
        vec!["You can't ban yourself!".to_string()]
    );
    world.char_ids_by_name.insert("gone".into(), 9999);
    assert_eq!(
        reply(&mut world, &mut m, ".banchat Gone"),
        vec!["Player not online!".to_string()]
    );
    // A fellow moderator holds the same right.
    world.player_mut(TARGET).access_level = 30;
    assert_eq!(
        reply(&mut world, &mut m, ".banchat P3002"),
        vec!["You can't ban moderator!".to_string()]
    );
    assert!(!punishment::is_chat_banned(&world, TARGET));
}

/// Without the right the line does nothing at all: no reply, and not said.
#[test]
fn a_player_without_the_right_gets_nothing() {
    let (mut world, _m, mut t) = moderation_world();
    send(
        &mut world,
        2,
        cop::SAY2,
        say2_body(".banchat P3001", 0, None),
    );
    assert!(texts(&drain(&mut t)).is_empty());
    assert!(!punishment::is_chat_banned(&world, MOD));
}

/// `ChatGeneral`'s split: with one token the command is the whole line after
/// the dot, so `.online ` names no command; `. online` names the empty one.
#[test]
fn the_voiced_split_is_chat_generals() {
    let (mut world, ..) = test_world();
    world.cfg.custom_misc.online_command = true;
    let mut rx = ingame_player(&mut world, 1, MOD, 0, 0, 0);
    drain(&mut rx);
    let online = |pkts: &[Vec<u8>]| texts(pkts).iter().any(|t| t.contains("online!"));
    say(&mut world, ".online");
    assert!(online(&drain(&mut rx)));
    say(&mut world, ".online ");
    assert!(!online(&drain(&mut rx)), "trailing space: said aloud");
    say(&mut world, ". online");
    assert!(!online(&drain(&mut rx)), "empty command: said aloud");
    say(&mut world, ".online x");
    assert!(online(&drain(&mut rx)), "params after one delimiter");
}

/// `Offline` is registered only with `EnableOfflineCommand` and an offline
/// mode on; otherwise `.offline` is said aloud and nothing answers it.
#[test]
fn offline_is_unregistered_without_its_switches() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, MOD, 0, 0, 0);
    for (command, trade, craft, registered) in [
        (false, true, true, false),
        (true, false, false, false),
        (true, true, false, true),
        (true, false, true, true),
    ] {
        let cfg = &mut world.cfg.offline_trade;
        cfg.enable_offline_command = command;
        cfg.trade_enable = trade;
        cfg.craft_enable = craft;
        drain(&mut rx);
        say(&mut world, ".offline");
        let out = drain(&mut rx);
        let case = format!("command {command}, trade {trade}, craft {craft}");
        // Without a store open the handler answers just this.
        assert_eq!(
            has_sm(&out, server_packets::sm_ids::PRIVATE_STORE_ALREADY_CLOSED),
            registered,
            "answered: {case}"
        );
        assert_eq!(
            has_opcode(&out, server_packets::opcodes::SAY2),
            !registered,
            "said aloud: {case}"
        );
    }
}

/// `.deposit` / `.withdraw` swap adena for goldbars at the configured rate, and
/// say so when the player is short. J, fixed: Java's banking add sends no
/// `InventoryUpdate`; here the new goldbar reaches the client with one (after
/// the adena's own).
#[test]
fn banking_swaps_adena_for_goldbars() {
    const ADENA: i32 = 57;
    const GOLDBAR: i32 = 3470;
    let (mut world, ..) = test_world();
    world.cfg.banking.enabled = true;
    world.cfg.banking.adena = 1_000_000;
    world.cfg.banking.goldbars = 1;
    // The goldbar is a new item: it needs an object id and its template.
    world.id_pool = 0x4000_0000..0x4000_0100;
    world.data.item_data = data::dist::items_owned();
    let mut rx = ingame_player(&mut world, 1, MOD, 0, 0, 0);
    let held = |w: &World| (item_count(w, MOD, ADENA), item_count(w, MOD, GOLDBAR));

    drain(&mut rx);
    say(&mut world, ".deposit");
    assert!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| sysmsg_text(p))
            .any(|t| t.contains("do not have enough Adena")),
        "the shortfall is explained"
    );
    assert_eq!(held(&world), (0, 0), "nothing moves");

    give_item(&mut world, MOD, 0x7000_0600, ADENA, 1_000_000);
    drain(&mut rx);
    say(&mut world, ".deposit");
    assert_eq!(held(&world), (0, 1), "the adena spent, a goldbar minted");
    let updates = drain(&mut rx).iter().filter(|p| p[0] == 0x21).count();
    assert_eq!(updates, 2, "the adena taken and the goldbar given");

    say(&mut world, ".withdraw");
    assert_eq!(held(&world), (1_000_000, 0), "the round trip is lossless");
}

/// `.premium` prints Java's `float`s ("x1.0", "x2.0") and its raw `&`.
#[test]
fn the_premium_panel_prints_javas_floats() {
    let (mut world, ..) = test_world();
    world.cfg.premium.enabled = true;
    world.cfg.rates.rate_xp = 1.0;
    world.cfg.premium.rate_xp = 2.0;
    let mut rx = ingame_player(&mut world, 1, MOD, 0, 0, 0);
    drain(&mut rx);
    say(&mut world, ".premium");
    let html = served_html(&mut rx).expect("the panel");
    assert!(
        html.contains("Rate XP: <font color=\"LEVEL\"> x1.0<br1>"),
        "{html}"
    );
    assert!(
        html.contains("Rate XP: <font color=\"LEVEL\"> x2.0<br1>"),
        "{html}"
    );
    assert!(html.contains("Premium Info & Rules"), "{html}");
}

fn play_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.cfg.auto_play.enabled = true;
    world.cfg.auto_play.premium_only = false;
    // The panel and page templates are the dist's `mods/AutoPlay/*.htm`.
    world.data.root = data::DIST_GAME.to_string();
    let rx = ingame_player(&mut world, 1, MOD, 0, 0, 0);
    // Only the skills a test teaches are on the skill page.
    world.comp_mut::<SkillBook>(MOD).0.clear();
    (world, rx)
}

/// `AutoPlayPremium` answers a non-premium player with a screen message, the
/// same line in chat and `ActionFailed`.
#[test]
fn the_premium_gate_explains_itself() {
    let (mut world, mut rx) = play_world();
    world.cfg.auto_play.premium_only = true;
    drain(&mut rx);
    say(&mut world, ".play");
    let pkts = drain(&mut rx);
    assert!(got(&pkts, 0x39), "ExShowScreenMessage");
    assert!(
        texts(&pkts).contains(&"This command is only available to premium players.".to_string())
    );
    assert!(
        pkts.contains(&server_packets::action_failed()),
        "ActionFailed"
    );
}

/// The main panel carries Java's button blocks: the potion block's HP-percent
/// box shows the current percentage.
#[test]
fn the_main_panel_has_the_percent_box() {
    let (mut world, mut rx) = play_world();
    drain(&mut rx);
    say(&mut world, ".play percent 35");
    let html = served_html(&mut rx).expect("an html page");
    assert!(html.contains("HP Percent (35)"), "{html}");
    assert!(
        html.contains("bypass voice .play percent $percentbox"),
        "{html}"
    );
    assert!(html.contains("bypass voice .play start"), "{html}");
}

fn learn(world: &mut World, id: i32, operate: &str) {
    let skill = Skill {
        id,
        level: 1,
        name: format!("Skill {id}"),
        operate_code: operate.into(),
        ..Default::default()
    };
    learn_skill(world, MOD, &skill);
}

/// The skill page lists seven a page without passives, toggles and siege
/// skills, and a row's button carries the page it was pressed on.
#[test]
fn the_skill_page_filters_and_pages() {
    let (mut world, mut rx) = play_world();
    for id in 5001..=5009 {
        learn(&mut world, id, "A1");
    }
    learn(&mut world, 5100, "P");
    learn(&mut world, 5101, "T");
    learn(&mut world, 247, "A1");
    drain(&mut rx);

    say(&mut world, ".playskills");
    let html = served_html(&mut rx).expect("an html page");
    assert!(
        html.contains("Page 1 of 2"),
        "nine skills, two pages: {html}"
    );
    assert!(html.contains("Skill 5007") && !html.contains("Skill 5008"));
    assert!(!html.contains("Skill 5100") && !html.contains("Skill 5101"));
    assert!(
        !html.contains("Skill 247"),
        "Build Headquarters is a siege skill"
    );

    say(&mut world, ".playskills 2 5009");
    let html = served_html(&mut rx).expect("an html page");
    assert!(html.contains("Page 2 of 2"), "{html}");
    assert!(html.contains("bypass voice .playskills 2 5009"), "{html}");
    assert_eq!(use_items::settings(&world, MOD).buffs, vec![5009]);

    // A passive is not on the page, so it cannot be added.
    say(&mut world, ".playskills 1 5100");
    assert_eq!(use_items::settings(&world, MOD).buffs, vec![5009]);
    drain(&mut rx);
    // A page past the last shows the last.
    say(&mut world, ".playskills 9");
    assert!(
        served_html(&mut rx)
            .expect("an html page")
            .contains("Page 2 of 2")
    );
}

/// With `EnableAutoSkill` off the page still opens; a press changes nothing.
#[test]
fn a_switched_off_page_opens_but_does_not_toggle() {
    let (mut world, mut rx) = play_world();
    world.cfg.auto_play.skill = false;
    learn(&mut world, 5001, "A1");
    drain(&mut rx);
    say(&mut world, ".playskills 1 5001");
    assert!(
        served_html(&mut rx)
            .expect("an html page")
            .contains("Skill 5001")
    );
    assert!(use_items::settings(&world, MOD).buffs.is_empty());
}

/// Supply items are etc items with a continuous, non-`HP_RECOVER` skill;
/// potions those with an `HP_RECOVER` one.
#[test]
fn the_item_pages_filter_by_skill_kind() {
    let (mut world, mut rx) = play_world();
    for (item_id, skill_id, operate, abnormal) in [
        (7001, 9301, "A2", "SPEED_UP"),
        (7002, 9302, "A1", ""),
        (7003, 9303, "A1", "HP_RECOVER"),
    ] {
        let mut t = data::item_data::template::ItemTemplate::default();
        t.item_id = item_id;
        t.name = format!("Item {item_id}");
        t.is_stackable = true;
        t.item_skills = vec![(skill_id, 1)];
        world.data.item_data.insert_for_test(t);
        world.data.skill_data.insert_for_test(Skill {
            id: skill_id,
            level: 1,
            operate_code: operate.into(),
            abnormal_type: abnormal.into(),
            ..Default::default()
        });
        give_to_player(&mut world, item_id, 1, 0x7000_0700 + item_id, MOD);
    }
    drain(&mut rx);

    say(&mut world, ".playitems");
    let html = served_html(&mut rx).expect("an html page");
    assert!(html.contains("Item 7001"), "{html}");
    assert!(!html.contains("Item 7002") && !html.contains("Item 7003"));

    say(&mut world, ".playpotion");
    let html = served_html(&mut rx).expect("an html page");
    assert!(html.contains("Item 7003"), "{html}");
    assert!(!html.contains("Item 7001") && !html.contains("Item 7002"));

    say(&mut world, ".playitems 1 7002");
    assert!(use_items::settings(&world, MOD).supply_items.is_empty());
    say(&mut world, ".playitems 1 7001");
    assert_eq!(use_items::settings(&world, MOD).supply_items, vec![7001]);
}

/// `ON_PLAYER_LOGOUT` writes the panel to `PlayerVariables`, `ON_PLAYER_LOGIN`
/// reads it back, and `ResumeAutoPlay` restarts a player who left playing.
/// J, fixed: the potion chosen in the session is the one kept. Without
/// `ResumeAutoPlay` the panel comes back but the loop does not.
#[test]
fn the_panel_survives_a_relog() {
    let (mut world, mut rx) = play_world();
    world.cfg.auto_play.resume = true;
    world.objects.add_components(
        &MOD,
        AutoPlaySettings {
            active: true,
            auto_attack: true,
            pickup: false,
            next_target_mode: 3,
            short_range: true,
            potion_percent: 40,
            ..Default::default()
        },
    );
    world.objects.add_components(
        &MOD,
        AutoUseSettings {
            buffs: vec![1204],
            skills: vec![3, 4],
            supply_items: vec![1835],
            potion_item: 1539,
            ..Default::default()
        },
    );
    play::on_logout(&mut world, MOD);
    assert_eq!(
        crate::game_loop::helpers::player_var(&world, MOD, "AUTO_USE_SETTINGS"),
        Some("0,1,0,3,1,40,1")
    );
    assert_eq!(
        crate::game_loop::helpers::player_var(&world, MOD, "AUTO_USE_POTION"),
        Some("1539")
    );

    world.objects.remove_component::<AutoPlaySettings>(&MOD);
    world.objects.remove_component::<AutoUseSettings>(&MOD);
    drain(&mut rx);
    play::on_login(&mut world, 1, MOD);
    let s = play::settings(&world, MOD).unwrap();
    assert!(s.active, "resumed");
    assert!(s.auto_attack && !s.pickup && s.short_range && s.respectful_hunting);
    assert_eq!((s.next_target_mode, s.potion_percent), (3, 40));
    let u = use_items::settings(&world, MOD);
    assert_eq!(
        (u.buffs, u.skills, u.supply_items, u.potion_item),
        (vec![1204], vec![3, 4], vec![1835], 1539)
    );

    world.cfg.auto_play.resume = false;
    play::on_logout(&mut world, MOD);
    world.objects.remove_component::<AutoPlaySettings>(&MOD);
    play::on_login(&mut world, 1, MOD);
    assert_eq!(play::settings(&world, MOD).unwrap().potion_percent, 40);
    assert!(!play::is_auto_playing(&world, MOD), "not resumed");
}
