//! Shilen's Stone Statue (32109) and the Teleport Cube (32107) — the player
//! side of Sailren (`ai/bosses/Sailren`). The Statue admits a Gazkh-bearing
//! party leader into the wave fight ([`sailren`]); the cube
//! sends survivors home. The dist htmls point their buttons at `Quest Sailren
//! <event>`, so this script's **name is load-bearing**.

use crate::game_loop::npc::bosses::sailren::{self, STATUE};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const CUBIC: i32 = 32107;
/// Gazkh — the entry ticket, consumed on a successful start.
const GAZKH: i32 = 8784;
/// The pages `onEvent` hands back as they are; any other `.html` is no event.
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
        // Only the statue: the cube shows `html/default/32107.htm`, whose
        // button is `EXIT`.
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
                // Refused? Show the reason. Otherwise take the Gazkh and let the
                // leader's nearby party in (the wave arms 60 s later).
                if let Some(refusal) = sailren::entry_refusal(ctx.world, ctx.player) {
                    return Some(refusal.to_string());
                }
                ctx.take_items(GAZKH, 1);
                let (leader, statue) = (ctx.player, ctx.npc);
                sailren::enter_party(ctx.world, leader, statue);
                None
            }
            "EXIT" => {
                // `teleToLocation(TeleportWhereType.TOWN)`: the nearest town.
                let player = ctx.player;
                crate::game_loop::combat::death::teleport_to_town(ctx.world, player, 0);
                None
            }
            // The static requirement/method pages the Statue menu links to.
            e if PAGES.contains(&e) => Some(e.to_string()),
            _ => None,
        }
    }

    /// The intro: the pivot's 5090 every 2 s, and the shots `CAMERA_1` ..
    /// `CAMERA_6`. Both end with the pivot.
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
