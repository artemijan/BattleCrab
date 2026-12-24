//! In Search of an Ancient Giant (10775) — port of
//! `dist/game/data/scripts/quests/Q10775_InSearchOfAnAncientGiant/`: Rombel
//! sends an Ertheia after forty Energies of Regeneration in Cruma Tower,
//! for Belkadhi.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10775_InSearchOfAnAncientGiant";

const BELKADHI: i32 = 30485;
const ROMBEL: i32 = 30487;
const MONSTERS: [i32; 9] = [
    20221, // Perum
    20753, // Dark Lord
    20754, // Dark Knight
    21040, // Soldier of Darkness
    21037, // Ossiud
    21038, // Liangma
    23153, // Achelando
    23154, // Styrindo
    23155, // Ashende
];
const ENERGY_OF_REGENERATION: i32 = 39715;

const MIN_LEVEL: i32 = 46;
const ERTHEIA: i32 = 6;

pub struct Q10775InSearchOfAnAncientGiant;

impl QuestScript for Q10775InSearchOfAnAncientGiant {
    fn id(&self) -> i32 {
        10775
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10775_InSearchOfAnAncientGiant"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ROMBEL]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ROMBEL, BELKADHI]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[ENERGY_OF_REGENERATION]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_race() != ERTHEIA || ctx.player_level() < MIN_LEVEL)
            .then(|| "30487-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30487-02.htm" | "30487-03.htm" | "30487-04.htm" | "30485-02.html"
            | "30485-03.html" => {}
            "30487-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30485-04.html" => {
                if ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(10526523, 1066);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_cond(1) {
            ctx.give_items(ENERGY_OF_REGENERATION, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
            if ctx.quest_items_count(ENERGY_OF_REGENERATION) >= 40 {
                ctx.set_cond(2, true);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.npc_id == ROMBEL {
            if ctx.is_created() {
                Some("30487-01.htm")
            } else if ctx.is_started() {
                ctx.is_cond(1).then_some("30487-06.html")
            } else {
                return Some(ctx.already_completed_html());
            }
        } else {
            (ctx.is_started() && ctx.is_cond(2)).then_some("30485-01.html")
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
