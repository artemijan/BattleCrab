//! Merlot — port of `ai/areas/HuntersVillage/Merlot`: trades an Atelia
//! Crystal for a Dimensional Coin and SP and sends level 99 players to the
//! dimensional raid's gathering point.
//!
//! Java bug, fixed: Java only looks for the crystal ("exchange an Atelia
//! Crystal for a Dimensional Coin") and never takes it, so one crystal paid out
//! coins and SP without end. Here each exchange costs the crystal.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const MERLOT: i32 = 34018;
const ATELIA_CRYSTAL: i32 = 45610;
const DIMENSIONAL_COIN: i32 = 45941;
const MIN_LEVEL: i32 = 99;
const DIMENSIONAL_RAID: (i32, i32, i32) = (116_503, 75392, -2712);

pub struct Merlot;

impl QuestScript for Merlot {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Merlot"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/HuntersVillage/Merlot"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MERLOT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MERLOT]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[MERLOT]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34018.htm".into())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "34018-2.htm" | "34018-3.htm" => Some(event.into()),
            "give_coin" => {
                if !ctx.take_items(ATELIA_CRYSTAL, 1) {
                    return Some("34018-5.htm".into());
                }
                ctx.give_items(DIMENSIONAL_COIN, 1);
                ctx.add_exp_and_sp(0, 14_000_000);
                ctx.play_sound(quest_sounds::ITEMGET);
                None
            }
            "dimensional_raid" => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some("34018-1.htm".into());
                }
                let (x, y, z) = DIMENSIONAL_RAID;
                ctx.teleport_to(x, y, z);
                None
            }
            _ => None,
        }
    }
}
