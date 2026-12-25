//! Handy's Block Checker's Entrance Managers (32521–32524) — the first talk of
//! `ai/areas/FantasyIsle/HandysBlockCheckerEvent`, which registers the player
//! for that arena. The rest is `game_loop::events::block_checker`.

use crate::game_loop::events::block_checker;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const MANAGERS: [i32; 4] = [
    block_checker::MANAGER_1,
    block_checker::MANAGER_1 + 1,
    block_checker::MANAGER_1 + 2,
    block_checker::MANAGER_1 + 3,
];

pub struct HandysBlockChecker;

impl QuestScript for HandysBlockChecker {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "HandysBlockCheckerEvent"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/FantasyIsle"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &MANAGERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        // `EnableBlockCheckerEvent=false`: Java never loads the script, so the
        // managers show their own chat window (`Npc.showChatWindow`).
        if !ctx.world.cfg.general.enable_block_checker_event {
            ctx.show_npc_chat_window();
            return None;
        }
        let npc_id = ctx.npc_id;
        block_checker::on_manager_first_talk(ctx.world, ctx.player, npc_id);
        None
    }
}
