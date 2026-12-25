//! Success/Failure of Business (238) — port of
//! `dist/game/data/scripts/quests/Q00238_SuccessFailureOfBusiness/`:
//! Helvetica's errand after Winds of Change (237) for a player holding the
//! Vicinity of Fos, and not for one who sided with Athenia (239): ten
//! Broken Pieces of Magic Force from the Braziers of Purity, then twenty
//! Guardian Spirit Fragments. F176: the start button checked nothing; the
//! port checks what the talk does. F205: the talk took the pieces before
//! the button that moves the quest on, so a player who closed that page
//! was stuck at cond 2 for good; the port takes them at the button. Round
//! 9: the buttons are answered only at Helvetica.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00238_SuccessFailureOfBusiness";

const HELVETICA: i32 = 32641;
const BRAZIER_OF_PURITY: i32 = 18806;
const EVIL_SPIRITS: i32 = 22658;
const GUARDIAN_SPIRITS: i32 = 22659;
const BROKEN_PIECE_OF_MAGIC_FORCE: i32 = 14867;
const GUARDIAN_SPIRIT_FRAGMENT: i32 = 14868;
const PIECES_NEEDED: i64 = 10;
const FRAGMENTS_NEEDED: i64 = 20;
const CHANCE_FOR_FRAGMENT: i32 = 80;
const MIN_LEVEL: i32 = 82;

pub struct Q00238SuccessFailureOfBusiness;

impl QuestScript for Q00238SuccessFailureOfBusiness {
    fn id(&self) -> i32 {
        238
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00238_SuccessFailureOfBusiness"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HELVETICA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HELVETICA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BRAZIER_OF_PURITY, EVIL_SPIRITS, GUARDIAN_SPIRITS]
    }
    fn quest_items(&self) -> &[i32] {
        &[BROKEN_PIECE_OF_MAGIC_FORCE, GUARDIAN_SPIRIT_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.other_quest_completed(crate::scripts::quests::q00239_wont_you_join_us::QUEST_NAME) {
            return Some("32641-10.html".to_string());
        }
        let ready = ctx
            .other_quest_completed(crate::scripts::quests::q00237_winds_of_change::QUEST_NAME)
            && ctx.player_level() >= MIN_LEVEL
            && ctx
                .quest_items_count(crate::scripts::quests::q00237_winds_of_change::VICINITY_OF_FOS)
                > 0;
        (!ready).then(|| "32641-00.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() || ctx.npc_id != HELVETICA {
            return None;
        }
        match event {
            "32641-02.htm" => {}
            "32641-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32641-06.html" => {
                if !ctx.is_cond(2)
                    || ctx.quest_items_count(BROKEN_PIECE_OF_MAGIC_FORCE) != PIECES_NEEDED
                {
                    return None;
                }
                ctx.take_items(BROKEN_PIECE_OF_MAGIC_FORCE, -1);
                ctx.set_cond(3, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            "32641-09.html"
        } else if ctx.is_created() {
            if let Some(page) = self.start_condition_html(ctx) {
                return Some(page);
            }
            "32641-01.htm"
        } else if ctx.is_cond(1) {
            "32641-04.html"
        } else if ctx.is_cond(2)
            && ctx.quest_items_count(BROKEN_PIECE_OF_MAGIC_FORCE) == PIECES_NEEDED
        {
            "32641-05.html"
        } else if ctx.is_cond(3) {
            "32641-07.html"
        } else if ctx.is_cond(4)
            && ctx.quest_items_count(GUARDIAN_SPIRIT_FRAGMENT) == FRAGMENTS_NEEDED
        {
            ctx.give_adena(283346, true);
            ctx.take_items(
                crate::scripts::quests::q00237_winds_of_change::VICINITY_OF_FOS,
                1,
            );
            ctx.add_exp_and_sp(1319736, 103553);
            ctx.exit_quest(false, true);
            "32641-08.html"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (cond, item, needed, done) = if ctx.npc_id == BRAZIER_OF_PURITY {
            (1, BROKEN_PIECE_OF_MAGIC_FORCE, PIECES_NEEDED, 2)
        } else {
            (3, GUARDIAN_SPIRIT_FRAGMENT, FRAGMENTS_NEEDED, 4)
        };
        if !ctx.retarget_random_party_member_on_cond(cond) {
            return;
        }
        if cond == 3 && ctx.roll(100) >= CHANCE_FOR_FRAGMENT {
            return;
        }
        if ctx.quest_items_count(item) < needed {
            ctx.give_items(item, 1);
        }
        if ctx.quest_items_count(item) == needed {
            ctx.set_cond(done, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
