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

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::olympiad_daily;

pub const QUEST_NAME: &str = "Q00551_OlympiadStarter";

const MANAGER: i32 = 31688;
// Items
const CERT_3: i32 = 17238;
const CERT_5: i32 = 17239;
const CERT_10: i32 = 17240;
const MATCHES: &str = "matches";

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
        olympiad_daily::press(ctx, &[CERT_3, CERT_5], event)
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
        Some(olympiad_daily::talk(
            ctx,
            &[CERT_3, CERT_5, CERT_10],
            's',
            |_| true,
        ))
    }
}
