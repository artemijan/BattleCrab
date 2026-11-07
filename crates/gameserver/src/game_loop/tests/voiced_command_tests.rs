//! The voiced commands of `MasterHandler` against Essence: the registry and
//! its config gates, `ExperienceGain` and its hold on exp gain, `ChatAdmin`,
//! and the `FindPvP` bypass.

use super::*;
use crate::enums::ChatType;
use crate::game_loop::combat::{find_pvp, pvp};
use crate::game_loop::moderation::punishment;
use crate::game_loop::social::chat;
use crate::model::Player;
use crate::model::components::stats::Vitals;
use crate::network::server_packets::sm_ids;

fn say(world: &mut World, client_id: u32, text: &str) {
    chat::handle_say2(
        world,
        client_id,
        &say2_body(text, ChatType::General.client_id(), None),
    );
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

fn heard(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .map(|p| parse_creature_say(p).3)
        .collect()
}

fn player(world: &World, oid: i32) -> &Player {
    world.objects.get_component::<Player>(&oid).unwrap()
}

fn player_mut(world: &mut World, oid: i32) -> &mut Player {
    world.objects.get_component_mut::<Player>(&oid).unwrap()
}

/// A command whose handler is not registered is said aloud; one that is
/// registered is swallowed even when the handler does nothing with it.
#[test]
fn the_registry_follows_the_config_gates() {
    let (mut world, ..) = test_world();
    world.cfg.custom_misc.online_command = true;
    world.cfg.custom_npc.chat_admin = false;
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, 3002, 100, 0, 0);
    drain(&mut a);
    drain(&mut b);

    say(&mut world, 1, ".banchat P3002");
    assert_eq!(heard(&drain(&mut b)), vec![".banchat P3002".to_string()]);

    // `.online ` keeps its space, finds `Online`, and its exact match fails.
    say(&mut world, 1, ".online ");
    assert!(heard(&drain(&mut b)).is_empty());
    assert!(texts(&drain(&mut a)).is_empty());
}

/// `.expoff` stops exp but not SP, says so once, and `.expon` undoes it. A dead
/// player still gains.
#[test]
fn expoff_holds_the_exp_and_lets_the_sp_through() {
    let (mut world, ..) = test_world();
    world.data.experience =
        crate::data::ExperienceData::from_table(vec![0, 0, 1_000_000, 2_000_000, 3_000_000], 3);
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut a);
    let exp0 = player(&world, 3001).exp;
    let sp0 = player(&world, 3001).sp;

    say(&mut world, 1, ".expoff");
    assert_eq!(texts(&drain(&mut a)), vec!["Experience gain is disabled."]);
    say(&mut world, 1, ".expoff");
    assert!(texts(&drain(&mut a)).is_empty(), "already off: silent");
    assert!(chat::exp_gain_off(&world, 3001));

    crate::game_loop::death::add_exp_and_sp(&mut world, 3001, 100.0, 10.0, false);
    assert_eq!(player(&world, 3001).exp, exp0);
    assert_eq!(player(&world, 3001).sp, sp0 + 10);
    let out = drain(&mut a);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_ACQUIRED_S1_SP));
    assert!(!has_sm(
        &out,
        sm_ids::YOU_HAVE_ACQUIRED_S1_XP_BONUS_S2_AND_S3_SP_BONUS_S4
    ));

    // Dead, the listener lets it through.
    world
        .objects
        .get_component_mut::<Vitals>(&3001)
        .unwrap()
        .dead = true;
    assert!(crate::game_loop::death::add_exp(&mut world, 3001, 5));
    assert_eq!(player(&world, 3001).exp, exp0 + 5);
    world
        .objects
        .get_component_mut::<Vitals>(&3001)
        .unwrap()
        .dead = false;

    say(&mut world, 1, ".expon");
    assert_eq!(texts(&drain(&mut a)), vec!["Experience gain is enabled."]);
    crate::game_loop::death::add_exp_and_sp(&mut world, 3001, 100.0, 10.0, false);
    assert_eq!(player(&world, 3001).exp, exp0 + 105);
    assert!(has_sm(
        &drain(&mut a),
        sm_ids::YOU_HAVE_ACQUIRED_S1_XP_BONUS_S2_AND_S3_SP_BONUS_S4
    ));
}

/// An access level without `gainExp` gets neither exp nor SP, and no message.
#[test]
fn an_access_level_without_gain_exp_gains_nothing() {
    let (mut world, ..) = admin_world();
    let mut a = ingame_player_access(&mut world, 1, 3001, 20);
    drain(&mut a);
    let (exp0, sp0) = (player(&world, 3001).exp, player(&world, 3001).sp);
    crate::game_loop::death::add_exp_and_sp(&mut world, 3001, 100.0, 10.0, false);
    assert_eq!(
        (player(&world, 3001).exp, player(&world, 3001).sp),
        (exp0, sp0)
    );
    assert!(!has_opcode(
        &drain(&mut a),
        server_packets::opcodes::SYSTEM_MESSAGE
    ));
}

/// `.banchat` with no name prints the usage, bans for the minutes given, and
/// refuses a second ban; `.unbanchat` lifts it.
#[test]
fn banchat_bans_and_unbanchat_lifts() {
    let (mut world, ..) = admin_world();
    world.cfg.custom_npc.chat_admin = true;
    let mut gm = ingame_player_access(&mut world, 1, 3001, 100);
    let mut b = ingame_player(&mut world, 2, 3002, 100, 0, 0);
    world.char_ids_by_name.insert("p3002".into(), 3002);
    world.char_ids_by_name.insert("gone".into(), 3999);
    drain(&mut gm);
    drain(&mut b);

    say(&mut world, 1, ".banchat");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Usage: .banchat name [minutes]"]
    );

    say(&mut world, 1, ".banchat Nobody 5");
    assert_eq!(texts(&drain(&mut gm)), vec!["Player not found!"]);
    say(&mut world, 1, ".banchat Gone 5");
    assert_eq!(texts(&drain(&mut gm)), vec!["Player not online!"]);

    say(&mut world, 1, ".banchat P3002 5");
    assert_eq!(
        texts(&drain(&mut gm)),
        vec!["Player P3002 chat banned for 5 minutes."]
    );
    // `ChatBanHandler.onStart`'s own line, then the voiced command's.
    assert_eq!(
        texts(&drain(&mut b)),
        vec![
            "You've been chat banned for 5 minutes.",
            "Chat banned by moderator P3001"
        ]
    );
    assert!(punishment::is_chat_banned(&world, 3002));

    say(&mut world, 1, ".banchat P3002 5");
    assert_eq!(texts(&drain(&mut gm)), vec!["Player is already punished!"]);

    say(&mut world, 1, ".unbanchat P3002");
    assert_eq!(texts(&drain(&mut gm)), vec!["Player P3002 chat unbanned."]);
    assert!(!punishment::is_chat_banned(&world, 3002));
    say(&mut world, 1, ".unbanchat P3002");
    assert_eq!(texts(&drain(&mut gm)), vec!["Player is not chat banned!"]);
}

const NPC: i32 = 900_001;

/// `FindPvP` with nobody flagged whispers the NPC's apology; with someone
/// flagged it moves the player next to them and flags the player.
#[test]
fn find_pvp_goes_to_the_flagged_player() {
    let (mut world, ..) = test_world();
    world.cfg.custom_misc.find_pvp = true;
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 60_000, 60_000, 0);
    add_test_npc(&mut world, NPC, 30001, "Folk", 1, 50, 0, 0);
    drain(&mut a);

    find_pvp::handle_bypass(&mut world, 1, 3001, NPC);
    assert_eq!(
        heard(&drain(&mut a)),
        vec!["Sorry, I can't find anyone in flag status right now.".to_string()]
    );

    pvp::start_pvp_flag(&mut world, 3002, 100);
    find_pvp::handle_bypass(&mut world, 1, 3001, NPC);
    let pos = *world
        .objects
        .get_component::<crate::model::components::space::Position>(&3001)
        .unwrap();
    assert!(
        (pos.x - 60_000).abs() <= 150 && (pos.y - 60_000).abs() <= 150,
        "{pos:?}"
    );
    assert_eq!(pvp::flag_of(&world, 3001), 1);
}

/// A clicker whose clan already makes up the biggest group (above two) near the
/// spot is refused.
#[test]
fn find_pvp_refuses_an_outnumbering_clan() {
    let (mut world, ..) = test_world();
    world.cfg.custom_misc.find_pvp = true;
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 60_000, 60_000, 0);
    let _c = ingame_player(&mut world, 3, 3003, 60_100, 60_000, 0);
    let _d = ingame_player(&mut world, 4, 3004, 60_000, 60_100, 0);
    add_test_npc(&mut world, NPC, 30001, "Folk", 1, 50, 0, 0);
    for oid in [3001, 3003, 3004] {
        player_mut(&mut world, oid).clan_id = 77;
    }
    pvp::start_pvp_flag(&mut world, 3002, 100);
    drain(&mut a);

    find_pvp::handle_bypass(&mut world, 1, 3001, NPC);
    assert_eq!(
        heard(&drain(&mut a)),
        vec![
            "Sorry, your clan/ally is outnumbering the place already so you can't move there."
                .to_string()
        ]
    );
    assert_eq!(pvp::flag_of(&world, 3001), 0);
}

/// `.changepassword`: the form without params, Java's refusals, then the
/// request to the login server; its response comes back as a message.
#[test]
fn changepassword_validates_then_asks_the_login_server() {
    use crate::loginlink::{LoginLinkCommand, LoginLinkEvent};
    let (mut world, _db, _dbrx, mut link) = test_world();
    world.cfg.custom_misc.allow_change_password = true;
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    while link.try_recv().is_ok() {}
    drain(&mut a);

    say(&mut world, 1, ".changepassword");
    assert!(
        drain(&mut a)
            .iter()
            .filter_map(|p| decode_npc_html(p))
            .any(|h| h.contains("voice .changepassword $oldpass $newpass $repeatnewpass"))
    );

    for (line, text) in [
        (
            ".changepassword old new",
            "Invalid password data! You have to fill all boxes.",
        ),
        (
            ".changepassword old abc abd",
            "The new password doesn't match with the repeated one!",
        ),
        (
            ".changepassword old ab ab",
            "The new password is shorter than 3 chars! Please try with a longer one.",
        ),
    ] {
        say(&mut world, 1, line);
        assert_eq!(texts(&drain(&mut a)), vec![text], "{line}");
    }
    assert!(link.try_recv().is_err(), "nothing sent yet");

    say(&mut world, 1, ".changepassword old secret secret");
    match link.try_recv() {
        Ok(LoginLinkCommand::ChangePassword {
            account,
            character,
            old_pass,
            new_pass,
        }) => {
            assert_eq!(account, player(&world, 3001).account);
            assert_eq!(character, "P3001");
            assert_eq!((old_pass.as_str(), new_pass.as_str()), ("old", "secret"));
        }
        _ => panic!("no ChangePassword"),
    }

    crate::game_loop::net::handle_login_link_event(
        &mut world,
        LoginLinkEvent::ChangePasswordResponse {
            character: "p3001".into(),
            message: "You have successfully changed your password!".into(),
        },
    );
    assert_eq!(
        texts(&drain(&mut a)),
        vec!["You have successfully changed your password!"]
    );
}
