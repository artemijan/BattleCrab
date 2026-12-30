//! Mentor Guide AI: the NPC half of `ai/others/MentorGuide`. The Mentor Guide
//! (33587) explains mentoring and trades a Mentee Certificate for 40 Diplomas.
//! The script's listeners live in `crate::game_loop::social::mentoring`.
//!
//! Java's `onEvent` also runs `REMOVE_BUFFS <mentorId>`, the timer fired when
//! a mentor logs out. Here that timer is its own task, and the bypass does not
//! reach it, so a player cannot strip someone else's mentees of their buffs by
//! sending it (F111).

use crate::game_loop::quests::{QuestCtx, QuestScript};

const MENTOR_GUIDE: i32 = 33587;
const MENTEE_CERT: i32 = 33800;
const DIPLOMA: i32 = 33805;
const MAX_LEVEL: i32 = 85;
/// The pages the guide's buttons open. Java answers with whatever it is asked
/// for.
const PAGES: [&str; 6] = [
    "33587-01.htm",
    "33587-02.htm",
    "33587-03.htm",
    "33587-05.htm",
    "33587-06.htm",
    "33587-07.htm",
];

pub struct MentorGuide;

impl QuestScript for MentorGuide {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "MentorGuide"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/MentorGuide"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MENTOR_GUIDE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MENTOR_GUIDE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[MENTOR_GUIDE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("33587-01.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event.eq_ignore_ascii_case("exchange") {
            if ctx.quest_items_count(MENTEE_CERT) > 0
                && ctx.player_level() >= MAX_LEVEL
                && ctx.is_in_category("SIXTH_CLASS_GROUP")
            {
                ctx.take_items(MENTEE_CERT, 1);
                ctx.give_items(DIPLOMA, 40);
                return None;
            }
            return Some("33587-04.htm".to_string());
        }
        PAGES.contains(&event).then(|| event.to_string())
    }
}
