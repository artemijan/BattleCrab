//! The Dwarven Nightmare Continues (759) — port of
//! `dist/game/data/scripts/quests/Q00759_TheDwarvenNightmareContinues/`:
//! Trasken for Daichir, once a day. F176 on the start button. F231: it waited
//! for the death of Istina (29195), not Trasken's; the page that pays never
//! showed; and only those within 1500 of him counted, so whoever had just
//! destroyed his heart could be left out.

use crate::game_loop::npc::bosses::grand_boss::TRASKEN;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::ai::bosses::trasken::raid;
use data::model::quest::state;

const DAICHIR: i32 = 30537;
const MIN_LEVEL: i32 = 98;
const REWARDS: [i32; 18] = [
    17623, // Earth Wyrm Heart Ring
    35389, 35390, 35391, 35392, 35393, 35394, 35395, 35396, 35397, 35398,
    35399, // Blessed Amaranthine fragments
    9552, 9553, 9554, 9555, 9556, 9557, // Elemental crystals
];

pub struct Q00759TheDwarvenNightmareContinues;

impl QuestScript for Q00759TheDwarvenNightmareContinues {
    fn id(&self) -> i32 {
        759
    }
    fn name(&self) -> &'static str {
        "Q00759_TheDwarvenNightmareContinues"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00759_TheDwarvenNightmareContinues"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DAICHIR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DAICHIR]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[TRASKEN]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "daichir_priest_of_earth_q0759_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "daichir_priest_of_earth_q0759_05.htm"
            | "daichir_priest_of_earth_q0759_06.htm"
            | "daichir_priest_of_earth_q0759_10.htm"
            | "daichir_priest_of_earth_q0759_11.htm"
            | "daichir_priest_of_earth_q0759_14.htm" => {}
            "daichir_priest_of_earth_q0759_08.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "daichir_priest_of_earth_q0759_16.htm" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let reward = REWARDS[ctx.roll(REWARDS.len() as i32) as usize];
                ctx.exit_quest_type(QuestType::Daily, true);
                ctx.give_items(reward, 1);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("daichir_priest_of_earth_q0759_03.htm".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = if ctx.is_created() {
            "daichir_priest_of_earth_q0759_01.htm"
        } else if ctx.is_cond(2) {
            "daichir_priest_of_earth_q0759_15.htm"
        } else {
            "daichir_priest_of_earth_q0759_09.htm"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        for player in raid(ctx.world) {
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.set_cond(2, true);
            }
        }
    }
}
