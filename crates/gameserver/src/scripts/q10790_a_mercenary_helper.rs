//! A Mercenary Helper (10790) — port of
//! `dist/game/data/scripts/quests/Q10790_AMercenaryHelper/`: Dokara has an
//! Ertheia Marauder kill three hundred stakatos in the Swamp of Screams. There
//! is no completed-quest condition, in Java or here. F176: the start button
//! checks nothing; the port checks level, race and class. F194: any other
//! button paid out at the last step and showed its page at any other; the port
//! pays only on the reward button.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10790_AMercenaryHelper";

const DOKARA: i32 = 33847;
const MONSTERS: [i32; 12] = [
    21508, // Splinter Stakato
    21509, // Splinter Stakato Worker
    21510, // Splinter Stakato Soldier
    21511, // Splinter Stakato Drone
    21512, // Splinter Stakato Drone
    21513, // Needle Stakato
    21514, // Needle Stakato Worker
    21515, // Needle Stakato Soldier
    21516, // Needle Stakato Drone
    21517, // Needle Stakato Drone
    21518, // Frenzied Stakato Soldier
    21519, // Frenzied Stakato Drone
];
pub(super) const MIN_LEVEL: i32 = 65;
pub(super) const MAX_LEVEL: i32 = 70;
pub(super) const ERTHEIA: i32 = 6;
/// `PlayerClass.MARAUDER`.
pub(super) const MARAUDER: i32 = 184;
const KILL_COUNT: &str = "KillCounts";
const KILL_STAKATOS: i32 = 579011;

/// Level, race and class — the start conditions 10790 and 10791 share.
pub(super) fn marauder_start_condition_html(ctx: &mut QuestCtx) -> Option<String> {
    if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "no_level.html") {
        return Some(html);
    }
    if ctx.player_race() != ERTHEIA {
        return Some("noErtheia.html".to_string());
    }
    (ctx.player_class_id() != MARAUDER).then(|| "no_quest.html".to_string())
}

pub struct Q10790AMercenaryHelper;

impl QuestScript for Q10790AMercenaryHelper {
    fn id(&self) -> i32 {
        10790
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10790_AMercenaryHelper"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DOKARA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DOKARA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        marauder_start_condition_html(ctx)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "33847-02.htm" | "33847-03.htm" => {}
            "33847-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33847-07.html"
                if ctx.is_started() && ctx.is_cond(2) && ctx.player_level() >= MIN_LEVEL =>
            {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(134158421, 226);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33847-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33847-05.html"
            } else {
                "33847-06.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let count = ctx.get_int(KILL_COUNT) + 1;
        ctx.set_var(KILL_COUNT, count.to_string());
        if count >= 300 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let count = ctx.get_int(KILL_COUNT);
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) || count == 0 {
            return Vec::new();
        }
        vec![(KILL_STAKATOS, true, count)]
    }
}
