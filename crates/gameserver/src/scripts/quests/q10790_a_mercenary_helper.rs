use crate::game_loop::quests::tables::{
    Cond::{Class, Levels, Race},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quest_kinds::talk;

pub const QUEST_NAME: &str = "Q10790_AMercenaryHelper";

const DOKARA: i32 = 33847;
const MONSTERS: [i32; 12] = [
    21508, 21509, 21510, 21511, 21512, 21513, 21514, 21515, 21516, 21517, 21518, 21519,
];
pub(in crate::scripts) const MIN_LEVEL: i32 = 65;
pub(in crate::scripts) const MAX_LEVEL: i32 = 70;
pub(in crate::scripts) const ERTHEIA: i32 = 6;
pub(in crate::scripts) const MARAUDER: i32 = 184;
const KILL_COUNT: &str = "KillCounts";
const KILL_STAKATOS: (i32, bool) = (579_011, true);

const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "no_level.html"),
    (Race(ERTHEIA), "noErtheia.html"),
    (Class(MARAUDER), "no_quest.html"),
];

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

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "33847-02.htm" | "33847-03.htm" => {}
            "33847-04.htm" => {
                ctx.accept_quest()?;
            }
            "33847-07.html"
                if ctx.is_started() && ctx.is_cond(2) && ctx.player_level() >= MIN_LEVEL =>
            {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(134_158_421, 226);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond(ctx, "33847-01.htm", "33847-05.html", "33847-06.html")
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::count_kill_at(ctx, 1, KILL_COUNT, 300);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, KILL_STAKATOS, KILL_COUNT)
    }
}
