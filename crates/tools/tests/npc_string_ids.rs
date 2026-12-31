//! A wrong `NpcString` id is silent: the client shows another line. Checked
//! against the snapshot in `tests/data`: consts named like a known string, and
//! literal or same-file const ids passed to the `NpcString` writers.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

const SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../gameserver/src");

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

fn int(text: &str) -> Option<i64> {
    let digits = text.replace('_', "");
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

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

const NOT_NPC_STRINGS: &[(&str, &str)] = &[
    ("game_loop/items/support_boxes.rs", "GLADIATOR"),
    ("game_loop/items/support_boxes.rs", "WARLORD"),
    ("scripts/quests/q10331_start_of_fate.rs", "MAGE"),
    (
        "scripts/ai/areas/hellbound_island/beleths_magic_circle/enchanted_megaliths.rs",
        "HELLBOUND",
    ),
    ("scripts/ai/areas/rune/rune_castle/venom.rs", "RUNE"),
    ("scripts/ai/bosses/tauti/tauti_warzone.rs", "FIGHT"),
    ("scripts/ai/bosses/istina/istina_cavern.rs", "FIGHT"),
    ("scripts/ai/bosses/istina/istina_cavern.rs", "CHARGING"),
    ("scripts/ai/bosses/lindvior.rs", "CHARGE"),
    (
        "scripts/quests/q00020_bring_up_with_love.rs",
        "WATER_CRYSTAL",
    ),
];

/// True if `short` is `long` or a run of its whole `_`-separated words.
fn names_whole(long: &str, short: &str) -> bool {
    long == short
        || long.starts_with(&format!("{short}_"))
        || long.ends_with(&format!("_{short}"))
        || long.contains(&format!("_{short}_"))
}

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

#[derive(Clone, Copy)]
enum Arg {
    At(usize),
    Last,
    SecondLast,
}

/// Methods and free functions of one name take the id at the same place counted
/// from the end, so one entry covers both.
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
                    continue;
                }
                if text[..at].ends_with("fn ") {
                    continue;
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
                    continue;
                };
                if id == 0 {
                    continue;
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
