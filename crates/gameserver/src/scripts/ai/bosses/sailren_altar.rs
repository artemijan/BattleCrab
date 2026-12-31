//! The datapack htmls call this script by name (`Quest Sailren <event>`), so
//! the name must not change.

use crate::game_loop::npc::bosses::sailren::{self, STATUE};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const CUBIC: i32 = 32107;
const GAZKH: i32 = 8784;
/// Only these pages are handed back as asked; any other `.html` is no event.
const PAGES: [&str; 4] = [
    "32109-01.html",
    "32109-01a.html",
    "32109-02a.html",
    "32109-03a.html",
];

pub struct SailrenAltar;

impl QuestScript for SailrenAltar {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        sailren::SCRIPT
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Sailren"
    }
    fn start_npcs(&self) -> &[i32] {
        &[STATUE, CUBIC]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[STATUE, CUBIC]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[STATUE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("32109.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "ENTER" => {
                if let Some(refusal) = sailren::entry_refusal(ctx.world, ctx.player) {
                    return Some(refusal.to_string());
                }
                ctx.take_items(GAZKH, 1);
                let (leader, statue) = (ctx.player, ctx.npc);
                sailren::enter_party(ctx.world, leader, statue);
                None
            }
            "EXIT" => {
                let player = ctx.player;
                crate::game_loop::combat::death::teleport_to_town(ctx.world, player, 0);
                None
            }
            e if PAGES.contains(&e) => Some(e.to_string()),
            _ => None,
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if npc == 0 || ctx.is_oid_dead(npc) {
            return;
        }
        if event == sailren::ANIMATION {
            ctx.npc_do_cast(npc, npc, sailren::CINEMATIC_SKILL);
            ctx.add_timer(sailren::ANIMATION, sailren::ANIMATION_MS, npc, 0);
        } else if let Some(step) = event
            .strip_prefix(sailren::CAMERA)
            .and_then(|s| s.parse::<usize>().ok())
            && let Some(delay) = sailren::intro_shot(ctx.world, npc, step)
        {
            ctx.add_timer(&format!("{}{}", sailren::CAMERA, step + 1), delay, npc, 0);
        }
    }
}
