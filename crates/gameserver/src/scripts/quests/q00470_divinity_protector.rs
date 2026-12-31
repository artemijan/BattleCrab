use crate::game_loop::quests::tables::{Cond::Levels, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::adventurer_daily_hunt::{self, ADVENTURER};
use data::model::quest::state;

const AGRIPEL: i32 = 31348;
const MONSTERS: [i32; 20] = [
    21520, 21521, 21523, 21524, 21526, 21542, 21543, 21527, 21529, 21541, 21530, 21532, 21533,
    21535, 21536, 21545, 21546, 21537, 21539, 21544,
];
const ASH: i32 = 19489;
const MIN_LEVEL: i32 = 60;
const MAX_LEVEL: i32 = 64;

const START: &[StartRule] = &[(Levels(MIN_LEVEL, MAX_LEVEL), "")];

pub struct Q00470DivinityProtector;

impl QuestScript for Q00470DivinityProtector {
    fn id(&self) -> i32 {
        470
    }
    fn name(&self) -> &'static str {
        "Q00470_DivinityProtector"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00470_DivinityProtector"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADVENTURER, AGRIPEL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[ASH]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        adventurer_daily_hunt::on_event(self, ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let adventurer = ctx.npc_id == ADVENTURER;
        if ctx.is_completed() && adventurer && ctx.is_now_available() {
            ctx.set_state(state::CREATED);
        }
        let page = if ctx.is_created() {
            adventurer.then_some("32327-01.htm")
        } else if !ctx.is_started() {
            None
        } else if ctx.is_cond(1) {
            Some(if adventurer {
                "32327-05.html"
            } else {
                "31348-01.html"
            })
        } else if !ctx.is_cond(2) {
            None
        } else if adventurer {
            Some("32327-06.html")
        } else {
            adventurer_daily_hunt::pay(ctx, MIN_LEVEL, 194_000, (1_879_400, 451));
            Some("31348-02.html")
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect_without_npc(ctx, 1, (ASH, 20, 0.20), false);
    }
}
