//! The moderation handlers against Java: `AdminKick`, `AdminDisconnect`,
//! `AdminGmChat`, `AdminChangeAccessLevel`, `AdminGm`, `AdminTarget`,
//! `AdminPunishment`, `AdminMenu`'s kick button.

use super::*;
use crate::db::DbCommand;
use crate::model::components::combat::TargetRef;
use crate::model::punishment::{PunishmentAffect, PunishmentType};

/// A GM command and the answer to its confirmation, when it has one.
fn gm(world: &mut World, cmd: &str) {
    on_packet(world, 1, build_admin(cmd));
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

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

/// A GM (client 1, `P7601`) and a player (client 2, `P7602`).
fn setup() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
    db::CmdRx,
) {
    let (mut world, _tx, mut db_rx, _link) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7601, 100);
    let mut user = ingame_player_access(&mut world, 2, 7602, 0);
    for (name, oid) in [("p7601", 7601), ("p7602", 7602)] {
        world.char_ids_by_name.insert(name.to_string(), oid);
    }
    drain(&mut gm_rx);
    drain(&mut user);
    drain_db(&mut db_rx);
    (world, gm_rx, user, db_rx)
}

/// `//kick <name>` kicks and says so; an unknown name says nothing.
/// `//kick_non_gm` counts every non-GM it kicks, and `//kick_menu` answers in
/// a plain message and puts the character menu up.
#[test]
fn kick_and_kick_non_gm() {
    let (mut world, mut gm_rx, _user, _db) = setup();
    gm(&mut world, "kick Nobody");
    assert!(texts(&drain(&mut gm_rx)).is_empty());

    gm(&mut world, "kick P7602");
    assert!(world.clients.get(&2).is_none());
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["You kicked P7602 from the game."]
    );

    let _u3 = ingame_player_access(&mut world, 3, 7603, 0);
    let _u4 = ingame_player_access(&mut world, 4, 7604, 0);
    gm(&mut world, "kick_non_gm");
    assert!(world.clients.get(&3).is_none() && world.clients.get(&4).is_none());
    assert!(world.clients.get(&1).is_some(), "the GM stays");
    assert_eq!(texts(&drain(&mut gm_rx)), ["Kicked 2 players."]);

    gm(&mut world, "kick_menu Nobody");
    let pkts = drain(&mut gm_rx);
    assert_eq!(texts(&pkts), ["Player Nobody was not found in the game."]);
    assert!(last_admin_html(&pkts).is_some_and(|h| h.contains("Character")));
}

/// `//character_disconnect` refuses the GM's own character, disconnects a
/// targeted player, and does nothing without a player target or with an
/// argument.
#[test]
fn character_disconnect_needs_another_player_targeted() {
    let (mut world, mut gm_rx, _user, _db) = setup();
    gm(&mut world, "character_disconnect");
    assert!(texts(&drain(&mut gm_rx)).is_empty());

    world.objects.add_components(&7601, TargetRef(Some(7601)));
    gm(&mut world, "character_disconnect");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["You cannot logout your own character."]
    );

    world.objects.add_components(&7601, TargetRef(Some(7602)));
    gm(&mut world, "character_disconnect x");
    assert!(
        world.clients.get(&2).is_some(),
        "only the bare command runs"
    );
    gm(&mut world, "character_disconnect");
    assert!(world.clients.get(&2).is_none());
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Character P7602 disconnected from server."]
    );
}

/// `//gmchat <text>` reaches GMs only, text as typed; a bare `//gmchat` sends
/// nothing; `//gmchat_menu <text>` sends past its own prefix and puts the
/// menu up.
#[test]
fn gmchat_sends_the_raw_text_to_gms() {
    let (mut world, mut gm_rx, mut user, _db) = setup();
    let says = |pkts: &[Vec<u8>]| -> Vec<(i32, String)> {
        pkts.iter()
            .filter(|p| p[0] == server_packets::opcodes::SAY2)
            .map(|p| {
                let (_, kind, _, text, _) = parse_creature_say(p);
                (kind, text)
            })
            .collect()
    };
    let alliance = crate::enums::ChatType::Alliance.client_id();
    gm(&mut world, "gmchat  hi there");
    assert_eq!(
        says(&drain(&mut gm_rx)),
        [(alliance, " hi there".to_string())]
    );
    assert!(says(&drain(&mut user)).is_empty());

    gm(&mut world, "gmchat");
    assert!(says(&drain(&mut gm_rx)).is_empty());

    gm(&mut world, "gmchat_menu yo");
    let pkts = drain(&mut gm_rx);
    assert_eq!(says(&pkts), [(alliance, "yo".to_string())]);
    assert!(last_admin_html(&pkts).is_some());
}

/// `//changelvl`: the targeted form needs a player target; an undefined
/// level is refused; both sides are told; a negative level bans and
/// disconnects; the named form reaches an offline character in the database.
#[test]
fn changelvl_follows_java() {
    let (mut world, mut gm_rx, mut user, mut db_rx) = setup();
    gm(&mut world, "changelvl 30");
    assert!(has_system_message(
        &drain(&mut gm_rx),
        server_packets::sm_ids::INVALID_TARGET
    ));
    gm(&mut world, "changelvl abc");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Usage: //changelvl <target_new_level> | <player_name> <new_level>"]
    );
    // The three-part form parses outside Java's `try`.
    gm(&mut world, "changelvl Someone abc");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        [
            "Exception during execution of  'admin_changelvl Someone abc': java.lang.NumberFormatException: For input string: \"abc\""
        ]
    );

    world.objects.add_components(&7601, TargetRef(Some(7602)));
    gm(&mut world, "changelvl 999");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["You are trying to set unexisting access level: 999 please try again with a valid one!"]
    );
    gm(&mut world, "changelvl 30");
    assert_eq!(
        texts(&drain(&mut user)),
        ["Your access level has been changed to General GM (30)."]
    );
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["P7602's access level has been changed to General GM (30)."]
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&7602)
            .unwrap()
            .access_level,
        30
    );
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        DbCommand::SetAccessLevel {
            char_id: 7602,
            level: 30
        }
    )));

    // A doubled space is an empty name part: the three-part form, by name.
    gm(&mut world, "changelvl  30");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Character not found or access level unaltered."]
    );

    world.char_ids_by_name.insert("ghost".to_string(), 9001);
    gm(&mut world, "changelvl Ghost 0");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Character's access level is now set to 0"]
    );
    gm(&mut world, "changelvl Nobody 0");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Character not found or access level unaltered."]
    );

    drain_db(&mut db_rx);
    gm(&mut world, "changelvl P7602 -1");
    assert_eq!(
        texts(&drain(&mut user)),
        ["Your character has been banned. Bye."]
    );
    assert!(world.clients.get(&2).is_none());
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        DbCommand::SetAccessLevel {
            char_id: 7602,
            level: -1
        }
    )));
}

/// `//gm` drops the GM to level 0 without the database; `//target <name>`
/// selects the player, or says why not.
#[test]
fn gm_and_target() {
    let (mut world, mut gm_rx, _user, mut db_rx) = setup();
    gm(&mut world, "target");
    assert_eq!(texts(&drain(&mut gm_rx)), ["Please specify correct name."]);
    gm(&mut world, "target Nobody");
    assert_eq!(texts(&drain(&mut gm_rx)), ["Player Nobody not found"]);
    gm(&mut world, "target P7602");
    assert_eq!(
        crate::game_loop::combat::target::current(&world, 7601),
        Some(7602)
    );

    drain(&mut gm_rx);
    gm(&mut world, "gm");
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&7601)
            .unwrap()
            .access_level,
        0
    );
    assert_eq!(texts(&drain(&mut gm_rx)).len(), 1);
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, DbCommand::SetAccessLevel { .. }))
    );
}

/// `//snoop` without a target asks for one; the GM may snoop themselves, and
/// nothing is said.
#[test]
fn snoop_takes_any_player_target() {
    let (mut world, mut gm_rx, _user, _db) = setup();
    gm(&mut world, "snoop");
    assert!(has_system_message(
        &drain(&mut gm_rx),
        server_packets::sm_ids::SELECT_TARGET
    ));
    world.objects.add_components(&7601, TargetRef(Some(7601)));
    gm(&mut world, "snoop");
    assert!(texts(&drain(&mut gm_rx)).is_empty());
    let p = world.objects.get_component::<Player>(&7601).unwrap();
    assert_eq!(
        (p.snoop_listeners.clone(), p.snooped.clone()),
        (vec![7601], vec![7601])
    );
}

/// `//ban_char <name>`: a permanent CHARACTER/BAN, the character's access
/// level to `-1` in the database, the player out, the line and the info page.
/// `//unban_char` puts the level back to `0`. An unknown name is
/// `S1_DOES_NOT_EXIST`.
#[test]
fn ban_char_goes_through_punishment_add() {
    let (mut world, mut gm_rx, _user, mut db_rx) = setup();
    gm(&mut world, "ban_char P7602 ignored");
    assert!(world.clients.get(&2).is_none());
    let p = world
        .punishments
        .get("7602", PunishmentAffect::Character, PunishmentType::Ban)
        .unwrap();
    assert_eq!((p.expiration, p.reason.as_str()), (0, "Banned by admin"));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        DbCommand::SetAccessLevel {
            char_id: 7602,
            level: -1
        }
    )));
    let pkts = drain(&mut gm_rx);
    assert_eq!(
        texts(&pkts),
        ["Punishment BAN have been applied to: CHARACTER P7602!"]
    );
    let html = last_admin_html(&pkts).unwrap();
    assert!(html.contains("never") && html.contains("admin_punishment_remove P7602 CHARACTER BAN"));

    gm(&mut world, "unban_char P7602");
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        DbCommand::SetAccessLevel {
            char_id: 7602,
            level: 0
        }
    )));
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Punishment BAN have been stopped to: CHARACTER P7602!"]
    );

    gm(&mut world, "ban_char Nobody");
    assert!(has_system_message(
        &drain(&mut gm_rx),
        server_packets::sm_ids::S1_DOES_NOT_EXIST
    ));
}

/// `//punishment_add`'s checks: all five fields, digits or `-1` for the
/// expiration, no loopback IP; `-1` is stored as is and never ends.
/// `//ban_hwid` keys on the raw HWID.
#[test]
fn punishment_add_checks_its_fields() {
    let (mut world, mut gm_rx, _user, _db) = setup();
    gm(&mut world, "punishment_add bob ACCOUNT BAN 0");
    assert_eq!(texts(&drain(&mut gm_rx)), ["Please fill all the fields!"]);
    gm(&mut world, "punishment_add bob ACCOUNT BAN 5m x");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Incorrect value specified for expiration time!"]
    );
    gm(&mut world, "punishment_add bob ACCOUNT KICK 0 x");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        ["Incorrect value specified for affect/punishment type!"]
    );
    gm(&mut world, "punishment_add 127.0.0.1 IP BAN 0 x");
    assert_eq!(
        texts(&drain(&mut gm_rx)),
        [
            "You've entered an incorrect IP address!",
            "You cannot ban any local address!"
        ]
    );
    gm(
        &mut world,
        "punishment_add P7602 character party_ban -1 a <b>",
    );
    let p = world
        .punishments
        .get(
            "7602",
            PunishmentAffect::Character,
            PunishmentType::PartyBan,
        )
        .unwrap();
    assert_eq!((p.expiration, p.reason.as_str()), (-1, "a &lt;b&gt;"));
    gm(
        &mut world,
        "punishment_add P7602 CHARACTER PARTY_BAN 0 again",
    );
    let lines = texts(&drain(&mut gm_rx));
    assert_eq!(
        lines.last().map(String::as_str),
        Some("Target is already affected by that punishment.")
    );

    gm(&mut world, "ban_hwid AA:BB");
    assert!(
        world
            .punishments
            .has_punishment("AA:BB", PunishmentAffect::Hwid, PunishmentType::Ban)
    );
    gm(&mut world, "punishment_remove AA:BB HWID JAIL");
    assert_eq!(
        texts(&drain(&mut gm_rx)).last().map(String::as_str),
        Some("Target is not affected by that punishment!")
    );
}
