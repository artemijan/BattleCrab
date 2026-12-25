//! Black Atelia Research (817) — port of
//! `dist/game/data/scripts/quests/Q00817_BlackAteliaResearch/`: Black atelia
//! powder off the commanders of Atelia Fortress for Kaysia, again and again,
//! from 101 after "Deep Inside Atelia Fortress". F176 on the start button.
//! F237: the reward button paid at any step, and the powder went to the
//! killer, whoever of the party the quest was counted for.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KAYSYA: i32 = 34051;
const BOSS: [i32; 3] = [23603, 23604, 26128];
const BLACK_ATELIA_POWDER: i32 = 46145;
const HARDENER_POUCH_R: i32 = 32779;
const MIN_LEVEL: i32 = 101;

pub struct Q00817BlackAteliaResearch;

impl QuestScript for Q00817BlackAteliaResearch {
    fn id(&self) -> i32 {
        817
    }

    fn name(&self) -> &'static str {
        "Q00817_BlackAteliaResearch"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00817_BlackAteliaResearch"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KAYSYA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KAYSYA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &BOSS
    }

    fn quest_items(&self) -> &[i32] {
        &[BLACK_ATELIA_POWDER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10841_DeepInsideAteliaFortress"))
        .then(|| "34051-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34051-02.htm" | "34051-03.htm" => {}
            "34051-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34051-07.html" if ctx.is_cond(2) => {
                ctx.give_items(HARDENER_POUCH_R, 1);
                ctx.add_exp_and_sp(3_631_150_845, 8_714_700);
                ctx.exit_quest(true, true);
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
            (_, _) if ctx.is_created() => "34051-01.htm",
            (_, 1) if ctx.is_started() => "34051-05.html",
            // Java `onTalk`: the reward page wants the powder too.
            (_, 2) if ctx.is_started() && ctx.quest_items_count(BLACK_ATELIA_POWDER) > 0 => {
                "34051-06.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(1, 5) {
            return;
        }
        if ctx.give_item_randomly_without_npc(BLACK_ATELIA_POWDER, 1, 1, 0.6, true) {
            ctx.set_cond(2, true);
        }
    }
}
