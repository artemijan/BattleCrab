//! Elcadia's Tent (instance template 158) — port of
//! `dist/game/data/scripts/instances/SSQElcadiasTent/`: the Gruff-looking
//! Man at the Beast Farm lets in whoever has business with Elcadia
//! ([`crate::scripts::quests::q10292_seven_signs_girl_of_doubt`] and what follows it).
//!
//! F209: neither of the two answered a click. The script takes over their
//! first talk and says nothing, so its own two pages were never seen and
//! nobody could get in. And a player who had finished a quest and looked at
//! the next one without taking it was no longer let in to start it.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10292_seven_signs_girl_of_doubt::QUEST_NAME as GIRL_OF_DOUBT;
use crate::scripts::quests::q10293_seven_signs_forbidden_book::QUEST_NAME as FORBIDDEN_BOOK;
use crate::scripts::quests::q10294_seven_signs_to_the_monastery::QUEST_NAME as MONASTERY;
use crate::scripts::quests::q10296_seven_signs_power_of_the_seal::QUEST_NAME as POWER_OF_THE_SEAL;

const ELCADIA: i32 = 32784;
const GRUFF_LOOKING_MAN: i32 = 32862;
const TEMPLATE_ID: i32 = 158;

pub struct SsqElcadiasTent;

/// Whether the player is expected in the tent.
fn expected(ctx: &QuestCtx) -> bool {
    let started = |quest| ctx.other_quest_cond(quest) > 0;
    let done = |quest| ctx.other_quest_completed(quest);
    let between = |last, next| done(last) && !started(next) && !done(next);
    started(GIRL_OF_DOUBT)
        || between(GIRL_OF_DOUBT, FORBIDDEN_BOOK)
        || started(FORBIDDEN_BOOK)
        || between(FORBIDDEN_BOOK, MONASTERY)
        || started(POWER_OF_THE_SEAL)
}

impl QuestScript for SsqElcadiasTent {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "SSQElcadiasTent"
    }
    fn html_dir(&self) -> &'static str {
        "instances/SSQElcadiasTent"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GRUFF_LOOKING_MAN, ELCADIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GRUFF_LOOKING_MAN, ELCADIA]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[GRUFF_LOOKING_MAN, ELCADIA]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == GRUFF_LOOKING_MAN {
            if !expected(ctx) {
                return Some("32862-01.html".to_string());
            }
            ctx.enter_instance(TEMPLATE_ID);
        } else {
            let world = ctx.player_instance();
            if world != 0 {
                ctx.finish_instance(world, 0);
            }
        }
        None
    }
}
