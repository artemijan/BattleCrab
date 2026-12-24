//! Embryo Stronghold Raid (10423) — port of
//! `dist/game/data/scripts/quests/Q10423_EmbryoStrongholdRaid/`: thirty
//! officers of the Embryo in their stronghold for Erda, once, from 100. F176
//! on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const ERDA: i32 = 34319;
const MOBS: [i32; 31] = [
    26199, 26200, 26201, 26202, 26203, 26204, 26205, 26206, 26207, 26208, 26209, 26210, 26211,
    26212, 26213, 26214, 26215, 26216, 26217, 26218, 26219, 26220, 26221, 26222, 26223, 26224,
    26225, 26226, 26227, 26228, 26229,
];
const SUPERIOR_GIANTS_CODEX: i32 = 46151;
const MIN_LEVEL: i32 = 100;
const DEFEAT_EMBRYO_OFFICER: i32 = 542305;

const KILLED: &str = "killed_26199";
pub struct Q10423EmbryoStrongholdRaid;

impl QuestScript for Q10423EmbryoStrongholdRaid {
    fn id(&self) -> i32 {
        10423
    }

    fn name(&self) -> &'static str {
        "Q10423_EmbryoStrongholdRaid"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10423_EmbryoStrongholdRaid"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ERDA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ERDA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34319-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34319-02.htm" | "34319-03.htm" | "34319-07.html" => {}
            "34319-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34319-08.html" if ctx.is_cond(2) => {
                ctx.give_items(SUPERIOR_GIANTS_CODEX, 1);
                ctx.add_exp_and_sp(29_682_570_651, 71_108_570);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34319-01.htm",
            (_, 1) if ctx.is_started() => "34319-05.html",
            (_, _) if ctx.is_started() => "34319-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= 30 {
            ctx.set_cond(2, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(DEFEAT_EMBRYO_OFFICER, true, ctx.get_int(KILLED))]
    }
}
