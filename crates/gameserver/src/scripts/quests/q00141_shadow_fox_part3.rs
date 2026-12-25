//! Shadow Fox - 3 (141) — port of
//! `dist/game/data/scripts/quests/Q00141_ShadowFoxPart3/`: Natools wants
//! thirty of the Predecessor's Reports.
//!
//! F169: a kill credits a random party member on cond 2 but Java gives the
//! report to the killer and moves the member's cond by the killer's count;
//! here both are the member's.
//! F170: the buttons that skip the hunt and pay the reward work at any step;
//! here only at cond 3 and cond 4.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00141_ShadowFoxPart3";

const NATOOLS: i32 = 30894;
// Monsters and their report chance.
const MOBS: [(i32, i32); 3] = [
    (20135, 53),  // Alligator
    (20791, 100), // Crokian Warrior
    (20792, 92),  // Farhite
];
const MOB_IDS: [i32; 3] = [MOBS[0].0, MOBS[1].0, MOBS[2].0];
const PREDECESSORS_REPORT: i32 = 10350;

const MIN_LEVEL: i32 = 37;
const MAX_REWARD_LEVEL: i32 = 42;
const REPORT_COUNT: i64 = 30;

pub struct Q00141ShadowFoxPart3;

impl QuestScript for Q00141ShadowFoxPart3 {
    fn id(&self) -> i32 {
        141
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00141_ShadowFoxPart3"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NATOOLS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NATOOLS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOB_IDS
    }
    fn quest_items(&self) -> &[i32] {
        &[PREDECESSORS_REPORT]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        match event {
            "30894-05.html" | "30894-10.html" | "30894-11.html" | "30894-12.html"
            | "30894-13.html" | "30894-14.html" | "30894-16.html" | "30894-17.html"
            | "30894-19.html" | "30894-20.html" => {}
            "30894-03.htm" => {
                if !ctx.is_created()
                    || ctx.player_level() < MIN_LEVEL
                    || !ctx.other_quest_completed(
                        crate::scripts::quests::q00140_shadow_fox_part2::QUEST_NAME,
                    )
                {
                    return None;
                }
                ctx.start_quest();
            }
            // J, fixed: Java takes 06 and 15 at any step (06 sent a finished
            // hunt back to the start) and 18 before the reports were handed in.
            "30894-06.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "30894-15.html" if ctx.is_cond(3) && ctx.get_int("talk") == 1 => {
                ctx.set_var("talk", "2");
            }
            "30894-18.html" if ctx.is_cond(3) && ctx.get_int("talk") == 2 => {
                ctx.set_cond(4, true);
                ctx.unset("talk");
            }
            "30894-21.html" if ctx.is_cond(4) => {
                ctx.give_adena(88888, true);
                if ctx.player_level() <= MAX_REWARD_LEVEL {
                    ctx.add_exp_and_sp(278005, 17058);
                }
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member_on_cond(2) {
            return;
        }
        let chance = MOBS
            .iter()
            .find(|(id, _)| *id == ctx.npc_id)
            .map_or(0, |m| m.1);
        if ctx.roll(100) < chance {
            ctx.give_items(PREDECESSORS_REPORT, 1);
            if ctx.quest_items_count(PREDECESSORS_REPORT) >= REPORT_COUNT {
                ctx.set_cond(3, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_created() {
            let page = if ctx.player_level() < MIN_LEVEL {
                "30894-02.htm"
            } else if ctx
                .other_quest_completed(crate::scripts::quests::q00140_shadow_fox_part2::QUEST_NAME)
            {
                "30894-01.htm"
            } else {
                "30894-00.html"
            };
            return Some(page.to_string());
        }
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match ctx.cond() {
            1 => "30894-04.html",
            2 => "30894-07.html",
            3 => match ctx.get_int("talk") {
                1 => "30894-09.html",
                2 => "30894-16.html",
                _ => {
                    ctx.take_items(PREDECESSORS_REPORT, -1);
                    ctx.set_var("talk", "1");
                    "30894-08.html"
                }
            },
            4 => "30894-19.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
