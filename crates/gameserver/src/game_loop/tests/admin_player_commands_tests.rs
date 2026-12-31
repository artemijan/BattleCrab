//! The admin commands about players: `AdminEditChar`, `AdminPunishment`,
//! `AdminPetition`, `AdminSkill`, the chat commands. The GM and the player
//! that the other `admin_*_commands_tests` work with are here too.

use super::*;

use crate::game_loop::skills::effects::recompute_npc_buffed_stats;
use data::enums::ChatType;
use data::model::components::combat::TargetRef;
use data::model::components::skills::SkillBook;
use data::model::components::stats::{Speeds, StatModifiers};
use data::model::punishment::{PunishmentAffect, PunishmentType};
use data::model::stats::Stat;
use network::server_packets::sm_ids;

pub(super) const GM: i32 = 7001;
pub(super) const PL: i32 = 7002;

/// Teleports land on the exact point: Java's `teleToLocation(loc, true)`
/// scatters the arrival.
pub(super) fn no_teleport_scatter(world: &mut World) {
    world.cfg.character.offset_on_teleport_enabled = false;
    world.cfg.character.max_offset_on_teleport = 0;
}

/// A level-100 GM (client 1) at (1000, 1000, 0) and a plain player (client 2,
/// "P7002") beside them, both drained. Teleports land on the exact point
/// (`OffsetOnTeleport` off).
pub(super) fn gm_and_player() -> (
    World,
    db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, _db_tx, db_rx, _link) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    no_teleport_scatter(&mut world);
    let mut gm = ingame_player_access(&mut world, 1, GM, 100);
    let mut pl = ingame_player_access(&mut world, 2, PL, 0);
    set_position(&mut world, GM, (1000, 1000, 0));
    set_position(&mut world, PL, (1100, 1000, 0));
    drain(&mut gm);
    drain(&mut pl);
    (world, db_rx, gm, pl)
}

/// `//line` from client 1.
pub(super) fn gm_cmd(world: &mut World, line: &str) {
    gm(world, 1, line);
}

/// The lines `//line` is answered with.
pub(super) fn gm_answer(
    world: &mut World,
    gm: &mut UnboundedReceiver<bytes::Bytes>,
    line: &str,
) -> Vec<String> {
    gm_cmd(world, line);
    texts(&drain(gm))
}

/// A `confirmDlg="true"` command: issue it, then answer the dialog "yes".
pub(crate) fn gm_cmd_confirmed(world: &mut World, line: &str) {
    gm_cmd(world, line);
    send(
        world,
        1,
        cop::DLG_ANSWER,
        dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
    );
}

/// The GM's target; themselves too.
pub(super) fn aim(world: &mut World, at: i32) {
    world.objects.add_components(&GM, TargetRef(Some(at)));
}

// --- AdminEditChar setters ----------------------------------------------------

/// `//setpk` writes the targeted player's count and answers with Java's two
/// lines; with no target at all Java's catch prints the usage line.
#[test]
fn setpk_reports_java_lines_and_needs_a_target() {
    let (mut world, _db, mut gm, mut pl) = gm_and_player();
    gm_cmd(&mut world, "setpk 5");
    assert_eq!(texts(&drain(&mut gm)), vec!["Usage: //setpk <pk_count>"]);
    assert_eq!(player(&world, PL).pk_kills, 0);

    aim(&mut world, PL);
    drain(&mut gm);
    gm_cmd(&mut world, "setpk 5");
    assert_eq!(player(&world, PL).pk_kills, 5);
    assert!(texts(&drain(&mut gm)).contains(&"P7002's PK count changed to 5".to_string()));
    assert!(texts(&drain(&mut pl)).contains(&"A GM changed your PK count to 5".to_string()));
}

/// `//setpvp` on no player target is `INVALID_TARGET` (Java checks the target
/// before the number for this one).
#[test]
fn setpvp_without_a_player_target_is_invalid_target() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "setpvp 3");
    assert!(has_system_message(&drain(&mut gm), sm_ids::INVALID_TARGET));
}

/// `//setreputation` clamps to `MaxReputation` and reports old and new.
#[test]
fn setreputation_clamps_and_reports_old_and_new() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    aim(&mut world, PL);
    drain(&mut gm);
    let max = world.cfg.pvp.max_reputation;
    gm_cmd(&mut world, &format!("setreputation {}", max + 1000));
    assert_eq!(player(&world, PL).reputation, max);
    assert!(texts(&drain(&mut gm)).contains(&format!(
        "Successfully Changed karma for P7002 from (0) to ({max})."
    )),);
}

/// `//settitle` keeps spaces (`substring(15)`) and is silent without a player
/// target.
#[test]
fn settitle_keeps_spaces_and_is_silent_without_target() {
    let (mut world, _db, mut gm, mut pl) = gm_and_player();
    gm_cmd(&mut world, "settitle Two Words");
    commons::assert_empty!(texts(&drain(&mut gm)));

    aim(&mut world, PL);
    gm_cmd(&mut world, "settitle Two Words");
    assert_eq!(player(&world, PL).title, "Two Words");
    assert!(texts(&drain(&mut pl)).contains(&"Your title has been changed by a GM".to_string()));
}

/// `//setnoble` cycles none → Noble → Exalted → none on the target.
#[test]
fn setnoble_cycles_through_the_three_levels() {
    let (mut world, _db, mut gm, mut pl) = gm_and_player();
    aim(&mut world, PL);
    let state = |w: &World| (player(w, PL).is_noble, player(w, PL).is_exalted);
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
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "set_hp 1");
    assert!(has_system_message(&drain(&mut gm), sm_ids::INVALID_TARGET));
    aim(&mut world, PL);
    gm_cmd(&mut world, "set_hp");
    assert_eq!(texts(&drain(&mut gm)), vec!["Usage: //set_hp 1000"]);
}

// --- character windows --------------------------------------------------------

/// `//show_characters` without a page is the usage line; with one it is the
/// roster.
#[test]
fn show_characters_needs_a_page() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    assert_eq!(
        gm_answer(&mut world, &mut gm, "show_characters"),
        ["Usage: //show_characters <page_number>"]
    );
    gm_cmd(&mut world, "show_characters 0");
    let html = served_any_html(&mut gm).expect("charlist.htm");
    assert!(html.contains("admin_character_info P7002"), "{html}");
}

/// `//partyinfo` on a partyless player says so.
#[test]
fn partyinfo_reports_a_partyless_player() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    aim(&mut world, PL);
    drain(&mut gm);
    gm_cmd(&mut world, "partyinfo");
    assert_eq!(texts(&drain(&mut gm)), vec!["P7002 is not in a party."]);
}

// --- AdminAdmin ----------------------------------------------------------------

/// **J, fixed:** `//diet off` turns diet off (Java's second `nextToken` threw
/// and toggled it on).
#[test]
fn diet_off_turns_it_off() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "diet off");
    let diet = |w: &World| w.admin_flags(GM).diet;
    assert!(!diet(&world));
    assert!(texts(&drain(&mut gm)).contains(&"Diet mode off.".to_string()));
    gm_cmd(&mut world, "diet");
    assert!(diet(&world), "bare toggles");
}

/// `//tradeoff` with no argument toggles; another word changes nothing.
#[test]
fn tradeoff_toggles_bare_and_ignores_other_words() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd(&mut world, "tradeoff");
    assert!(player(&world, GM).trade_refusal);
    assert!(texts(&drain(&mut gm)).contains(&"Trade refusal enabled.".to_string()));
    gm_cmd(&mut world, "tradeoff maybe");
    assert!(player(&world, GM).trade_refusal);
    commons::assert_empty!(texts(&drain(&mut gm)));
}

// --- AdminPunishment -----------------------------------------------------------

/// `//jail <name>` re-enters `punishment_add` with Java's reason and reply;
/// `//unjail` lifts it.
#[test]
fn jail_shortcut_goes_through_punishment_add() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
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
    let (mut world, _db, _gm, _pl) = gm_and_player();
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
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    let list_type = world.cfg.server.server_list_type;
    gm_cmd(&mut world, "server_list_age 18");
    assert_eq!(world.cfg.server.server_list_age, 18);
    assert_eq!(world.cfg.server.server_list_type, list_type);
    assert!(texts(&drain(&mut gm)).contains(&"Server Age changed to 18".to_string()));
}

/// **J, fixed:** `//force_peti` submits the text after the command (Java's
/// `substring(15)` kept "i "). `submitPetition` makes no pending test: a
/// second forced petition opens.
#[test]
fn force_peti_submits_the_text_after_the_command() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    aim(&mut world, PL);
    for text in ["need help", "again"] {
        gm_cmd(&mut world, &format!("force_peti {text}"));
    }
    let mut filed: Vec<_> = world
        .petitions
        .pending
        .values()
        .map(|p| (p.content.as_str(), p.petitioner, p.responder))
        .collect();
    filed.sort_unstable();
    // `submitPetition` makes no pending test, so the second is filed as well;
    // the GM is busy with the first.
    assert_eq!(filed, [("again", PL, None), ("need help", PL, Some(GM))]);
}

/// Accepting a petition that already has a responder but is not in process
/// is "not under consultation" (Java's order), not "being processed".
#[test]
fn accept_petition_with_a_responder_is_not_under_consultation() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    let ptype = data::model::petition::PetitionType::from_wire(1).unwrap();
    let id = world
        .petitions
        .submit(None, PL, "P7002".into(), "x".into(), ptype);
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
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    let at = *world.position(GM);
    add_test_npc(&mut world, 900_001, 47_001, "Monster", 10, at.x, at.y, at.z);
    aim(&mut world, 900_001);
    drain(&mut gm);
    gm_cmd(&mut world, "targetsay hello  there");
    let pkts = drain(&mut gm);
    let say = packet_of(&pkts, server_packets::opcodes::SAY2);
    let (oid, chat, _name, text, _) = parse_creature_say(say);
    assert_eq!((oid, chat), (900_001, 22));
    assert_eq!(text, "hello  there");
}

/// `//msgx` needs at least one parameter.
#[test]
fn msgx_needs_a_parameter() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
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
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    gm_cmd_confirmed(&mut world, "kick_menu Nobody");
    assert!(
        texts(&drain(&mut gm)).contains(&"Player Nobody was not found in the game.".to_string())
    );
}

// --- AdminSkill / speeds -------------------------------------------------------

/// `//setskill` is `addSkill(skill)` without a store: the save writes no row
/// for a new skill, and the earlier level for a raised one.
#[test]
fn setskill_is_session_only() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    stub_skill(&mut world, 90_001, 1);
    stub_skill(&mut world, 90_002, 3);
    world.comp_mut::<SkillBook>(GM).0.insert(90_002, 1);
    gm_cmd(&mut world, "setskill 90001 1");
    gm_cmd(&mut world, "setskill 90002 3");
    let book = &world.comp::<SkillBook>(GM).0;
    assert_eq!(book.get(&90_001), Some(&1));
    assert_eq!(book.get(&90_002), Some(&3));
    let saved = crate::game_loop::net::build_save_data(&world, GM)
        .unwrap()
        .skills;
    assert!(!saved.iter().any(|&(id, ..)| id == 90_001), "no row");
    assert!(
        saved.iter().any(|&(id, lvl, _)| id == 90_002 && lvl == 1),
        "the stored level stays: {saved:?}"
    );
}

/// `//setclass` removes every skill and re-runs `rewardSkills`: a skill the
/// new class does not grant is gone.
#[test]
fn setclass_clears_the_learned_skills() {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let mut chr = dummy_char(GM, "Setter");
    chr.access_level = 100;
    let bundle = Player::from_char(&world.data, &chr);
    let _rx = ingame_bundle(&mut world, 1, vec![], bundle);
    set_level_race_class(&mut world, GM, 20, 0, 0);
    world.comp_mut::<SkillBook>(GM).0.insert(90_003, 1);
    aim(&mut world, GM);
    gm_cmd_confirmed(&mut world, "setclass 1");
    assert_eq!(player(&world, GM).class_id, 1);
    assert!(!world.comp::<SkillBook>(GM).0.contains_key(&90_003));
}

/// A fixed value skips the finalizer's `validateValue`: a player's run speed
/// fixed above `MaxRunSpeed` stays there.
#[test]
fn a_fixed_speed_is_not_clamped() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    let cap = world.cfg.character.max_run_speed;
    aim(&mut world, PL);
    gm_cmd(&mut world, &format!("setparam runSpd {}", cap + 200.0));
    assert_eq!(world.comp::<Speeds>(PL).run_spd, cap + 200.0);
}

/// `//gmspeed N` fixes every speed stat at the template base x N, on a player
/// or an NPC; a later recompute (a buff landing) keeps it, and 0 lifts it.
#[test]
fn gmspeed_fixes_the_template_speed() {
    const MOB: i32 = 90_601;
    let (mut world, _db, _gm, _pl) = gm_and_player();
    aim(&mut world, PL);
    let base = world.comp::<Speeds>(PL).base_walk_spd;
    gm_cmd(&mut world, "gmspeed 2");
    let mods = world.comp::<StatModifiers>(PL);
    assert_eq!(mods.fixed.get(&Stat::WalkSpeed), Some(&(base * 2.0)));
    assert_eq!(world.comp::<Speeds>(PL).walk_spd, base * 2.0);
    gm_cmd(&mut world, "gmspeed 0");
    assert!(world.comp::<StatModifiers>(PL).fixed.is_empty());

    register_npc_vitals(&mut world, MOB, "Monster", 1, 100.0, 50.0);
    let npc =
        crate::game_loop::npc::spawn::spawn_npc_at(&mut world, MOB, 1200, 1000, 0, 0).unwrap();
    let base = world.data.npc_data.get(MOB).unwrap().base_run_spd;
    let run = |world: &World| world.comp::<Speeds>(npc).run_spd;
    aim(&mut world, npc);
    gm_cmd(&mut world, "gmspeed 3");
    assert_eq!(run(&world), base * 3.0);
    recompute_npc_buffed_stats(&mut world, npc);
    assert_eq!(run(&world), base * 3.0, "the recompute keeps it");
    gm_cmd(&mut world, "gmspeed 0");
    assert_eq!(run(&world), base);
}

// --- What a snooper hears ------------------------------------------------------

/// `CreatureSay.runImpl` mirrors an announcement to whoever snoops a
/// receiver.
#[test]
fn an_announcement_reaches_the_snooper() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.player_mut(PL).snoop_listeners = vec![GM];
    world.player_mut(GM).snooped = vec![PL];
    gm_cmd(&mut world, "announce hello");
    let out = drain(&mut gm);
    let snoops: Vec<&Vec<u8>> = out
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SNOOP)
        .collect();
    assert_eq!(snoops.len(), 1, "one Snoop, for the snooped player");
    let mut r = commons::network::PacketReader::new(&snoops[0][1..]);
    assert_eq!(r.read_i32(), Some(PL));
    let says = out
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .count();
    assert_eq!(says, 2, "the GM's own line and the mirrored copy");
}

/// An NPC's `CreatureSay` line (Kratei's Cube, `PolymorphingOnAttack`, …) is
/// a `SAY2` with the NPC's name, the `NpcString` and its parameters, and a
/// snooped receiver mirrors it.
#[test]
fn an_npc_creature_say_reaches_the_snooper() {
    const NPC: i32 = 870_100;
    let (mut world, _db, mut gm, mut pl) = gm_and_player();
    add_test_npc(&mut world, NPC, 90_601, "Folk", 1, 1200, 1000, 0);
    world.player_mut(PL).snoop_listeners = vec![GM];
    world.player_mut(GM).snooped = vec![PL];
    crate::game_loop::npc::say::npc_creature_say(
        &world,
        NPC,
        ChatType::NpcShout,
        1_800_208,
        &["57"],
    );
    let said: Vec<Vec<u8>> = drain(&mut pl)
        .into_iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .collect();
    assert_eq!(said.len(), 1);
    let mut r = commons::network::PacketReader::new(&said[0][1..]);
    assert_eq!(r.read_i32(), Some(NPC));
    assert_eq!(r.read_i32(), Some(23), "NPC_SHOUT");
    let name = crate::game_loop::npc::npc_name_or_empty(&world, NPC);
    assert_eq!(r.read_string().as_deref(), Some(name.as_str()));
    assert_eq!(r.read_i32(), Some(1_800_208));
    assert_eq!(r.read_string().as_deref(), Some("57"));

    let out = drain(&mut gm);
    let snoops = out
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SNOOP)
        .count();
    assert_eq!(snoops, 1, "mirrored for the snooped player");
}

// --- IP bans, the AI cell ------------------------------------------------------

/// A gameserver host may not be banned by IP.
#[test]
fn punishment_add_refuses_the_gameservers_address() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    world.cfg.game_server_hosts = vec!["10.1.2.3".into()];
    gm_cmd_confirmed(&mut world, "punishment_add 10.1.2.3 IP BAN 0 because");
    let out = texts(&drain(&mut gm));
    assert!(
        out.iter()
            .any(|t| t == "You cannot ban your gameserver's address!"),
        "{out:?}"
    );
}

/// `//character_info` on the GM's target, the `AI:` cell of `charinfo.htm`.
fn charinfo_ai(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> String {
    gm_cmd(world, "character_info");
    let info = drain(rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("charinfo html");
    let at = info.find("AI: ").expect("the AI cell") + 4;
    info[at..]
        .split(|c: char| !c.is_ascii_alphabetic() && c != '_')
        .next()
        .unwrap()
        .to_string()
}

/// A player's AI is never `ACTIVE` in Java: it starts `IDLE` and
/// `PlayerAI.onIntentionActive` is `setIntention(IDLE)`. A standing player
/// doing nothing reads `IDLE`, a seated one `REST`, and standing up goes
/// back to `IDLE`.
#[test]
fn charinfo_shows_an_idle_player_as_idle() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    aim(&mut world, PL);

    assert_eq!(charinfo_ai(&mut world, &mut gm), "IDLE");

    world.player_mut(PL).sitting = true;
    assert_eq!(charinfo_ai(&mut world, &mut gm), "REST");

    world.player_mut(PL).sitting = false;
    assert_eq!(charinfo_ai(&mut world, &mut gm), "IDLE");
}

/// A message id the packet cannot carry is the usage line, not another
/// message.
#[test]
fn msg_refuses_an_id_that_does_not_fit() {
    let (mut world, _db, mut gm, _pl) = gm_and_player();
    for (line, usage) in [
        ("msg 65537", "Command format: //msg "),
        ("msgx 65537 str:'hi'", "Command format: //msgx "),
    ] {
        let lines = gm_answer(&mut world, &mut gm, line);
        assert!(lines[0].starts_with(usage), "//{line}: {lines:?}");
    }
}

/// The largest numbers stop at the limits instead of turning over.
#[test]
fn extreme_points_and_exp_stop_at_the_limits() {
    let (mut world, _db, _gm, _pl) = gm_and_player();
    aim(&mut world, PL);
    world.player_mut(PL).pccafe_points = 100;
    gm_cmd(&mut world, "pccafepoints decrease -2147483648");
    let most = world.cfg.premium.pc_cafe_max_points;
    assert_eq!(player(&world, PL).pccafe_points, most);

    // One level to gain: exp stops one short of the next.
    world.data.experience = data::ExperienceData::from_table(vec![0, 0, 5000, 10_000], 2).into();
    world.player_mut(PL).exp = 1;
    gm_cmd(&mut world, &format!("add_exp_sp {} 0", i64::MAX));
    assert_eq!(player(&world, PL).exp, 4999);
}
