//! Purgatory Volvere (10372) — port of
//! `dist/game/data/scripts/quests/Q10372_PurgatoryVolvere/`: after 10371,
//! Gerkenshtein wants ten Succubus Essences from the Bloody Succubi, and
//! sends his report to Andrei, who pays fifteen of the attribute stone the
//! player picks. F176: the start button checks nothing; the port checks
//! level, 10371 and class. F200: the report button worked from any step,
//! skipping the essences, and Andrei's reward button gave fifteen of
//! whatever item id the bypass named; the port takes the report at step 2
//! and pays only the six stones the page offers. The level refusal named
//! `no_level.html`, not in the folder; the port shows `no_level.htm`.
//! Round 7b: the report step goes through cond 0, as Java's does.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10372_PurgatoryVolvere";

const GERKENSHTEIN: i32 = 33648;
const ANDREI: i32 = 31292;
const BLOODY_SUCCUBUS: i32 = 23185;
const SUCCUBUS_ESSENCE: i32 = 34766;
const GERKENSHTEINS_REPORT: i32 = 34767;
/// The stones `31292-03.html` offers (`giveReward_<id>`).
const STONES: [i32; 6] = [9552, 9553, 9554, 9555, 9556, 9557];
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 81;

pub struct Q10372PurgatoryVolvere;

impl QuestScript for Q10372PurgatoryVolvere {
    fn id(&self) -> i32 {
        10372
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10372_PurgatoryVolvere"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GERKENSHTEIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GERKENSHTEIN, ANDREI]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BLOODY_SUCCUBUS]
    }
    fn quest_items(&self) -> &[i32] {
        &[SUCCUBUS_ESSENCE, GERKENSHTEINS_REPORT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(page) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "no_level.htm") {
            return Some(page);
        }
        (!ctx.other_quest_completed(crate::scripts::quests::q10371_grasp_thy_power::QUEST_NAME))
            .then(|| "restriction.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "33648-02.htm" | "33648-03.htm" | "31292-02.html" | "31292-03.html" => {}
            "33648-04.htm" => {
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || !ctx.is_in_category("FOURTH_CLASS_GROUP")
                {
                    return None;
                }
                ctx.start_quest();
            }
            "33648-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.take_items(SUCCUBUS_ESSENCE, -1);
                ctx.give_items(GERKENSHTEINS_REPORT, 1);
                // Through 0, as Java does: the quest log's step flags
                // (`__compltdStateFlags`) come from that jump.
                ctx.set_cond(0, false);
                ctx.set_cond(3, true);
            }
            _ => {
                let stone = event
                    .strip_prefix("giveReward_")?
                    .parse::<i32>()
                    .ok()
                    .filter(|id| STONES.contains(id))?;
                if !ctx.is_started() || !ctx.is_cond(3) {
                    return None;
                }
                ctx.add_exp_and_sp(23009000, 5522);
                ctx.take_items(GERKENSHTEINS_REPORT, -1);
                ctx.give_items(stone, 15);
                ctx.exit_quest(false, true);
                return Some("31292-04.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            Some("complete.htm")
        } else if ctx.is_created() {
            (ctx.npc_id == GERKENSHTEIN).then(|| {
                if ctx.is_in_category("FOURTH_CLASS_GROUP") {
                    "33648-01.htm"
                } else {
                    "complete.htm"
                }
            })
        } else if ctx.npc_id == GERKENSHTEIN {
            match ctx.cond() {
                1 => Some("33648-05.html"),
                2 => Some("33648-06.html"),
                3 => Some("33648-07.html"),
                _ => None,
            }
        } else {
            (ctx.is_cond(3) && ctx.quest_items_count(GERKENSHTEINS_REPORT) > 0)
                .then_some("31292-01.html")
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(SUCCUBUS_ESSENCE, 1, 10, 0.2, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
