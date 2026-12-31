//! `NpcString` ids the game server sends, checked against Java's
//! `NpcStringId` table.
//!
//! The port has no `NpcString` table: each script names the ids it says as
//! `const NAME: i32 = id;` (or `BASE + n` off a story's first id), or passes a
//! literal. A wrong id is silent: the client shows another line. Little Wing
//! said `1000308` (`ADENA`) for `THE_STONE_THE_ELVEN_STONE_BROKE` (42048)
//! when this test was written.
//!
//! Like `wire_ids.rs`, the Java side is a snapshot under `tests/data` of the
//! enum at the parity revision, so the test needs no Java checkout and cannot
//! skip. The Rust side is the game server's source, read at test time: every
//! file under `crates/gameserver/src` but the test modules (`tests/`
//! directories, `*_tests.rs`, `tests.rs` and whatever follows a
//! `#[cfg(test)]` line).
//!
//! Two checks, because a const does not say that it holds an `NpcString`:
//! - a const named like a Java `NpcString` carries that string's id, when its
//!   value is an `NpcString` id at all (`ADENA = 57` is an item);
//! - the id handed to the server's `NpcString` writers (`npc_say*`, the screen
//!   messages, `ExSendUIEvent`), when it is a literal or a const of the same
//!   file, is a Java `NpcString` id.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

const SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../gameserver/src");

/// Java's `NAME ID` snapshot: by name and by id.
fn java() -> (HashMap<&'static str, i64>, HashMap<i64, &'static str>) {
    let mut by_name = HashMap::new();
    let mut by_id = HashMap::new();
    for line in include_str!("data/java_npc_strings.txt").lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let (name, id) = line.split_once(' ').expect("NAME ID");
        let id: i64 = id.parse().expect("decimal id");
        by_name.insert(name, id);
        by_id.insert(id, name);
    }
    assert!(by_name.len() > 13_000, "only {} NpcStrings", by_name.len());
    (by_name, by_id)
}

/// The server's non-test source files, relative path and text, the text cut
/// at its first `#[cfg(test)]`.
fn server_sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read server source dir") {
            let path = entry.expect("dir entry").path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if name != "tests" {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs")
                && !name.ends_with("_tests.rs")
                && name != "tests.rs"
            {
                out.push(path);
            }
        }
    }
    let root = Path::new(SOURCE);
    let mut paths = Vec::new();
    walk(root, &mut paths);
    paths.sort();
    let sources: Vec<(String, String)> = paths
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path).expect("read server source");
            let text = match text.find("#[cfg(test)]") {
                Some(at) => text[..at].to_string(),
                None => text,
            };
            let rel = path
                .strip_prefix(root)
                .expect("under the source root")
                .to_string_lossy()
                .replace('\\', "/");
            (rel, text)
        })
        .collect();
    assert!(sources.len() > 500, "only {} server files", sources.len());
    sources
}

/// An integer literal, `_` separators allowed.
fn int(text: &str) -> Option<i64> {
    let digits = text.replace('_', "");
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// A file's one-line `const NAME: i32 = <int>;` and `const NAME: i32 = BASE +
/// <int>;` (BASE another such const of the file), by name.
fn i32_consts(text: &str) -> BTreeMap<String, i64> {
    let mut values = BTreeMap::new();
    let mut sums = Vec::new();
    for line in text.lines() {
        let mut rest = line.trim();
        for visibility in ["pub(crate) ", "pub(super) ", "pub "] {
            if let Some(r) = rest.strip_prefix(visibility) {
                rest = r;
            }
        }
        let Some(rest) = rest.strip_prefix("const ") else {
            continue;
        };
        let Some(rest) = rest.strip_suffix(';') else {
            continue;
        };
        let Some((name, value)) = rest.split_once(": i32 = ") else {
            continue;
        };
        if let Some(id) = int(value) {
            values.insert(name.to_string(), id);
        } else if let Some((base, offset)) = value.split_once(" + ")
            && let Some(offset) = int(offset)
        {
            sums.push((name.to_string(), base.to_string(), offset));
        }
    }
    for (name, base, offset) in sums {
        if let Some(base) = values.get(&base).copied() {
            values.insert(name, base + offset);
        }
    }
    values
}

/// Server consts that share a name with a Java `NpcString` and whose value
/// happens to be an `NpcString` id, but which hold something else.
const NOT_NPC_STRINGS: &[(&str, &str)] = &[
    // Class ids.
    ("game_loop/items/support_boxes.rs", "GLADIATOR"),
    ("game_loop/items/support_boxes.rs", "WARLORD"),
    ("scripts/quests/q10331_start_of_fate.rs", "MAGE"),
    // A zone id.
    (
        "scripts/ai/areas/hellbound_island/beleths_magic_circle/enchanted_megaliths.rs",
        "HELLBOUND",
    ),
    // A castle id.
    ("scripts/ai/areas/rune/rune_castle/venom.rs", "RUNE"),
    // Script states.
    ("scripts/ai/bosses/tauti/tauti_warzone.rs", "FIGHT"),
    ("scripts/ai/bosses/istina/istina_cavern.rs", "FIGHT"),
    ("scripts/ai/bosses/istina/istina_cavern.rs", "CHARGING"),
    ("scripts/ai/bosses/lindvior.rs", "CHARGE"),
    // An item id.
    (
        "scripts/quests/q00020_bring_up_with_love.rs",
        "WATER_CRYSTAL",
    ),
];

/// `long` names `short` whole: equal, or `short` sits in it between `_`
/// boundaries (the port shortens `HELP_ME_3` to `HELP_ME`, and
/// `FOOLISH_INSIGNIFICANT_CREATURES_HOW_DARE_YOU_CHALLENGE_ME` to
/// `HOW_DARE_YOU_CHALLENGE_ME`).
fn names_whole(long: &str, short: &str) -> bool {
    long == short
        || long.starts_with(&format!("{short}_"))
        || long.ends_with(&format!("_{short}"))
        || long.contains(&format!("_{short}_"))
}

/// A const named as a Java `NpcString`, holding an `NpcString` id, holds that
/// string's id (or the id of a longer Java name it shortens).
#[test]
fn npc_string_consts_carry_javas_ids() {
    let (by_name, by_id) = java();
    let mut wrong = Vec::new();
    let mut checked = 0;
    for (file, text) in server_sources() {
        for (name, id) in i32_consts(&text) {
            let Some(&java_id) = by_name.get(name.as_str()) else {
                continue;
            };
            let Some(&at_id) = by_id.get(&id) else {
                continue;
            };
            if NOT_NPC_STRINGS.contains(&(file.as_str(), name.as_str())) {
                continue;
            }
            checked += 1;
            if id != java_id && !names_whole(at_id, &name) {
                wrong.push(format!(
                    "{file}: {name} is {id} ({at_id}), Java's {name} is {java_id}"
                ));
            }
        }
    }
    assert!(checked > 300, "only {checked} NpcString consts found");
    assert!(
        wrong.is_empty(),
        "NpcString consts with another string's id (fix the id, or list the const in \
         NOT_NPC_STRINGS if it holds no NpcString):\n  {}",
        wrong.join("\n  ")
    );
}

/// How to find the `NpcString` among a writer's arguments.
#[derive(Clone, Copy)]
enum Arg {
    At(usize),
    Last,
    SecondLast,
}

/// The server's `NpcString` writers and where each takes the id. Methods and
/// free functions of one name take it in the same place counted from the
/// end, so one entry serves both (`ctx.npc_say(id)`,
/// `say::npc_say(world, npc, id)`, `server_packets::npc_say(oid, npc_id, id)`).
const WRITERS: &[(&str, Arg)] = &[
    ("npc_say", Arg::Last),
    ("npc_say_of", Arg::Last),
    ("npc_say_typed", Arg::Last),
    ("npc_say_to_player", Arg::Last),
    ("npc_say_typed_to_player", Arg::Last),
    ("npc_say_param", Arg::SecondLast),
    ("npc_say_param_typed", Arg::SecondLast),
    ("npc_say_params", Arg::SecondLast),
    ("send_screen_message_npc_string", Arg::At(0)),
    ("send_screen_message_npc_string_effect", Arg::At(0)),
    ("ex_show_screen_message_npc_string", Arg::At(0)),
    ("ex_show_screen_message_npc_string_effect", Arg::At(0)),
    ("instance_screen_message_npc_string", Arg::At(1)),
    ("instance_countdown", Arg::Last),
    ("send_ui_event", Arg::Last),
    ("ex_send_ui_event", Arg::Last),
    ("ex_send_ui_event_of_type", Arg::SecondLast),
];

/// The top-level arguments of the call whose `(` is at `open`.
fn call_args(text: &str, open: usize) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for c in text[open + 1..].chars() {
        if in_string {
            current.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                current.push(c);
            }
            '(' | '[' | '{' => {
                depth += 1;
                current.push(c);
            }
            ')' | ']' | '}' => {
                if depth == 0 {
                    if !current.trim().is_empty() {
                        args.push(current.trim().to_string());
                    }
                    return args;
                }
                depth -= 1;
                current.push(c);
            }
            ',' if depth == 0 => {
                args.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(c),
        }
    }
    args
}

/// Every `NpcString` a writer is handed as a literal or a same-file const is a
/// Java `NpcString` id.
#[test]
fn npc_strings_sent_are_javas() {
    let (_, by_id) = java();
    let mut unknown = Vec::new();
    let mut checked = 0;
    for (file, text) in server_sources() {
        let consts = i32_consts(&text);
        for (writer, arg) in WRITERS {
            let call = format!("{writer}(");
            for (at, _) in text.match_indices(&call) {
                let before = text[..at].chars().next_back();
                if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                    continue; // a longer name ending in this one
                }
                if text[..at].ends_with("fn ") {
                    continue; // the definition
                }
                let args = call_args(&text, at + writer.len());
                let index = match *arg {
                    Arg::At(i) => Some(i),
                    Arg::Last => args.len().checked_sub(1),
                    Arg::SecondLast => args.len().checked_sub(2),
                };
                let Some(given) = index.and_then(|i| args.get(i)) else {
                    continue;
                };
                let token = given.rsplit("::").next().unwrap_or(given.as_str());
                let Some(id) = int(token).or_else(|| consts.get(token).copied()) else {
                    continue; // computed: a variable, a sum, a lookup
                };
                if id == 0 {
                    continue; // "no NpcString" in ExSendUIEvent
                }
                checked += 1;
                if !by_id.contains_key(&id) {
                    unknown.push(format!("{file}: {writer}(.. {given} ..) sends {id}"));
                }
            }
        }
    }
    assert!(checked > 300, "only {checked} NpcString arguments resolved");
    assert!(
        unknown.is_empty(),
        "NpcStrings Java does not have:\n  {}",
        unknown.join("\n  ")
    );
}
