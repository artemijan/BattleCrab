//! Olympiad Starter (551) — port of
//! `dist/game/data/scripts/quests/Q00551_OlympiadStarter/`: the Grand
//! Olympiad Manager's daily for nobles of level 75 and up. Each match fought,
//! won or lost, counts; the third, fifth and tenth bring a certificate, and
//! the certificates trade for Olympiad chests and Medals of Glory.
//!
//! Java's `onOlympiadLose` override is never called (nothing raises it); the
//! match-result listener counts both sides. F176: the start button checks
//! nothing, and pressed again it restarted the quest; the port checks level
//! and nobility and starts once.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use data::model::quest::state;

pub const QUEST_NAME: &str = "Q00551_OlympiadStarter";

const MANAGER: i32 = 31688;
// Items
const CERT_3: i32 = 17238;
const CERT_5: i32 = 17239;
const CERT_10: i32 = 17240;
const OLY_CHEST: i32 = 17169;
const MEDAL_OF_GLORY: i32 = 21874;
pub(in crate::scripts) const MIN_LEVEL: i32 = 75;
const MATCHES: &str = "matches";

/// Level 75 and noble: the manager's entry check for 551 and 553.
pub(in crate::scripts) fn qualifies(ctx: &QuestCtx) -> bool {
    ctx.player_level() >= MIN_LEVEL && ctx.is_noble()
}

pub struct Q00551OlympiadStarter;

impl QuestScript for Q00551OlympiadStarter {
    fn id(&self) -> i32 {
        551
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00551_OlympiadStarter"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MANAGER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MANAGER]
    }
    fn quest_items(&self) -> &[i32] {
        &[CERT_3, CERT_5, CERT_10]
    }
    fn handles_olympiad_results(&self) -> bool {
        true
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "31688-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if !qualifies(ctx) {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31688-04.html" => {
                let count = ctx.quest_items_count(CERT_3) + ctx.quest_items_count(CERT_5);
                if count == 0 {
                    return Some(ctx.no_quest_html());
                }
                ctx.give_items(OLY_CHEST, count);
                if count == 2 {
                    ctx.give_items(MEDAL_OF_GLORY, 3);
                }
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => {}
        }
        Some(event.to_string())
    }

    fn on_olympiad_match_result(&self, ctx: &mut QuestCtx, _won: Option<bool>) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        let matches = ctx.get_int(MATCHES) + 1;
        let cert = match matches {
            3 => Some(CERT_3),
            5 => Some(CERT_5),
            10 => Some(CERT_10),
            _ => None,
        };
        if let Some(cert) = cert
            && ctx.quest_items_count(cert) == 0
        {
            ctx.give_items(cert, 1);
        }
        ctx.set_var(MATCHES, matches.to_string());
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if !qualifies(ctx) {
            return Some("31688-00.htm".to_string());
        }
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("31688-05.html".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        if ctx.is_created() {
            return Some("31688-01.htm".to_string());
        }
        let count = ctx.quest_items_count(CERT_3)
            + ctx.quest_items_count(CERT_5)
            + ctx.quest_items_count(CERT_10);
        if count == 3 {
            ctx.give_items(OLY_CHEST, 4);
            ctx.give_items(MEDAL_OF_GLORY, 5);
            ctx.exit_quest_type(QuestType::Daily, true);
            return Some("31688-04.html".to_string());
        }
        Some(format!("31688-s{count}.html"))
    }
}
