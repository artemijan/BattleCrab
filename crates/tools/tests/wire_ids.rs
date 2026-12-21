//! The numbers the client and the server must agree on, checked against
//! Java's own tables: packet opcodes and system-message ids.
//!
//! Both are hand-kept constants in the game server, and a wrong one is silent:
//! the packet still goes out, and the client shows another message or reads
//! another packet. `sm_ids` had two such ids left over from the Interlude
//! table (636 and 1142) when this test was written.
//!
//! The opcode tables under `tests/data` are snapshots of Java's enums at the
//! parity revision, so the test needs no Java checkout and cannot skip.
//! System messages are checked against `commons::system_messages::generated`,
//! which matches Java's `SystemMessageId` name for name.

use std::collections::BTreeMap;

const SERVER_OPCODES: &str = include_str!("../../gameserver/src/network/server_packets/opcodes.rs");
const CLIENT_OPCODES: &str = include_str!("../../gameserver/src/network/client_packets/opcodes.rs");
const CLIENT_EX_OPCODES: &str =
    include_str!("../../gameserver/src/network/client_packets/ex_opcodes.rs");
const SYSTEM_MESSAGES: &str =
    include_str!("../../gameserver/src/network/server_packets/system_message.rs");

/// `pub const NAME: <ty> = <int>;` lines of a source file, for the given
/// integer types.
fn rust_consts(source: &str, types: &[&str]) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    for line in source.lines() {
        let Some(rest) = line.trim().strip_prefix("pub const ") else {
            continue;
        };
        let Some((name, rest)) = rest.split_once(": ") else {
            continue;
        };
        let Some((ty, value)) = rest.split_once(" = ") else {
            continue;
        };
        if !types.contains(&ty) {
            continue;
        }
        let value = value.trim_end_matches(';').replace('_', "");
        let parsed = match value.strip_prefix("0x") {
            Some(hex) => i64::from_str_radix(hex, 16),
            None => value.parse(),
        };
        if let Ok(id) = parsed {
            out.push((name.to_string(), id));
        }
    }
    out
}

/// A `NAME 0xID` snapshot under `tests/data`.
fn java_table(text: &str) -> BTreeMap<&str, i64> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let (name, id) = l.split_once(' ').expect("NAME 0xID");
            let id = i64::from_str_radix(id.trim_start_matches("0x"), 16).expect("hex id");
            (name, id)
        })
        .collect()
}

/// Every Rust constant is Java's constant of the same name, or of the name
/// `renamed` gives for it, and carries Java's id.
fn assert_matches_java(
    what: &str,
    rust: &[(String, i64)],
    java: &BTreeMap<&str, i64>,
    renamed: &[(&str, &str)],
) {
    assert!(
        rust.len() > 100,
        "{what}: only {} constants parsed",
        rust.len()
    );
    let mut wrong = Vec::new();
    for (name, id) in rust {
        let java_name = renamed
            .iter()
            .find(|(ours, _)| ours == name)
            .map_or(name.as_str(), |(_, theirs)| theirs);
        match java.get(java_name) {
            Some(java_id) if java_id == id => {}
            Some(java_id) => wrong.push(format!("{name} is {id:#x}, Java's is {java_id:#x}")),
            None => wrong.push(format!(
                "{name} ({id:#x}) is not a Java name: rename it, or add it to the renamed list"
            )),
        }
    }
    assert!(wrong.is_empty(), "{what}:\n  {}", wrong.join("\n  "));
}

/// Server opcodes the port names differently from Java's `ServerPackets`.
const SERVER_RENAMED: &[(&str, &str)] = &[
    ("CHAR_SELECTED", "CHARACTER_SELECTED"),
    ("CHAR_CREATE_SUCCESS", "CHARACTER_CREATE_SUCCESS"),
    ("CHAR_CREATE_FAIL", "CHARACTER_CREATE_FAIL"),
    ("CHAR_DELETE_SUCCESS", "CHARACTER_DELETE_SUCCESS"),
    ("CHAR_DELETE_FAIL", "CHARACTER_DELETE_FAIL"),
    ("SEND_TRADE_REQUEST", "TRADE_REQUEST"),
    ("GM_HENNA_INFO", "GMHENNA_INFO"),
    ("SHOW_MINI_MAP", "SHOW_MINIMAP"),
    ("LIST_PARTY_WAITING", "LIST_PARTY_WATING"),
    // The 0xFE prefix byte of every extended packet.
    ("EX", "DUMMY3"),
];

/// Extended server opcodes the port names differently.
const SERVER_EX_RENAMED: &[(&str, &str)] = &[
    ("EX_SHOW_RECEIVED_POST", "EX_REPLY_RECEIVED_POST"),
    ("EX_SHOW_SENT_POST", "EX_REPLY_SENT_POST"),
    (
        "EX_MPCC_SHOW_PARTY_MEMBER_INFO",
        "EX_MPCCSHOW_PARTY_MEMBER_INFO",
    ),
    ("EX_MPCC_PARTY_INFO_UPDATE", "EX_MPCCPARTY_INFO_UPDATE"),
    ("EX_PLEDGE_POWER_GRADE_LIST", "PLEDGE_POWER_GRADE_LIST"),
    ("EX_PLEDGE_RECEIVE_POWER_INFO", "PLEDGE_RECEIVE_POWER_INFO"),
    (
        "EX_PLEDGE_RECEIVE_MEMBER_INFO",
        "PLEDGE_RECEIVE_MEMBER_INFO",
    ),
    ("EX_PLEDGE_RECEIVE_WAR_LIST", "PLEDGE_RECEIVE_WAR_LIST"),
    (
        "EX_PLEDGE_RECEIVE_SUB_PLEDGE_CREATED",
        "PLEDGE_RECEIVE_SUB_PLEDGE_CREATED",
    ),
    ("EX_PLEDGE_SKILL_LIST", "PLEDGE_SKILL_LIST"),
    ("EX_PLEDGE_SKILL_LIST_ADD", "PLEDGE_SKILL_LIST_ADD"),
    ("EX_SEND_UI_EVENT", "EX_SEND_UIEVENT"),
];

/// Client opcodes the port names differently from Java's `ClientPackets`.
const CLIENT_RENAMED: &[(&str, &str)] = &[(
    "REQUEST_REPLY_START_PLEDGE_WAR",
    "REQUEST_REPLY_START_PLEDGE",
)];

#[test]
fn server_opcodes_are_javas() {
    let java = java_table(include_str!("data/java_server_packets.txt"));
    let rust = rust_consts(SERVER_OPCODES, &["u8"]);
    assert_matches_java("server opcodes", &rust, &java, SERVER_RENAMED);
}

#[test]
fn extended_server_opcodes_are_javas() {
    let java = java_table(include_str!("data/java_ex_server_packets.txt"));
    let rust = rust_consts(SERVER_OPCODES, &["i16", "u16"]);
    assert_matches_java("extended server opcodes", &rust, &java, SERVER_EX_RENAMED);
}

#[test]
fn client_opcodes_are_javas() {
    let java = java_table(include_str!("data/java_client_packets.txt"));
    let rust = rust_consts(CLIENT_OPCODES, &["u8"]);
    assert_matches_java("client opcodes", &rust, &java, CLIENT_RENAMED);
}

#[test]
fn extended_client_opcodes_are_javas() {
    let java = java_table(include_str!("data/java_ex_client_packets.txt"));
    let rust = rust_consts(CLIENT_EX_OPCODES, &["u16"]);
    assert_matches_java("extended client opcodes", &rust, &java, CLIENT_EX_RENAMED);
}

/// Extended client opcodes the port names differently from Java's
/// `ExClientPackets`.
const CLIENT_EX_RENAMED: &[(&str, &str)] = &[
    ("REQUEST_PROCURE_CROP_LIST", "REQUEST_PROCEDURE_CROP_LIST"),
    ("REQUEST_DUEL_ANSWER_START", "REQUEST_DUAL_ANSWER_START"),
    ("REQUEST_ALL_AGIT_INFO", "REQUEST_ALL_AGIT_INGO"),
    ("REQUEST_EX_ESCAPE_SCENE", "REQUEST_SCENE_EX_ESCAPE_SCENE"),
    ("REQUEST_BUY_SELL_UI_CLOSE", "REQUEST_BUI_SELL_UI_CLOSE"),
];

/// `sm_ids` constants whose name is not one of Java's `SystemMessageId`
/// names, so only a person can say whether the id is the right message. Two
/// of them were wrong. The number may only go down: rename a constant to
/// Java's name and it is checked from then on.
const SM_NAMES_NOT_JAVAS: usize = 159;

#[test]
fn system_message_ids_are_javas() {
    let rust = rust_consts(SYSTEM_MESSAGES, &["i16"]);
    assert!(rust.len() > 1000, "only {} sm_ids parsed", rust.len());
    let mut wrong = Vec::new();
    let mut unknown = Vec::new();
    for (name, id) in &rust {
        match commons::system_messages::by_name(name) {
            Some(java) if i64::from(java.id) == *id => {}
            Some(java) => wrong.push(format!("{name} is {id}, Java's is {}", java.id)),
            None => {
                let at_id = i32::try_from(*id)
                    .ok()
                    .and_then(commons::system_messages::by_id)
                    .map_or("no message has this id", |m| m.name);
                unknown.push(format!("{id:5} {name}  (Java: {at_id})"));
            }
        }
    }
    assert!(wrong.is_empty(), "wrong ids:\n  {}", wrong.join("\n  "));
    assert!(
        unknown.len() <= SM_NAMES_NOT_JAVAS,
        "{} sm_ids names are not Java's (the limit is {SM_NAMES_NOT_JAVAS}). \
         Name a new constant as Java does:\n  {}",
        unknown.len(),
        unknown.join("\n  ")
    );
    assert_eq!(
        unknown.len(),
        SM_NAMES_NOT_JAVAS,
        "sm_ids names were brought in line with Java: lower SM_NAMES_NOT_JAVAS"
    );
}
