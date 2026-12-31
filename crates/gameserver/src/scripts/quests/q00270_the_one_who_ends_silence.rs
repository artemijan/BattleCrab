//! The One Who Ends Silence (270) — port of
//! `dist/game/data/scripts/quests/Q00270_TheOneWhoEndsSilence/`: Greymore,
//! from 82 and after Secret Mission (10288), trades Tattered Monk Clothes
//! from the Monastery of Silence by the hundred, up to five hundred at a
//! time, for Icarus recipes, pieces and enchant scrolls. F176: the start
//! button did not check the state; the port answers only a new quest.

use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00270_TheOneWhoEndsSilence";

const FAKE_GREYMORE: i32 = 32757;
const TATTERED_MONK_CLOTHES: i32 = 15526;
const MIN_LEVEL: i32 = 82;
/// The first of the nine Icarus recipes (60%), and of the nine pieces.
const RECIPE: i32 = 10373;
const PIECE: i32 = 10397;
const MOBS: [i32; 10] = [
    22790, 22791, 22793, 22794, 22795, 22796, 22797, 22798, 22799, 22800,
];

/// Each monster's chance out of 1000, and whether a missed roll still gives
/// one.
fn drop_of(npc_id: i32) -> Option<(i32, bool)> {
    Some(match npc_id {
        22790 => (57, false),  // Seeker Solina
        22791 => (55, false),  // Savior Solina
        22793 => (59, false),  // Ascetic Solina
        22794 => (698, false), // Divinity Judge
        22795 => (735, false), // Divinity Manager
        22796 => (903, false), // Divinity Supervisor
        22797 => (811, false), // Divinity Worshipper
        22798 => (884, true),  // Divinity Protector
        22799 => (893, true),  // Divinity Fighter
        22800 => (953, true),  // Divinity Magus
        _ => return None,
    })
}

fn one_of(ctx: &mut QuestCtx, first: i32) {
    let item = first + ctx.roll(9);
    ctx.give_items(item, 1);
}

/// A recipe `chance` times out of 1000, else a piece.
fn recipe_or_piece(ctx: &mut QuestCtx, chance: i32) {
    let first = if ctx.roll(1000) < chance {
        RECIPE
    } else {
        PIECE
    };
    one_of(ctx, first);
}

/// Java `rewardScroll(player, type)`.
fn reward_scroll(ctx: &mut QuestCtx, kind: i32) {
    let (bound, steps) = match kind {
        1 => (100, [1, 28, 61]),
        2 => (100, [20, 40, 70]),
        _ => (1000, [242, 486, 742]),
    };
    let roll = ctx.roll(bound);
    let scroll = if roll < steps[0] {
        5593
    } else if roll < steps[1] {
        5594
    } else if roll < steps[2] {
        5595
    } else {
        9898
    };
    ctx.give_items(scroll, 1);
}

fn reward_100(ctx: &mut QuestCtx) {
    if ctx.roll(10) < 5 {
        recipe_or_piece(ctx, 438);
    } else {
        reward_scroll(ctx, 1);
    }
}

fn reward_200(ctx: &mut QuestCtx) {
    recipe_or_piece(ctx, 549);
    reward_scroll(ctx, 2);
}

fn reward_300(ctx: &mut QuestCtx) {
    one_of(ctx, RECIPE);
    one_of(ctx, PIECE);
    reward_scroll(ctx, 3);
}

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32757-03.html"),
    (
        Finished(super::q10288_secret_mission::QUEST_NAME),
        "32757-03.html",
    ),
];

pub struct Q00270TheOneWhoEndsSilence;

impl QuestScript for Q00270TheOneWhoEndsSilence {
    fn id(&self) -> i32 {
        270
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00270_TheOneWhoEndsSilence"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FAKE_GREYMORE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FAKE_GREYMORE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[TATTERED_MONK_CLOTHES]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let rags = ctx.quest_items_count(TATTERED_MONK_CLOTHES);
        let page = match event {
            "32757-02.htm" | "32757-04.html" => {
                // Java checks the level and 10288 only, whatever the state.
                if self.start_condition_html(ctx).is_some() {
                    return None;
                }
                if event == "32757-04.html" && ctx.is_created() {
                    ctx.start_quest();
                }
                event
            }
            "32757-08.html" if ctx.is_cond(1) => match rags {
                0 => "32757-06.html",
                1..100 => "32757-07.html",
                _ => event,
            },
            "rags100" | "rags200" | "rags300" | "rags400" | "rags500" => {
                let price = event["rags".len()..].parse::<i64>().ok()?;
                if rags < price {
                    return Some("32757-10.html".to_string());
                }
                if price >= 300 {
                    reward_300(ctx);
                }
                match price {
                    100 | 400 => reward_100(ctx),
                    200 | 500 => reward_200(ctx),
                    _ => {}
                }
                ctx.take_items(TATTERED_MONK_CLOTHES, price);
                ctx.play_sound(quest_sounds::MIDDLE);
                "32757-09.html"
            }
            "exit1" if ctx.is_cond(1) && rags > 0 => "32757-12.html",
            "exit1" | "exit2" if ctx.is_cond(1) => {
                ctx.exit_quest(true, true);
                "32757-13.html"
            }
            _ => return None,
        };
        Some(page.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_created() {
            return self
                .start_condition_html(ctx)
                .or_else(|| Some("32757-01.htm".to_string()));
        }
        if ctx.is_started() && ctx.is_cond(1) {
            return Some("32757-05.html".to_string());
        }
        Some(ctx.no_quest_html())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some((chance, at_least_one)) = drop_of(ctx.npc_id) else {
            return;
        };
        if !ctx.retarget_random_party_member_on_cond(1) {
            return;
        }
        let count = i64::from(ctx.roll(1000) < chance) + i64::from(at_least_one);
        if count > 0 {
            ctx.give_items(TATTERED_MONK_CLOTHES, count);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
