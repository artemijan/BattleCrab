//! Seductive Whispers (663) — port of
//! `dist/game/data/scripts/quests/Q00663_SeductiveWhispers/`, a repeatable
//! quest at 50: spirit beads from the Forest of the Dead and the Valley of
//! Saints buy Wilbert's sun-and-moon card game. Ten cards, a sun and a moon
//! of each number 1–5; whoever draws a 5 on their own, or makes five with a
//! card of the other player's side, wins. Up to eight straight wins pay.
//!
//! F187: Java keeps the game — both cards and the win streak — in fields of
//! the one quest object, so every player on the server shares one game:
//! one player's wins count for another, and anyone can take the prize. Its
//! draw buttons also never check that the game was paid for, so a player
//! could play the real game for nothing, or the 800-adena practice game
//! for nothing. The port keeps each player's game in their quest state and
//! deals cards only in a game paid for; a streak runs over successive
//! 50-bead deals until a loss or the prize button. F176: the start button checks
//! nothing; the port checks Wilbert's level 50.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00663_SeductiveWhispers";

const WILBERT: i32 = 30846;
const SPIRIT_BEAD: i32 = 8766;
const MOBS: [i32; 19] = [
    20956, 20955, 20954, 20959, 20958, 20957, 20963, 20962, 20961, 20960, 20976, 20974, 20975,
    21006, 20674, 21010, 21009, 21001, 21002,
];
const RECIPES_B_GRADE: [i32; 19] = [
    5000, 4966, 4967, 4963, 4968, 5005, 4969, 5007, 4971, 5008, 4970, 5006, 5001, 4972, 4964, 5002,
    5003, 4965, 5004,
];
const PART_B_GRADE: [i32; 19] = [
    4114, 4107, 4108, 1104, 4109, 4119, 4110, 4121, 4112, 2120, 4111, 4120, 4115, 4113, 4105, 4116,
    4117, 4106, 4118,
];
const ADENA: i32 = 57;

const MIN_LEVEL: i32 = 50;
/// The game in progress: "real" after the 50-bead buy-in, "practice" after
/// the one-bead one; unset between games.
const GAME: &str = "game";
const PLAYER_CARD: &str = "playerCard";
const NPC_CARD: &str = "npcCard";
const WIN_COUNT: &str = "winCount";

pub struct Q00663SeductiveWhispers;

/// Card `i` of the ten: moon 1, sun 1, moon 2, sun 2, … sun 5.
#[derive(Clone, Copy, PartialEq)]
struct Card(i32);

impl Card {
    fn number(self) -> i32 {
        self.0 / 2 + 1
    }
    fn is_moon(self) -> bool {
        self.0 % 2 == 0
    }
    fn label(self) -> String {
        if self.is_moon() {
            format!("<font color=\"LEVEL\">Moon card: {}</font>", self.number())
        } else {
            format!("<font color=\"FF0000\">Sun card: {}</font>", self.number())
        }
    }
}

fn card(ctx: &QuestCtx, var: &str) -> Option<Card> {
    ctx.get_var(var)?.parse().ok().map(Card)
}

/// `getRandomCard`: any card that is neither drawn card. J, fixed: Java
/// picks `getRandom(0, 7)` from what is left, so on Wilbert's first draw
/// (nine left) the last of them was never dealt.
fn random_card(ctx: &QuestCtx, player: Option<Card>, npc: Option<Card>) -> Card {
    let left: Vec<Card> = (0..10)
        .map(Card)
        .filter(|&c| Some(c) != player && Some(c) != npc)
        .collect();
    left[ctx.roll(left.len() as i32) as usize]
}

/// `isWinner`.
fn is_winner(player: Card, npc: Option<Card>, player_last: bool) -> bool {
    match npc {
        None => player_last && player.number() == 5,
        Some(npc) if player.is_moon() == npc.is_moon() => player.number() + npc.number() == 5,
        Some(npc) => {
            if player_last {
                player.number() == 5
            } else {
                npc.number() == 5
            }
        }
    }
}

/// `reset(resetCounter)`; a reset counter also ends the game.
fn reset(ctx: &mut QuestCtx, reset_counter: bool) {
    ctx.unset(PLAYER_CARD);
    ctx.unset(NPC_CARD);
    if reset_counter {
        ctx.unset(WIN_COUNT);
        ctx.unset(GAME);
    }
}

fn give_rewards(ctx: &mut QuestCtx, wins: i32) {
    let (adena, items): (i64, Vec<(i32, i64)>) = match wins {
        1 => (40000, vec![]),
        2 => (80000, vec![]),
        3 => (110000, vec![(955, 1)]),
        4 => (199000, vec![(951, 1)]),
        5 => {
            let recipe = RECIPES_B_GRADE[ctx.roll(RECIPES_B_GRADE.len() as i32) as usize];
            (388000, vec![(recipe, 1)])
        }
        6 => {
            let part = PART_B_GRADE[ctx.roll(PART_B_GRADE.len() as i32) as usize];
            (675000, vec![(part, 1)])
        }
        7 => (1284000, vec![(947, 2), (948, 2)]),
        8 => (2384000, vec![(729, 1), (730, 2)]),
        _ => return,
    };
    ctx.reward_items(ADENA, adena);
    for (item, count) in items {
        ctx.reward_items(item, count);
    }
}

/// `play(player, isPlayerTurn, isPractice)`.
fn play(ctx: &mut QuestCtx, player_turn: bool, practice: bool) -> String {
    let player = card(ctx, PLAYER_CARD).expect("a card is drawn before play");
    let npc = card(ctx, NPC_CARD);
    let table = ctx.get_htm("table.html");
    let mut wins = ctx.get_int(WIN_COUNT);
    let (page, player_won, npc_won) = if player_turn {
        if is_winner(player, npc, true) {
            if practice {
                ctx.reward_items(ADENA, 800);
            } else {
                wins += 1;
                ctx.set_var(WIN_COUNT, wins.to_string());
            }
            if wins == 8 {
                give_rewards(ctx, wins);
                reset(ctx, true);
                return "30846-05.html".to_string();
            }
            (
                if practice {
                    "30846-07.html"
                } else {
                    "30846-18.html"
                },
                true,
                false,
            )
        } else {
            (
                if practice {
                    "30846-22.html"
                } else {
                    "30846-16.html"
                },
                false,
                false,
            )
        }
    } else if is_winner(player, npc, false) {
        (
            if practice {
                "30846-24.html"
            } else {
                "30846-21.html"
            },
            false,
            true,
        )
    } else {
        (
            if practice {
                "30846-23.html"
            } else {
                "30846-17.html"
            },
            false,
            false,
        )
    };
    let name = ctx.player_name();
    let html = ctx
        .get_htm(page)
        .replace("%table%", &table)
        .replace("%win_count%", &wins.to_string())
        .replace("%player_name%", &name)
        .replace("%player_card%", &player.label())
        .replace(
            "%npc_card%",
            &npc.map_or_else(|| "No such card".to_string(), Card::label),
        );
    if player_won {
        // The deal is over; a real game's streak waits for the prize button
        // or the next 50-bead deal.
        reset(ctx, false);
        ctx.unset(GAME);
    }
    if npc_won {
        reset(ctx, true);
    }
    html
}

impl QuestScript for Q00663SeductiveWhispers {
    fn id(&self) -> i32 {
        663
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00663_SeductiveWhispers"
    }
    fn start_npcs(&self) -> &[i32] {
        &[WILBERT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[WILBERT]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30846-lvl.html".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "30846-01.htm".to_string()
        } else if ctx.is_started() {
            "30846-09.html".to_string()
        } else {
            ctx.no_quest_html()
        })
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        let started = ctx.is_started();
        let game = ctx.get_var(GAME);
        let in_game = |kind: &str| game.as_deref() == Some(kind);
        match event {
            "30846-02.htm" | "30846-04.htm" | "30846-05.html" | "30846-11.html"
            | "30846-12.html" | "30846-14.html" | "30846-19.html" => {}
            "30846-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30846-10.html" => ctx.exit_quest(true, true),
            "30846-06.html" if started => {
                if ctx.quest_items_count(SPIRIT_BEAD) < 1 {
                    return Some("30846-13.html".to_string());
                }
                ctx.take_items(SPIRIT_BEAD, 1);
                reset(ctx, false);
                ctx.set_var(GAME, "practice".to_string());
            }
            "30846-15.html" if started => {
                if ctx.quest_items_count(SPIRIT_BEAD) < 50 {
                    return Some("30846-08.html".to_string());
                }
                ctx.take_items(SPIRIT_BEAD, 50);
                // Round 22: the buy-in keeps the streak, as in Java: after a
                // win, "play on" (`30846-19.html`) leads here, and the next
                // win is the streak's second. The port wiped it, so no
                // streak ever passed one win.
                reset(ctx, false);
                ctx.set_var(GAME, "real".to_string());
            }
            "30846-22.html" | "30846-16.html" => {
                let practice = event == "30846-22.html";
                if !in_game(if practice { "practice" } else { "real" }) {
                    return None;
                }
                let drawn = match card(ctx, PLAYER_CARD) {
                    None => Card(ctx.roll(10)),
                    Some(p) => random_card(ctx, Some(p), card(ctx, NPC_CARD)),
                };
                ctx.set_var(PLAYER_CARD, drawn.0.to_string());
                return Some(play(ctx, true, practice));
            }
            "30846-23.html" | "30846-17.html" => {
                let practice = event == "30846-23.html";
                let player = card(ctx, PLAYER_CARD);
                if !in_game(if practice { "practice" } else { "real" }) || player.is_none() {
                    return None;
                }
                let drawn = random_card(ctx, player, card(ctx, NPC_CARD));
                ctx.set_var(NPC_CARD, drawn.0.to_string());
                return Some(play(ctx, false, practice));
            }
            "30846-20.html" => {
                let wins = ctx.get_int(WIN_COUNT);
                if wins > 0 {
                    give_rewards(ctx, wins);
                }
                reset(ctx, true);
            }
            "30846-21.html" => reset(ctx, true),
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        match ctx.roll(6) {
            0 | 1 => {}
            5 => ctx.give_items(SPIRIT_BEAD, 2),
            _ => ctx.give_items(SPIRIT_BEAD, 1),
        }
    }
}
