//! Round 18 parity: admin batch A1 — characters and moderation
//! (`docs/salvation/parity-audit-2026-12-24-round18-admin-characters.md`).

use super::*;

use crate::game_loop::combat::target;
use crate::model::components::player::AdminFlags;
use crate::model::punishment::{PunishmentAffect, PunishmentType};
use crate::network::server_packets::sm_ids;

/// A level-100 GM (client 1, oid 7001) and a plain player (client 2, oid
/// 7002, "P7002"), both drained.
fn gm_and_player() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm = ingame_player_access(&mut world, 1, 7001, 100);
    let mut pl = ingame_player_access(&mut world, 2, 7002, 0);
    drain(&mut gm);
    drain(&mut pl);
    (world, gm, pl)
}

fn gm_cmd(world: &mut World, line: &str) {
    on_packet(world, 1, build_admin(line));
}

/// A `confirmDlg="true"` command: issue it, then answer the dialog "yes".
fn gm_cmd_confirmed(world: &mut World, line: &str) {
    gm_cmd(world, line);
    on_packet(
        world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );
}

fn aim(world: &mut World, at: i32) {
    target::set_target(world, 1, 7001, Some(at));
}

fn player(world: &World, oid: i32) -> &Player {
    world.objects.get_component::<Player>(&oid).unwrap()
}

// --- AdminEditChar setters ----------------------------------------------------

/// `//setpk` writes the targeted player's count and answers with Java's two
/// lines; with no target at all Java's catch prints the usage line.
#[test]
fn setpk_reports_java_lines_and_needs_a_target() {
    let (mut world, mut gm, mut pl) = gm_and_player();
    gm_cmd(&mut world, "setpk 5");
    assert_eq!(texts(&drain(&mut gm)), vec!["Usage: //setpk <pk_count>"]);
    assert_eq!(player(&world, 7002).pk_kills, 0);

    aim(&mut world, 7002);
    drain(&mut gm);
    gm_cmd(&mut world, "setpk 5");
    assert_eq!(player(&world, 7002).pk_kills, 5);
    assert!(texts(&drain(&mut gm)).contains(&"P7002's PK count changed to 5".to_string()));
    assert!(texts(&drain(&mut pl)).contains(&"A GM changed your PK count to 5".to_string()));
}

/// `//setpvp` on no player target is `INVALID_TARGET` (Java checks the target
/// before the number for this one).
#[test]
fn setpvp_without_a_player_target_is_invalid_target() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "setpvp 3");
    assert!(has_system_message(&drain(&mut gm), sm_ids::INVALID_TARGET));
}

/// `//setreputation` clamps to `MaxReputation` and reports old and new.
#[test]
fn setreputation_clamps_and_reports_old_and_new() {
    let (mut world, mut gm, _pl) = gm_and_player();
    aim(&mut world, 7002);
    drain(&mut gm);
    let max = world.cfg.pvp.max_reputation;
    gm_cmd(&mut world, &format!("setreputation {}", max + 1000));
    assert_eq!(player(&world, 7002).reputation, max);
    assert!(texts(&drain(&mut gm)).contains(&format!(
        "Successfully Changed karma for P7002 from (0) to ({max})."
    )),);
}

/// `//settitle` keeps spaces (`substring(15)`) and is silent without a player
/// target.
#[test]
fn settitle_keeps_spaces_and_is_silent_without_target() {
    let (mut world, mut gm, mut pl) = gm_and_player();
    gm_cmd(&mut world, "settitle Two Words");
    assert!(texts(&drain(&mut gm)).is_empty());

    aim(&mut world, 7002);
    gm_cmd(&mut world, "settitle Two Words");
    assert_eq!(player(&world, 7002).title, "Two Words");
    assert!(texts(&drain(&mut pl)).contains(&"Your title has been changed by a GM".to_string()));
}

/// `//setnoble` cycles none → Noble → Exalted → none on the target.
#[test]
fn setnoble_cycles_through_the_three_levels() {
    let (mut world, mut gm, mut pl) = gm_and_player();
    aim(&mut world, 7002);
    let state = |w: &World| (player(w, 7002).is_noble, player(w, 7002).is_exalted);
    gm_cmd_confirmed(&mut world, "setnoble");
    assert_eq!(state(&world), (true, false));
    gm_cmd_confirmed(&mut world, "setnoble");
    assert_eq!(state(&world), (true, true));
    gm_cmd_confirmed(&mut world, "setnoble");
    assert_eq!(state(&world), (false, false));
    let lines = texts(&drain(&mut pl));
    assert!(lines.contains(&"A GM changed your nobless status to exalted!".to_string()));
    assert!(lines.contains(&"A GM removed your nobless status!".to_string()));
    assert!(
        texts(&drain(&mut gm)).contains(&"You've changed nobless status of: P7002".to_string())
    );
}

/// `//set_hp` needs a creature target (no self fallback).
#[test]
fn set_hp_needs_a_target() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "set_hp 1");
    assert!(has_system_message(&drain(&mut gm), sm_ids::INVALID_TARGET));
    aim(&mut world, 7002);
    gm_cmd(&mut world, "set_hp");
    assert_eq!(texts(&drain(&mut gm)), vec!["Usage: //set_hp 1000"]);
}

// --- character windows --------------------------------------------------------

/// `//show_characters` without a page is the usage line; with one it is the
/// roster.
#[test]
fn show_characters_needs_a_page() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "show_characters");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Usage: //show_characters <page_number>"]
    );
    gm_cmd(&mut world, "show_characters 0");
    let html = served_any_html(&mut gm).expect("charlist.htm");
    assert!(html.contains("admin_character_info P7002"), "{html}");
}

/// `//partyinfo` on a partyless player says so.
#[test]
fn partyinfo_reports_a_partyless_player() {
    let (mut world, mut gm, _pl) = gm_and_player();
    aim(&mut world, 7002);
    drain(&mut gm);
    gm_cmd(&mut world, "partyinfo");
    assert_eq!(texts(&drain(&mut gm)), vec!["P7002 is not in a party."]);
}

// --- AdminAdmin ----------------------------------------------------------------

/// **J, fixed:** `//diet off` turns diet off (Java's second `nextToken` threw
/// and toggled it on).
#[test]
fn diet_off_turns_it_off() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "diet off");
    let diet = |w: &World| {
        w.objects
            .get_component::<AdminFlags>(&7001)
            .is_some_and(|f| f.diet)
    };
    assert!(!diet(&world));
    assert!(texts(&drain(&mut gm)).contains(&"Diet mode off.".to_string()));
    gm_cmd(&mut world, "diet");
    assert!(diet(&world), "bare toggles");
}

/// `//tradeoff` with no argument toggles; another word changes nothing.
#[test]
fn tradeoff_toggles_bare_and_ignores_other_words() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "tradeoff");
    assert!(player(&world, 7001).trade_refusal);
    assert!(texts(&drain(&mut gm)).contains(&"Trade refusal enabled.".to_string()));
    gm_cmd(&mut world, "tradeoff maybe");
    assert!(player(&world, 7001).trade_refusal);
    assert!(texts(&drain(&mut gm)).is_empty());
}

// --- AdminPunishment -----------------------------------------------------------

/// `//jail <name>` re-enters `punishment_add` with Java's reason and reply;
/// `//unjail` lifts it.
#[test]
fn jail_shortcut_goes_through_punishment_add() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "jail P7002");
    assert!(world.punishments.has_punishment(
        "7002",
        PunishmentAffect::Character,
        PunishmentType::Jail
    ));
    assert!(
        texts(&drain(&mut gm))
            .contains(&"Punishment JAIL have been applied to: CHARACTER P7002!".to_string())
    );
    gm_cmd(&mut world, "unjail P7002");
    assert!(!world.punishments.has_punishment(
        "7002",
        PunishmentAffect::Character,
        PunishmentType::Jail
    ));
}

/// The port-only aliases are gone: `//ban` is not a command.
#[test]
fn ban_alias_is_not_a_command() {
    let (mut world, _gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "ban P7002");
    assert!(!world.punishments.has_punishment(
        "7002",
        PunishmentAffect::Character,
        PunishmentType::Ban
    ));
}

// --- AdminLogin / AdminPetition ------------------------------------------------

/// **J, fixed:** `//server_list_age` stores the age, not the list type.
#[test]
fn server_list_age_sets_the_age_not_the_type() {
    let (mut world, mut gm, _pl) = gm_and_player();
    let list_type = world.cfg.server.server_list_type;
    gm_cmd(&mut world, "server_list_age 18");
    assert_eq!(world.cfg.server.server_list_age, 18);
    assert_eq!(world.cfg.server.server_list_type, list_type);
    assert!(texts(&drain(&mut gm)).contains(&"Server Age changed to 18".to_string()));
}

/// **J, fixed:** `//force_peti` submits the text after the command (Java's
/// `substring(15)` kept "i ").
#[test]
fn force_peti_submits_the_text_after_the_command() {
    let (mut world, _gm, _pl) = gm_and_player();
    aim(&mut world, 7002);
    gm_cmd(&mut world, "force_peti need help");
    let p = world.petitions.pending.values().next().expect("petition");
    assert_eq!(p.content, "need help");
    assert_eq!(p.responder, Some(7001));
}

/// Accepting a petition that already has a responder but is not in process
/// is "not under consultation" (Java's order), not "being processed".
#[test]
fn accept_petition_with_a_responder_is_not_under_consultation() {
    let (mut world, mut gm, _pl) = gm_and_player();
    let ptype = crate::model::petition::PetitionType::from_wire(1).unwrap();
    let id = world
        .petitions
        .submit(None, 7002, "P7002".into(), "x".into(), ptype);
    world.petitions.pending.get_mut(&id).unwrap().responder = Some(9999);
    drain(&mut gm);
    gm_cmd(&mut world, &format!("accept_petition {id}"));
    assert!(has_system_message(
        &drain(&mut gm),
        sm_ids::NOT_UNDER_PETITION_CONSULTATION
    ));
}

// --- AdminTargetSay / AdminMessages --------------------------------------------

/// `//targetsay` on an NPC speaks on `NPC_GENERAL` (22) with the text as typed.
#[test]
fn targetsay_npc_uses_npc_general() {
    let (mut world, mut gm, _pl) = gm_and_player();
    let at = *world.objects.get_component::<Position>(&7001).unwrap();
    add_test_npc(&mut world, 900_001, 47_001, "Monster", 10, at.x, at.y, at.z);
    aim(&mut world, 900_001);
    drain(&mut gm);
    gm_cmd(&mut world, "targetsay hello  there");
    let pkts = drain(&mut gm);
    let say = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::SAY2)
        .expect("CreatureSay");
    let (oid, chat, _name, text, _) = parse_creature_say(say);
    assert_eq!((oid, chat), (900_001, 22));
    assert_eq!(text, "hello  there");
}

/// `//msgx` needs at least one parameter.
#[test]
fn msgx_needs_a_parameter() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "msgx 1983");
    assert!(texts(&drain(&mut gm))[0].starts_with("Command format: //msgx"));
    gm_cmd(&mut world, "msgx 1983 str:'hi there'");
    let pkts = drain(&mut gm);
    assert!(has_system_message(&pkts, 1983));
}

// --- AdminKick / AdminMenu -----------------------------------------------------

/// `//kick_menu` reports a name that is not online.
#[test]
fn kick_menu_reports_a_missing_player() {
    let (mut world, mut gm, _pl) = gm_and_player();
    gm_cmd_confirmed(&mut world, "kick_menu Nobody");
    assert!(
        texts(&drain(&mut gm)).contains(&"Player Nobody was not found in the game.".to_string())
    );
}
