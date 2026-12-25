//! Round 18: the castle and fortress scripts and the clan services
//! (`CastleChamberlain`, `CastleDoorManager`, `WyvernManager`, `ClanTrader`,
//! `ClanMaster`, the `Defender` click;
//! `parity-audit-2026-12-24-round18-castle-fort-scripts.md`).

use super::*;
use crate::data::door_data::DoorOpenMethod;
use crate::game_loop::siege::treasury::{add_to_treasury_no_tax, treasury};
use crate::model::castle::CastleSide;

const PLAYER: i32 = 1801;
const CHAMBERLAIN_OID: i32 = 701;
const GLUDIO: i32 = 1;
const CLAN: i32 = 500;

/// Gludio's chamberlain (35100) and player 1801, the leader of the clan that
/// holds Gludio.
fn chamberlain_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _link) = quest_test_world();
    world.castles = vec![castle_row(GLUDIO, "Gludio")];
    add_test_npc(&mut world, CHAMBERLAIN_OID, 35100, "Merchant", 75, 0, 0, 0);
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let mut clan = test_clan(CLAN, PLAYER);
    clan.castle_id = GLUDIO;
    world.clans.insert(CLAN, clan);
    let p = world.objects.get_component_mut::<Player>(&PLAYER).unwrap();
    p.clan_id = CLAN;
    p.clan_leader = true;
    (world, rx)
}

fn chamberlain(world: &mut World, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!(
            "npc_{CHAMBERLAIN_OID}_Script CastleChamberlain {event}"
        )),
    );
}

/// `give_cloak`: the lord's own cloak, Radiant Light or Cold Darkness by the
/// castle's side — not the court magician's member cloaks.
#[test]
fn the_chamberlain_gives_the_lords_own_cloak() {
    let (mut world, _rx) = chamberlain_world();
    add_quest_items(
        &mut world,
        &[
            (34925, "Cloak of Light", false),
            (34926, "Cloak of Darkness", false),
            (34996, "Cloak of Radiant Light", false),
            (34997, "Cloak of Cold Darkness", false),
        ],
    );

    chamberlain(&mut world, "give_cloak");
    assert_eq!(count_of_item(&world, PLAYER, 34996), 1, "the lord's cloak");
    assert_eq!(count_of_item(&world, PLAYER, 34925), 0);

    world.castles[0].side = CastleSide::Dark;
    chamberlain(&mut world, "give_cloak");
    assert_eq!(count_of_item(&world, PLAYER, 34997), 1, "the Dark lord's");
    assert_eq!(count_of_item(&world, PLAYER, 34926), 0);
}

/// J, fixed: a negative `withdraw` took Java's success branch, crediting the
/// treasury. Nothing moves now.
#[test]
fn a_negative_withdrawal_moves_nothing() {
    let (mut world, _rx) = chamberlain_world();
    add_to_treasury_no_tax(&mut world, GLUDIO, 1_000);

    chamberlain(&mut world, "withdraw -500");

    assert_eq!(treasury(&world, GLUDIO), 1_000, "the vault is untouched");
    assert_eq!(adena_of(&world, PLAYER), 0);
}

/// `Castle.openCloseDoor`: the chamberlain opens the castle's own doors only;
/// a door id of somewhere else in the bypass moves nothing.
#[test]
fn the_chamberlain_moves_only_its_castles_doors() {
    let (mut world, _rx) = chamberlain_world();
    insert_siege_zone(&mut world, GLUDIO, -1000, 1000, -1000, 1000);
    crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9101, DoorOpenMethod::None),
    );
    let mut far = test_door(9102, DoorOpenMethod::None);
    (far.x, far.y) = (5000, 5000);
    crate::game_loop::npc::doors::spawn_door_for_test(&mut world, far);

    chamberlain(&mut world, "operate_door 1 9101 9102");

    assert!(world.geo.doors.is_open(9101), "the castle's door opens");
    assert!(!world.geo.doors.is_open(9102), "another door stays shut");
}

/// `Defender.onAction`: a siege guard never talks; the second click attacks
/// only within 600 in height.
#[test]
fn a_siege_guard_click_attacks_within_600_and_never_talks() {
    const CASTLE: i32 = 3;
    let (mut world, ..) = test_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    add_test_npc(&mut world, NPC_OID, 35010, "Defender", 85, 50, 0, 0);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let click = |world: &mut World| handle_action(world, 1, &action_body(NPC_OID, 0));

    // No siege: not attackable, and no chat window either.
    click(&mut world);
    drain(&mut rx);
    click(&mut world);
    assert!(
        drain(&mut rx)
            .iter()
            .all(|p| p[0] != server_packets::opcodes::NPC_HTML_MESSAGE),
        "a guard opens no window"
    );
    assert!(world.objects.get_component::<Intent>(&PLAYER).is_none());

    // During the siege an outsider may attack, but not from 700 above.
    insert_siege_zone(&mut world, CASTLE, -1000, 1000, -1000, 1000);
    let mut siege = siege_with_attacker(CASTLE);
    siege.in_progress = true;
    world.sieges.insert(CASTLE, siege);
    world
        .objects
        .get_component_mut::<model::components::space::Position>(&PLAYER)
        .unwrap()
        .z = 700;
    click(&mut world);
    assert!(
        world.objects.get_component::<Intent>(&PLAYER).is_none(),
        "too far above"
    );

    world
        .objects
        .get_component_mut::<model::components::space::Position>(&PLAYER)
        .unwrap()
        .z = 0;
    click(&mut world);
    assert!(
        world.objects.get_component::<Intent>(&PLAYER).is_some(),
        "level with it, the click attacks"
    );
}

/// Valens (35638) is one of Java's wyvern managers; someone not on a strider
/// hears the strider rule.
#[test]
fn valens_answers_and_wants_a_strider() {
    let (mut world, ..) = quest_test_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    add_test_npc(&mut world, NPC_OID, 35638, "Folk", 75, 50, 0, 0);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    drain(&mut rx);

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Script WyvernManager RideWyvern")),
    );

    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_MAY_ONLY_RIDE_A_WYVERN_WHILE_YOU_RE_RIDING_A_STRIDER
    ));
}

/// J, fixed: a clan member without `MEMBER_FAME` cannot trade by sending the
/// bypass the trader never showed him.
#[test]
fn the_clan_trader_refuses_a_member_without_the_right() {
    let (mut world, ..) = quest_test_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    add_quest_items(&mut world, &[(9910, "Blood Oath", false)]);
    add_test_npc(&mut world, NPC_OID, 32024, "Folk", 75, 50, 0, 0);
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world.clans.insert(77, test_clan(77, 0));
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .clan_id = 77;
    give_item(&mut world, PLAYER, 60_061, 9910, 10);

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Script ClanTrader exchange-bo")),
    );

    assert_eq!(count_of_item(&world, PLAYER, 9910), 10, "nothing taken");
    assert_eq!(world.clans[&77].reputation_score, 0, "nothing given");
}

/// J, fixed: Clan Advent is not stored with the buffs — login lights it again
/// only while the leader is online.
#[test]
fn clan_advent_is_not_saved_with_the_buffs() {
    let (mut world, ..) = quest_test_world();
    world.cfg.character.store_skill_cooltime = true;
    world
        .data
        .skill_data
        .insert_for_test(clan_advent_test_skill());
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    crate::game_loop::clans::apply_clan_advent(&mut world, PLAYER);
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world,
        PLAYER,
        crate::game_loop::clans::CLAN_ADVENT_SKILL_ID
    ));

    let save = crate::game_loop::net::build_save_data(&world, PLAYER).expect("save data");

    assert!(
        !save
            .skill_buffs
            .iter()
            .any(|b| b.skill_id == crate::game_loop::clans::CLAN_ADVENT_SKILL_ID)
    );
}
