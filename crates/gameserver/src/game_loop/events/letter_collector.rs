//! Port of `LetterCollectorManager`, the `events/LetterCollector` script and
//! its two packets: `ExLetterCollectorUI` at login and
//! `ExLetterCollectorTakeReward`.
//!
//! The script reads `rewards.xml` at boot only when its event is current
//! (on this dist it runs to 29 July 2029). Each reward id is a word: the
//! letters it spells, with a count per repeated letter, and a weighted
//! reward list. Turning a word in takes every letter of it and rolls one
//! reward.
//!
//! Java quirks kept:
//! - The level window is set inside the reward loop, so a file with no
//!   rewards keeps level 1 to the server cap.
//! - The take-reward request works outside the event period too, on
//!   whatever the manager holds (nothing, if the event never started).
//! - A failed destroy midway leaves the letters taken before it gone.
//! - A roll past every reward's cumulative chance gives nothing and says
//!   "Nothing happened."; so does a reward of id -1.
//! - The minimum level sent at login is the server cap for a player above
//!   the maximum level.
//! - A word naming an unknown letter throws in Java and stops the load
//!   there; here it stops the same way, keeping the rewards before it.

use quick_xml::events::Event;
use tracing::warn;

use crate::data::xml;
use crate::world::World;

/// One reward (Java `ItemChanceHolder`).
#[derive(Debug, Clone, PartialEq)]
pub struct LetterReward {
    pub item_id: i32,
    pub chance: f64,
    pub count: i64,
    pub enchant: i32,
}

/// One word: its letters and its rewards.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Word {
    /// `(letter item id, count)`, in first-seen order.
    pub letters: Vec<(i32, i64)>,
    pub rewards: Vec<LetterReward>,
    /// The roll's upper bound: the summed chances, or 100.
    pub chance: f64,
}

/// `LetterCollectorManager`'s state.
#[derive(Debug, Default)]
pub struct LetterCollector {
    /// Reward id → word.
    pub words: std::collections::HashMap<i32, Word>,
    /// `_minLevel`; 0 until loaded reads as Java's default 1.
    pub min_level: i32,
    /// `_maxLevel`; 0 until loaded reads as the server cap.
    pub max_level: i32,
}

/// The script's `parseDocument`.
pub(crate) fn load_rewards(world: &mut World, content: &str) {
    let cap = world.cfg.character.maximum_player_level;
    let lc = &mut world.letter_collector;
    let mut min_level = 0;
    let mut max_level = 0;
    let mut letters: Vec<(String, i32)> = Vec::new();
    let mut in_letters = false;
    let mut current: Option<(i32, Word, bool)> = None;
    let mut in_word = false;
    for event in xml::events(content) {
        let is_start = matches!(event, Event::Start(_));
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => match e.name().as_ref() {
                "minimum" => min_level = xml::attr_i32(e, "level").unwrap_or(0),
                "maximum" => max_level = xml::attr_i32(e, "level").unwrap_or(0),
                "letters" => in_letters = is_start,
                "item" if in_letters => {
                    if let (Some(name), Some(id)) =
                        (xml::attr_str(e, "name"), xml::attr_i32(e, "id"))
                    {
                        match letters.iter_mut().find(|(n, _)| *n == name) {
                            Some(entry) => entry.1 = id,
                            None => letters.push((name, id)),
                        }
                    }
                }
                "reward" => {
                    current = Some((xml::attr_i32(e, "id").unwrap_or(0), Word::default(), false));
                }
                "word" => in_word = true,
                "rewards" => {
                    if let Some(c) = current.as_mut() {
                        c.2 = xml::attr_str(e, "sumChances")
                            .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                    }
                }
                "item" => {
                    if let Some((_, word, sum)) = current.as_mut() {
                        let chance = xml::attr_f64(e, "chance").unwrap_or(0.0);
                        if *sum {
                            word.chance += chance;
                        }
                        word.rewards.push(LetterReward {
                            item_id: xml::attr_i32(e, "id").unwrap_or(0),
                            chance,
                            count: xml::attr_i64(e, "count").unwrap_or(0),
                            enchant: xml::attr_i32(e, "enchantLevel").unwrap_or(0),
                        });
                    }
                }
                _ => {}
            },
            Event::Text(t) if in_word => {
                let Some((_, word, _)) = current.as_mut() else {
                    continue;
                };
                let text = t.into_inner();
                for token in text.trim().split(';') {
                    let Some(&(_, id)) = letters.iter().find(|(n, _)| n == token) else {
                        warn!("LetterCollector: unknown letter {token}");
                        return;
                    };
                    // Java removes the earlier holder and appends the bumped
                    // one, so a repeated letter moves to the end.
                    let count = match word.letters.iter().position(|(l, _)| *l == id) {
                        Some(i) => word.letters.remove(i).1 + 1,
                        None => 1,
                    };
                    word.letters.push((id, count));
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "letters" => in_letters = false,
                "word" => in_word = false,
                "reward" => {
                    if let Some((id, mut word, _)) = current.take() {
                        if word.chance == 0.0 {
                            word.chance = 100.0;
                        }
                        lc.words.insert(id, word);
                        lc.min_level = min_level;
                        // `setMaxLevel`: below 1 means the server cap.
                        lc.max_level = if max_level < 1 { cap } else { max_level };
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

/// The script's constructor: in period, read the rewards.
pub(crate) fn init(world: &mut World) {
    if !world.long_time_events.is_event_period("LetterCollector") {
        return;
    }
    let path = format!(
        "{}data/scripts/events/LetterCollector/rewards.xml",
        world.data.root
    );
    match std::fs::read_to_string(&path) {
        Ok(content) => load_rewards(world, &content),
        Err(e) => warn!("LetterCollector: cannot read {path}: {e}"),
    }
    tracing::info!(
        "LetterCollectorManager: Loaded {} words.",
        world.letter_collector.words.len()
    );
}

/// `ExLetterCollectorUI`'s minimum level for this player.
pub(crate) fn ui_minimum_level(world: &World, level: i32) -> i32 {
    let lc = &world.letter_collector;
    let cap = world.cfg.character.maximum_player_level;
    let max = if lc.max_level == 0 { cap } else { lc.max_level };
    if level <= max {
        lc.min_level.max(1)
    } else {
        cap
    }
}

/// The script's login listener.
pub(crate) fn on_enter_world(world: &mut World, player: i32) {
    if !world.long_time_events.is_event_period("LetterCollector") {
        return;
    }
    let Some(level) = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .map(|p| p.level)
    else {
        return;
    };
    let pkt =
        crate::network::server_packets::ex_letter_collector_ui(ui_minimum_level(world, level));
    crate::game_loop::helpers::send_to_player(world, player, pkt);
}

/// `ExLetterCollectorTakeReward`.
pub(crate) fn handle_take_reward(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let Some(word_id) = r.read_i32() else {
        return;
    };
    let Some(player) = crate::game_loop::helpers::player_of(world, client_id) else {
        return;
    };
    let Some(word) = world.letter_collector.words.get(&word_id).cloned() else {
        return;
    };
    for &(id, count) in &word.letters {
        if crate::game_loop::character::inventory::count_of(world, player, id) < count {
            return;
        }
    }
    for &(id, count) in &word.letters {
        if !crate::game_loop::character::inventory::destroy_item_by_item_id(
            world, client_id, player, id, count, true,
        ) {
            return;
        }
    }
    // `getRandomReward`: `Rnd.get(holderChance)`, then the first reward whose
    // running total reaches it.
    let roll = world.roll_f64() * word.chance;
    let mut total = 0.0;
    let mut reward = None;
    for r in &word.rewards {
        total += r.chance;
        if roll <= total {
            reward = (r.item_id != -1).then_some(r);
            break;
        }
    }
    let Some(reward) = reward else {
        crate::game_loop::helpers::send_to_client(
            world,
            client_id,
            crate::network::server_packets::system_message_with(
                crate::network::server_packets::sm_ids::NOTHING_HAPPENED,
                &[],
            ),
        );
        return;
    };
    crate::game_loop::character::inventory::give_item_with_earned_message_enchanted(
        world,
        client_id,
        player,
        reward.item_id,
        reward.count,
        reward.enchant,
    );
}
