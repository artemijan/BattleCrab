//! `ai/areas/UndergroundLabyrinth`: the prison's guide, Robin, and the
//! labyrinth's monsters, each kill a Mark of Repentance.
//!
//! Java quirks kept:
//! - The Marks of Repentance never buy the release: the check refuses a
//!   character with none or with at least `MarkReleaseAmount`, and one with
//!   fewer can't pay them.
//! - The L-Coin release asks for no sentence: anyone paying is released,
//!   which for a character never sentenced is nothing.

use crate::game_loop::character::{inventory, prison};
use crate::game_loop::helpers::send_message;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ROBIN: i32 = 34360;
const MARKS_OF_REPENTANCE: i32 = 97783;
const LCOIN: i32 = 91663;
const ADEN: (i32, i32, i32) = (147433, 26627, -2205);
const MONSTERS: [i32; 4] = [
    22541, // Labyrinth Executioner
    22542, // Lost Watchman
    22543, // Labyrinth Leader
    22544, // Herald of Purification
];

pub struct UndergroundLabyrinthGuide;

impl QuestScript for UndergroundLabyrinthGuide {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "UndergroundLabyrinthGuide"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/UndergroundLabyrinth"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ROBIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ROBIN]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ROBIN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34360.html".into())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "teleport_out" => {
                if !prison::is_prisoner(ctx.world, ctx.player) {
                    let (x, y, z) = ADEN;
                    ctx.teleport_to(x, y, z);
                } else {
                    send_message(
                        ctx.world,
                        ctx.client_id,
                        "You cannot teleport while you are a prisoner.",
                    );
                }
            }
            "pay_marks" => {
                let amount = i64::from(ctx.world.cfg.prison.mark_release_amount);
                let marks = inventory::count_of(ctx.world, ctx.player, MARKS_OF_REPENTANCE);
                if marks == 0 || marks >= amount {
                    send_message(
                        ctx.world,
                        ctx.client_id,
                        "You don't have enough Mark of Repentance. Collect 100 and come back.",
                    );
                    return None;
                }
                if inventory::destroy_item_by_item_id(
                    ctx.world,
                    ctx.client_id,
                    ctx.player,
                    MARKS_OF_REPENTANCE,
                    amount,
                    true,
                ) {
                    prison::set_reputation(ctx.world, ctx.player, -135_000);
                    prison::process_freedom(ctx.world, ctx.player, false);
                }
            }
            "pay_lcoin" => {
                let count = ctx.world.cfg.prison.lcoin_release_amount;
                if inventory::count_of(ctx.world, ctx.player, LCOIN) < count {
                    send_message(
                        ctx.world,
                        ctx.client_id,
                        "You don't have enough L-Coins for this transaction.",
                    );
                    return None;
                }
                if inventory::destroy_item_by_item_id(
                    ctx.world,
                    ctx.client_id,
                    ctx.player,
                    LCOIN,
                    count,
                    true,
                ) {
                    prison::process_freedom(ctx.world, ctx.player, false);
                }
            }
            _ => {}
        }
        None
    }
}

pub struct UndergroundLabyrinthMonsters;

impl QuestScript for UndergroundLabyrinthMonsters {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "UndergroundLabyrinthMonsters"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/UndergroundLabyrinth"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        ctx.give_items(MARKS_OF_REPENTANCE, 1);
    }
}
