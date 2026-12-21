//! Faction amity and the Hunters Guild's dailies (665–673).

use super::affect_tests::put_in_party;
use super::level_80_tests::new_day;
use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;
use crate::game_loop::character::faction::{self, Faction};
use crate::game_loop::quests;
use crate::model::components::social::Quests;
use crate::model::components::space::Position;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::sm_ids;

pub(super) const MATE: i32 = 7402;
const ARCTURUS: i32 = 34267;
const COLIN: i32 = 30703;
const POINTS: &str = "HUNTERS_GUILD";

fn points(world: &World, player: i32) -> i32 {
    game_loop::helpers::player_var_int(world, player, POINTS, 0)
}

fn set_points(world: &mut World, points: i32) {
    game_loop::helpers::set_player_var_int(world, PLAYER, POINTS, points);
}

/// A party mate holding `quest` at `cond`, standing `offset` from the player.
pub(super) fn mate_on(world: &mut World, quest: &str, cond: i32, offset: i32) {
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    let (x, y, z) = (p.x + offset, p.y, p.z);
    let _rx = ingame_player(world, 2, MATE, x, y, z);
    set_level(world, MATE, 85);
    let mut quests = Quests::default();
    let qs = quests.0.entry(quest.to_string()).or_default();
    qs.state = model::quest::state::STARTED;
    qs.vars.insert("cond".into(), cond.to_string());
    world.objects.add_components(&MATE, quests);
    put_in_party(world, PLAYER, MATE);
}

fn menu(world: &mut World, npc: i32, reply: i32) {
    quests::dispatch::notify_menu_select(
        world,
        1,
        PLAYER,
        npc,
        &format!("menu_select?ask=667&reply={reply}"),
    );
}

/// The levels end at 200, 4000 … 64000 points for the Hunters Guild. A gain
/// is announced, and so is a new level; the last points stop at the top.
#[test]
fn faction_points_levels_and_messages() {
    let (mut world, mut rx) = ti_world(85);
    let gained = sm_ids::YOU_OBTAINED_S1_FACTION_POINTS_FOR_S2;
    let level_up = sm_ids::THE_AMITY_LEVEL_OF_S1_HAS_INCREASED_OPEN_THE_FACTIONS_WINDOW_TO_CHECK;
    let guild = Faction::HuntersGuild;

    faction::add_points(&mut world, PLAYER, guild, 200);
    assert_eq!(faction::level(&world, PLAYER, guild), 0);
    let pkts = drain(&mut rx);
    let sm = pkts
        .iter()
        .find(|p| has_system_message(std::slice::from_ref(p), gained))
        .expect("the gain is announced");
    // Two parameters: an int (type 1) and the faction (type 24, one byte).
    assert_eq!(sm[3..], [2, 1, 200, 0, 0, 0, 24, 7]);
    assert!(!has_system_message(&pkts, level_up));

    faction::add_points(&mut world, PLAYER, guild, 1);
    assert_eq!(faction::level(&world, PLAYER, guild), 1);
    assert!(has_system_message(&drain(&mut rx), level_up));

    set_points(&mut world, 63_950);
    faction::add_points(&mut world, PLAYER, guild, 100);
    assert_eq!(
        points(&world, PLAYER),
        64_000,
        "no more than the last level"
    );
    assert_eq!(faction::level(&world, PLAYER, guild), 6);
    assert!(!has_system_message(&drain(&mut rx), gained));
    assert_eq!(
        faction::level(&world, PLAYER, Faction::AdventureGuild),
        0,
        "each faction has its own"
    );
}

/// `RequestUserFactionInfo`: all eight factions with level and progress.
/// F211: the bar runs over the level the player is in.
#[test]
fn factions_window() {
    let (mut world, mut rx) = ti_world(85);
    // Halfway through level 1 (200 to 4000).
    set_points(&mut world, 2100);
    drain(&mut rx);
    let mut body = PLAYER.to_le_bytes().to_vec();
    body.push(1);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_USER_FACTION_INFO, &body),
    );
    let pkts = drain(&mut rx);
    let pkt = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_FACTION_INFO))
        .expect("the window's data");
    assert_eq!(pkt[3..7], PLAYER.to_le_bytes());
    assert_eq!(pkt[7], 1, "and open it");
    assert_eq!(pkt[8..12], 8i32.to_le_bytes());
    assert_eq!(pkt.len(), 12 + 8 * 7);
    let row = &pkt[12 + 6 * 7..][..7];
    assert_eq!((row[0], &row[1..3]), (7, &[1u8, 0][..]));
    assert_eq!(row[3..7], 0.5f32.to_le_bytes());
}

const Q665: &str = "Q00665_BasicTrainingForHunterGuildMember";

/// 665 for a new member: one boss, 100 points, once a day. The two-boss
/// mission is refused (F211), and a chosen mission stays chosen.
#[test]
fn q665_first_mission() {
    let (mut world, mut rx) = ti_world(84);
    let arcturus = npc_here(&mut world, ARCTURUS);
    talk(&mut world, arcturus, Q665);
    event(&mut world, arcturus, Q665, "select_mission");
    assert_ne!(quest_cond(&world, PLAYER, Q665), Some(1), "85 first");
    set_level(&mut world, PLAYER, 85);
    talk(&mut world, arcturus, Q665);
    drain(&mut rx);
    event(&mut world, arcturus, Q665, "select_mission");
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(1));
    assert!(
        any_html(&mut rx).contains("34267-05.html"),
        "refusal button"
    );
    event(&mut world, arcturus, Q665, "34267-05.html");
    assert!(any_html(&mut rx).contains("Must be 4"));
    event(&mut world, arcturus, Q665, "34267-07a.html");
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(1), "level 4 only");
    event(&mut world, arcturus, Q665, "34267-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(2));
    event(&mut world, arcturus, Q665, "34267-10.html");
    assert_eq!(points(&world, PLAYER), 0, "not before the kill");
    kill(&mut world, 19253);
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(4));
    event(&mut world, arcturus, Q665, "34267-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(4), "not again");
    event(&mut world, arcturus, Q665, "34267-10.html");
    assert_eq!(points(&world, PLAYER), 100);
    assert!(quest_completed(&world, PLAYER, Q665));

    talk(&mut world, arcturus, Q665);
    event(&mut world, arcturus, Q665, "select_mission");
    assert!(quest_completed(&world, PLAYER, Q665), "not today");
    new_day(&mut world, Q665);
    talk(&mut world, arcturus, Q665);
    event(&mut world, arcturus, Q665, "select_mission");
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(1));
}

/// 665 at amity level 4: two bosses for 150 points, with the working
/// buttons of F211. A mate with nothing to hunt takes no kill.
#[test]
fn q665_second_mission() {
    let (mut world, mut rx) = ti_world(85);
    set_points(&mut world, 19_901);
    let arcturus = npc_here(&mut world, ARCTURUS);
    talk(&mut world, arcturus, Q665);
    event(&mut world, arcturus, Q665, "select_mission");
    drain(&mut rx);
    event(&mut world, arcturus, Q665, "34267-06a.html");
    let page = any_html(&mut rx);
    assert!(page.contains(&format!("Script {Q665} 34267-07a.html")));
    assert!(page.contains(&format!("Script {Q665} return")));
    event(&mut world, arcturus, Q665, "return");
    assert!(any_html(&mut rx).contains("34267-06a.html"));
    event(&mut world, arcturus, Q665, "34267-07a.html");
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(3));
    let log = |world: &mut World| {
        let script = world.quests.by_name(Q665).expect("registered").clone();
        let mut ctx = quests::QuestCtx::new_for_test(world, 1, PLAYER, script.clone());
        script.npc_log_list(&mut ctx)
    };
    assert_eq!(log(&mut world), [(66505, true, 0)]);
    mate_on(&mut world, Q665, 1, 100);
    kill(&mut world, 26136);
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(3));
    assert_eq!(log(&mut world), [(66505, true, 1)]);
    kill(&mut world, 25877);
    assert_eq!(quest_cond(&world, PLAYER, Q665), Some(5));
    assert_eq!(quest_cond(&world, MATE, Q665), Some(1));
    event(&mut world, arcturus, Q665, "34267-10.html");
    assert_eq!(points(&world, PLAYER), 20_051);
}

/// F211: a member who has not chosen a mission has nothing to hunt.
#[test]
fn q665_kill_needs_a_mission() {
    let (mut world, _rx) = ti_world(85);
    mate_on(&mut world, Q665, 1, 100);
    kill(&mut world, 19253);
    kill(&mut world, 19253);
    assert_eq!(quest_cond(&world, MATE, Q665), Some(1));
}

/// 666 and 668–673: amity and level, a boss for the party in range, the
/// points once and only for the kill (F211), and a fresh offer on the next
/// day's first click.
#[test]
fn hunts_666_to_673() {
    // Quest, points that just miss the amity level, a boss, the pay.
    for (quest, too_few, boss, pay) in [
        ("Q00666_HunterGuildMembersKnowledge", 200, 25972, 150),
        ("Q00668_ABattleWithTheGiants", 200, 29305, 150),
        ("Q00669_DesperateFightWithTheDragons", 4000, 29028, 200),
        ("Q00670_DefeatingTheLordOfSeed", 4000, 29196, 100),
        ("Q00671_PathToFindingThePast", 9600, 23664, 100),
        ("Q00672_ArchenemyEmbryo", 19_900, 26236, 150),
        ("Q00673_BelethAmbition", 9600, 26249, 100),
    ] {
        let (mut world, mut rx) = ti_world(85);
        for npc_id in [ARCTURUS, COLIN] {
            let npc = npc_here(&mut world, npc_id);
            set_points(&mut world, too_few);
            talk(&mut world, npc, quest);
            event(&mut world, npc, quest, &format!("{npc_id}-04.htm"));
            assert_ne!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");

            set_points(&mut world, too_few + 1);
            talk(&mut world, npc, quest);
            event(&mut world, npc, quest, &format!("{npc_id}-04.htm"));
            assert_eq!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");
            event(&mut world, npc, quest, &format!("{npc_id}-07.html"));
            assert_eq!(points(&world, PLAYER), too_few + 1, "{quest}: no kill");
            if npc_id == ARCTURUS {
                mate_on(&mut world, quest, 1, 100);
            }
            kill(&mut world, boss);
            assert_eq!(quest_cond(&world, PLAYER, quest), Some(2), "{quest}");
            assert_eq!(quest_cond(&world, MATE, quest), Some(2), "{quest}");
            event(&mut world, npc, quest, &format!("{npc_id}-07.html"));
            assert_eq!(points(&world, PLAYER), too_few + 1 + pay, "{quest}");
            assert!(quest_completed(&world, PLAYER, quest));

            new_day(&mut world, quest);
            drain(&mut rx);
            talk(&mut world, npc, quest);
            assert!(
                any_html(&mut rx).contains(&format!("{npc_id}-02.htm")),
                "{quest}: the offer, at once"
            );
        }
    }
}

/// A mate out of the party's range gets nothing from the kill.
#[test]
fn hunt_range() {
    let quest = "Q00670_DefeatingTheLordOfSeed";
    let (mut world, _rx) = ti_world(85);
    mate_on(&mut world, quest, 1, 5000);
    kill(&mut world, 29163);
    assert_eq!(quest_cond(&world, MATE, quest), Some(1));
}

const Q667: &str = "Q00667_HowToCoverShilensEyes";

/// 667: Anakim or Lilith for the party within 1000; 150 points, or 300 and
/// a Faction Amity Token.
#[test]
fn q667_shilens_eyes() {
    for (npc_id, boss) in [
        (ARCTURUS, 25915),
        (ARCTURUS, 25286),
        (COLIN, 25919),
        (COLIN, 25283),
    ] {
        let (mut world, mut rx) = ti_world(84);
        set_points(&mut world, 201);
        let npc = npc_here(&mut world, npc_id);
        drain(&mut rx);
        talk(&mut world, npc, Q667);
        assert!(!any_html(&mut rx).is_empty(), "F211: a page for the young");
        event(&mut world, npc, Q667, "quest_accept");
        assert_ne!(quest_cond(&world, PLAYER, Q667), Some(1));
        set_level(&mut world, PLAYER, 85);
        set_points(&mut world, 200);
        event(&mut world, npc, Q667, "quest_accept");
        assert_ne!(quest_cond(&world, PLAYER, Q667), Some(1), "amity 1");
        set_points(&mut world, 201);
        talk(&mut world, npc, Q667);
        set_points(&mut world, 200);
        event(&mut world, npc, Q667, "quest_accept");
        assert_eq!(quest_cond(&world, PLAYER, Q667), Some(0), "amity 1 still");
        set_points(&mut world, 201);
        drain(&mut rx);
        for reply in [1, 2] {
            menu(&mut world, npc, reply);
            assert!(!any_html(&mut rx).is_empty(), "page for {reply}");
        }
        event(&mut world, npc, Q667, "quest_accept");
        assert_eq!(quest_cond(&world, PLAYER, Q667), Some(1));
        menu(&mut world, npc, 1001);
        assert_eq!(points(&world, PLAYER), 201, "not before the kill");

        mate_on(&mut world, Q667, 1, 1300);
        kill(&mut world, boss);
        assert_eq!(quest_cond(&world, PLAYER, Q667), Some(2));
        assert_eq!(quest_cond(&world, MATE, Q667), Some(1), "too far");
        menu(&mut world, npc, 1002);
        assert_eq!(quest_cond(&world, PLAYER, Q667), Some(2), "no token");
        assert_eq!(points(&world, PLAYER), 201);
        if npc_id == ARCTURUS {
            give_item(&mut world, PLAYER, 990_001, 48030, 2);
            menu(&mut world, npc, 1002);
            assert_eq!(item_count(&world, PLAYER, 48030), 1);
            assert_eq!(points(&world, PLAYER), 501);
        } else {
            menu(&mut world, npc, 1001);
            assert_eq!(points(&world, PLAYER), 351);
        }
        assert!(quest_completed(&world, PLAYER, Q667));
        menu(&mut world, npc, 1001);
        assert!(points(&world, PLAYER) <= 501, "paid once");
    }
}
