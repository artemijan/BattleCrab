use crate::game_loop::quests::tables::{
    Cond::{Finished, Levels, Mage, Race},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q10793_save_the_souls::{ERTHEIA, MAX_LEVEL, MIN_LEVEL};

pub const QUEST_NAME: &str = "Q10794_InvestigateTheForest";

const HATUBA: i32 = 33849;
const TOMBSTONE: i32 = 31531;
const MONSTERS: [i32; 28] = [
    21562, 21563, 21564, 21565, 21566, 21567, 21568, 21570, 21571, 21572, 21573, 21574, 21576,
    21578, 21579, 21580, 21581, 21582, 21583, 21585, 21586, 21587, 21588, 21590, 21593, 21596,
    21597, 21599,
];
const OLD_JEWELRY_BOX: i32 = 39725;
const KILL_COUNT: &str = "KillCount";
const KILL_THE_UNDEAD_NEAR_THE_CURSED_VILLAGE: (i32, bool) = (579_411, true);

const START: &[StartRule] = &[
    (Race(ERTHEIA), "33849-00.htm"),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33849-01.htm"),
    (Mage, "33849-01.htm"),
    (
        Finished(crate::scripts::quests::q10793_save_the_souls::QUEST_NAME),
        "restriction.html",
    ),
];

pub struct Q10794InvestigateTheForest;

impl Q10794InvestigateTheForest {
    fn tombstone_ready(ctx: &QuestCtx) -> bool {
        ctx.get_int(KILL_COUNT) >= 100 && ctx.quest_items_count(OLD_JEWELRY_BOX) < 1
    }
}

impl QuestScript for Q10794InvestigateTheForest {
    fn id(&self) -> i32 {
        10794
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10794_InvestigateTheForest"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HATUBA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HATUBA, TOMBSTONE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[OLD_JEWELRY_BOX]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33849-03.htm" | "33849-04.htm" => {}
            "33849-05.htm" => {
                ctx.accept_quest()?;
            }
            "31531-02.html"
                if ctx.npc_id == TOMBSTONE
                    && ctx.is_started()
                    && ctx.is_cond(1)
                    && Self::tombstone_ready(ctx) =>
            {
                ctx.give_items(OLD_JEWELRY_BOX, 1);
                ctx.set_cond(2, false);
                ctx.set_cond(4, true);
            }
            "33849-08.html" if ctx.is_started() && ctx.is_cond(4) => {
                ctx.take_items(OLD_JEWELRY_BOX, -1);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(93_856_309, 4072);
                }
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            html = "33849-02.htm".to_string();
        } else if ctx.is_started() {
            if ctx.npc_id == HATUBA {
                html = if ctx.is_cond(1) {
                    "33849-06.html"
                } else {
                    "33849-07.html"
                }
                .to_string();
            } else if Self::tombstone_ready(ctx) {
                html = "31531-01.html".to_string();
            }
        } else {
            html = ctx.already_completed_html();
        }
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if kills::under_way_at(ctx, 1) {
            kills::count_kill(ctx, KILL_COUNT, 100, 1);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_begun(ctx, 1, KILL_THE_UNDEAD_NEAR_THE_CURSED_VILLAGE, KILL_COUNT)
    }
}
