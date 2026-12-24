//! Relationships Befitting Of The Status (10820) — port of
//! `dist/game/data/scripts/quests/Q10820_RelationshipsBefittingOfTheStatus/`:
//! a citrine pendant made by a Warsmith for Maestro Ishuma's certificate,
//! once, from 99 while Lionel's second test is on. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ISHUMA: i32 = 32615;
const CITRINE_PENDANT: i32 = 45640;
const CITRINE_PENDANT_FRAGMENT: i32 = 45639;
const CITRINE_PENDANT_RECIPE: i32 = 45643;
const DAICHIR_SERTIFICATE: i32 = 45628;
const OLYMPIAD_MANAGER_CERTIFICATE: i32 = 45629;
const SIR_KRISTOF_RODEMAI_CERTIFICATE: i32 = 45631;
const ISHUMA_CERTIFICATE: i32 = 45630;
const ETERNAL_ARMOR_CRAFTING_PACK: i32 = 39324;
const MIN_LEVEL: i32 = 99;

const MAIN: &str = "Q10817_ExaltedOneWhoOvercomesTheLimit";
pub struct Q10820RelationshipsBefittingOfTheStatus;

impl QuestScript for Q10820RelationshipsBefittingOfTheStatus {
    fn id(&self) -> i32 {
        10820
    }

    fn name(&self) -> &'static str {
        "Q10820_RelationshipsBefittingOfTheStatus"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10820_RelationshipsBefittingOfTheStatus"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ISHUMA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ISHUMA]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            CITRINE_PENDANT,
            CITRINE_PENDANT_FRAGMENT,
            CITRINE_PENDANT_RECIPE,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("32615-02.html".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("32615-03.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32615-04.htm" => {}
            "32615-07.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(CITRINE_PENDANT_RECIPE, 1);
                    ctx.give_items(CITRINE_PENDANT_FRAGMENT, 10);
                }
            }
            "32615-05.htm" => {
                if !ctx.is_in_category("WARSMITH_GROUP") {
                    return Some("32615-06.htm".to_string());
                }
            }
            "32615-09.html" if ctx.is_cond(1) => {
                ctx.give_items(CITRINE_PENDANT_RECIPE, 1);
            }
            "32615-10.html" if ctx.is_cond(1) => {
                ctx.give_items(CITRINE_PENDANT_FRAGMENT, 10);
            }
            "32615-12.html" if ctx.is_cond(1) && (ctx.quest_items_count(CITRINE_PENDANT) > 0) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let last = [
                    DAICHIR_SERTIFICATE,
                    OLYMPIAD_MANAGER_CERTIFICATE,
                    SIR_KRISTOF_RODEMAI_CERTIFICATE,
                ]
                .iter()
                .all(|&item| ctx.quest_items_count(item) > 0);
                ctx.take_items(CITRINE_PENDANT, -1);
                ctx.give_items(ETERNAL_ARMOR_CRAFTING_PACK, 1);
                ctx.give_items(ISHUMA_CERTIFICATE, 1);
                ctx.exit_quest(false, true);
                if last {
                    return Some("32615-13.html".to_string());
                }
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
            (_, _) if ctx.is_created() => "32615-01.htm",
            (_, _) if ctx.is_started() && (ctx.quest_items_count(CITRINE_PENDANT) > 0) => {
                "32615-11.html"
            }
            (_, _) if ctx.is_started() => "32615-08.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
