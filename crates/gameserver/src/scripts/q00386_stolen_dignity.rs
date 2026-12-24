//! Stolen Dignity (386) — port of
//! `dist/game/data/scripts/quests/Q00386_StolenDignity/`, a repeatable
//! quest at 58: Romp's bingo for a hundred stolen Infernium ores. Nine
//! numbers lie hidden on a 3×3 board; the player names six, and a board
//! with three lines, or none at all, pays a random B/A-grade weapon part.
//!
//! F186: Romp's start button checks nothing (his page asks for level 58);
//! the board buttons read a board that was never dealt, which throws;
//! two of his own pages are named wrong (`30843-09a.html`, `30843-09.htm`
//! for the files' `.htm` and `.html`), and the rules page's back button
//! names a page that does not exist (`warehouse_keeper_romp_q0386_07.htm`),
//! so the dialog went blank. The port checks the level, ignores board
//! buttons without a board, and shows the pages the files hold.
//! Round 22: the kill credit picks among Java's candidates (the killer twice
//! wherever they stand, party members only in range) instead of weighting
//! the killer three times and dropping nothing when the pick stood too far.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00386_StolenDignity";

const WAREHOUSE_KEEPER_ROMP: i32 = 30843;
const Q_STOLEN_INF_ORE: i32 = 6363;
/// Monster, ore chance out of 1000. The Crimson Drake's 20.2 is Java's
/// (`getRandom(1000) < 20.200001`, every chronicle alike): 21 in 1000.
const MONSTERS: [(i32, i32); 15] = [
    (20670, 21),  // Crimson Drake
    (20671, 211), // Kadios
    (20967, 257), // Past Creature
    (20969, 205), // Giant Shadow
    (20970, 208), // Ancient's Soldier
    (20971, 299), // Ancient's Warrior
    (20974, 440), // Spiteful Soul Leader
    (20975, 390), // Spiteful Soul Wizard
    (21001, 214), // Archer of Destructions
    (21003, 173), // Graveyard Lich
    (21005, 211), // Graveyard Predator
    (21020, 478), // Fallen Orc Shaman
    (21021, 234), // Sharp Talon Tiger
    (21113, 370), // Hames Orc Sniper
    (21116, 487), // Hames Orc Prefect
];
const MONSTER_IDS: [i32; 15] = {
    let mut ids = [0; 15];
    let mut i = 0;
    while i < 15 {
        ids[i] = MONSTERS[i].0;
        i += 1;
    }
    ids
};
/// The weapon parts a board pays, one picked at random.
const REWARDS: [i32; 33] = [
    5529, 5532, 5533, 5534, 5535, 5536, 5537, 5538, 5539, 5541, 5542, 5543, 5544, 5545, 5546, 5547,
    5548, 8331, 8341, 8342, 8349, 8346, 8712, 8713, 8714, 8715, 8716, 8717, 8718, 8719, 8720, 8721,
    8722,
];

const MIN_LEVEL: i32 = 58;
const NUMBERS: &str = "numbers";
const SELECTED: &str = "selected";
/// The eight lines of the board, by cell.
const LINES: [[usize; 3]; 8] = [
    [0, 1, 2],
    [3, 4, 5],
    [6, 7, 8],
    [0, 3, 6],
    [1, 4, 7],
    [2, 5, 8],
    [0, 4, 8],
    [2, 4, 6],
];

pub struct Q00386StolenDignity;

/// The dealt board (cell → number) and the named numbers by cell.
struct Board {
    numbers: Vec<i32>,
    selected: Vec<Option<i32>>,
}

impl Board {
    fn read(ctx: &QuestCtx) -> Option<Board> {
        let numbers: Vec<i32> = ctx
            .get_var(NUMBERS)?
            .split(' ')
            .filter_map(|n| n.parse().ok())
            .collect();
        let selected: Vec<Option<i32>> = ctx
            .get_var(SELECTED)?
            .split(' ')
            .map(|n| n.parse().ok())
            .collect();
        (numbers.len() == 9 && selected.len() == 9).then_some(Board { numbers, selected })
    }

    fn write(&self, ctx: &mut QuestCtx) {
        let selected: Vec<String> = self
            .selected
            .iter()
            .map(|n| n.map_or_else(|| "?".to_string(), |n| n.to_string()))
            .collect();
        ctx.set_var(SELECTED, selected.join(" "));
    }

    fn is_selected(&self, num: i32) -> bool {
        self.selected.contains(&Some(num))
    }

    fn select(&mut self, num: i32) {
        let cell = self.numbers.iter().position(|&n| n == num).unwrap_or(0);
        self.selected[cell] = Some(num);
    }

    fn select_count(&self) -> usize {
        self.selected.iter().flatten().count()
    }

    fn matched_lines(&self) -> usize {
        LINES
            .iter()
            .filter(|line| line.iter().all(|&c| self.selected[c].is_some()))
            .count()
    }

    /// The board with the named numbers shown and the rest as "?".
    fn fill(&self, html: String) -> String {
        (0..9).fold(html, |html, i| {
            let n = self.numbers[i];
            let shown = if self.is_selected(n) {
                n.to_string()
            } else {
                "?".to_string()
            };
            html.replace(&format!("<?Cell{}?>", i + 1), &shown)
        })
    }

    /// The whole board, the named numbers in red.
    fn color(&self, html: String) -> String {
        (0..9).fold(html, |html, i| {
            let n = self.numbers[i];
            let color = if self.is_selected(n) {
                "ff0000"
            } else {
                "ffffff"
            };
            html.replace(&format!("<?FontColor{}?>", i + 1), color)
                .replace(&format!("<?Cell{}?>", i + 1), &n.to_string())
        })
    }
}

fn deal_board(ctx: &mut QuestCtx) {
    let mut numbers: Vec<i32> = (1..=9).collect();
    for i in (1..numbers.len()).rev() {
        let j = ctx.roll(i as i32 + 1) as usize;
        numbers.swap(i, j);
    }
    let numbers: Vec<String> = numbers.iter().map(i32::to_string).collect();
    ctx.set_var(NUMBERS, numbers.join(" "));
    ctx.set_var(SELECTED, "? ? ? ? ? ? ? ? ?".to_string());
}

/// Picks two to five (`takeHtml`).
fn take(ctx: &mut QuestCtx, mut board: Board, num: i32) -> String {
    let page = if board.is_selected(num) {
        match board.select_count() {
            1 => "30843-15.html",
            2 => "30843-17.html",
            3 => "30843-19.html",
            _ => "30843-21.html",
        }
    } else {
        board.select(num);
        board.write(ctx);
        match board.select_count() {
            2 => "30843-14.html",
            3 => "30843-16.html",
            4 => "30843-18.html",
            _ => "30843-20.html",
        }
    };
    board.fill(ctx.get_htm(page))
}

/// The sixth pick (`beforeReward`).
fn before_reward(ctx: &mut QuestCtx, mut board: Board, num: i32) -> String {
    if board.is_selected(num) {
        return board.fill(ctx.get_htm("30843-25.html"));
    }
    board.select(num);
    board.write(ctx);
    let (lines, six) = (board.matched_lines(), board.select_count() == 6);
    let page = match (lines, six) {
        (3, true) => {
            reward(ctx, 4);
            "30843-22.html"
        }
        (0, true) => {
            reward(ctx, 10);
            "30843-24.html"
        }
        _ => "30843-23.html",
    };
    board.color(ctx.get_htm(page))
}

fn reward(ctx: &mut QuestCtx, count: i64) {
    let item = REWARDS[ctx.roll(REWARDS.len() as i32) as usize];
    ctx.give_items(item, count);
}

impl QuestScript for Q00386StolenDignity {
    fn id(&self) -> i32 {
        386
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00386_StolenDignity"
    }
    fn start_npcs(&self) -> &[i32] {
        &[WAREHOUSE_KEEPER_ROMP]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[WAREHOUSE_KEEPER_ROMP]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTER_IDS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            if ctx.player_level() >= MIN_LEVEL {
                "30843-01.htm"
            } else {
                "30843-04.html"
            }
        } else if ctx.quest_items_count(Q_STOLEN_INF_ORE) < 100 {
            "30843-06.html"
        } else {
            "30843-07.html"
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() || ctx.npc_id != WAREHOUSE_KEEPER_ROMP {
            return None;
        }
        if event == "QUEST_ACCEPTED" {
            if ctx.is_created() && ctx.player_level() < MIN_LEVEL {
                return None;
            }
            ctx.play_sound(quest_sounds::ACCEPT);
            // J, fixed: Java's re-press sets the memo back to 336.
            if ctx.is_created() {
                ctx.set_memo_state(336);
                ctx.start_quest();
            }
            ctx.tutorial_show_question_mark(336, 1);
            ctx.play_sound(quest_sounds::MIDDLE);
            return Some("30843-05.htm".to_string());
        }
        if event == "warehouse_keeper_romp_q0386_07.htm" {
            return Some("30843-07.html".to_string());
        }
        if event.contains(".html") {
            return Some(event.to_string());
        }
        let ask: i32 = event.parse().ok()?;
        let page = match ask {
            3 => "30843-09a.htm",
            5 => "30843-03.html",
            6 => {
                ctx.exit_quest(true, true);
                "30843-08.html"
            }
            9 => "30843-09.html",
            8 => {
                if !ctx.is_started() || ctx.quest_items_count(Q_STOLEN_INF_ORE) < 100 {
                    return Some("30843-11.html".to_string());
                }
                ctx.take_items(Q_STOLEN_INF_ORE, 100);
                deal_board(ctx);
                "30843-12.html"
            }
            10..=18 => {
                let mut board = Board::read(ctx)?;
                board.select(ask - 9);
                board.write(ctx);
                return Some(board.fill(ctx.get_htm("30843-13.html")));
            }
            19..=27 => return Some(take(ctx, Board::read(ctx)?, ask - 18)),
            55..=63 => return Some(before_reward(ctx, Board::read(ctx)?, ask - 54)),
            _ => return None,
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some(&(_, chance)) = MONSTERS.iter().find(|m| m.0 == ctx.npc_id) else {
            return;
        };
        // `getRandomPlayerFromParty`: the killer twice (no range check) when
        // started, then every started party member, the killer again
        // included, within `AltPartyRange` (3D) of the monster. A member out
        // of range is no candidate at all, so never costs the drop.
        let killer = ctx.player;
        let range = ctx.world.cfg.character.alt_party_range;
        let started = |ctx: &mut QuestCtx, oid: i32| {
            ctx.with_player_quest(oid, QUEST_NAME, |c| c.has_qs() && c.is_started())
                .unwrap_or(false)
        };
        let mut candidates = Vec::new();
        if started(ctx, killer) {
            candidates.extend([killer, killer]);
        }
        for member in ctx.party_members() {
            if started(ctx, member) && ctx.check_if_in_range(member, range, true) {
                candidates.push(member);
            }
        }
        if candidates.is_empty() {
            return;
        }
        let pick = candidates[ctx.roll(candidates.len() as i32) as usize];
        ctx.retarget(pick);
        if ctx.roll(1000) < chance {
            ctx.give_item_randomly(Q_STOLEN_INF_ORE, 1, 0, 1.0, true);
        }
    }
}
