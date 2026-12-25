//! Seven Signs, Forbidden Book of the Elmore-Aden Kingdom (10293) — port of
//! `dist/game/data/scripts/quests/Q10293_SevenSignsForbiddenBookOfTheElmoreAdenKingdom/`:
//! after 10292, from 81, Elcadia sends the player to Sophia and down into
//! the Library of Sages ([`crate::scripts::instances::ssq_library_of_sages`]), where the two of
//! them question the librarian and one of five piles of books has Solina's
//! biography.
//!
//! F176 on the start button. F210: the reward button paid at any cond.
//! Round 9: the step buttons work only at the NPC whose page carries them.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10293_SevenSignsForbiddenBookOfTheElmoreAdenKingdom";

const SOPHIA1: i32 = 32596;
const ELCADIA: i32 = 32784;
const ELCADIA_INSTANCE: i32 = 32785;
const PILE_OF_BOOKS1: i32 = 32809;
const PILE_OF_BOOKS5: i32 = 32813;
const SOPHIA2: i32 = 32861;
const SOPHIA3: i32 = 32863;
const SOLINAS_BIOGRAPHY: i32 = 17213;
const MIN_LEVEL: i32 = 81;

pub struct Q10293SevenSignsForbiddenBook;

impl QuestScript for Q10293SevenSignsForbiddenBook {
    fn id(&self) -> i32 {
        10293
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10293_SevenSignsForbiddenBookOfTheElmoreAdenKingdom"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ELCADIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            ELCADIA,
            ELCADIA_INSTANCE,
            SOPHIA1,
            SOPHIA2,
            SOPHIA3,
            PILE_OF_BOOKS1,
            32810,
            32811,
            32812,
            PILE_OF_BOOKS5,
        ]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[SOPHIA3]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOLINAS_BIOGRAPHY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10292_seven_signs_girl_of_doubt::QUEST_NAME,
            ))
        .then(|| "32784-11.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = ctx.cond();
        // Java takes a step's button at any NPC; each belongs to the NPC
        // whose page carries it.
        let at_sophia = ctx.npc_id == SOPHIA2;
        match event {
            "32784-03.htm" | "32784-05.html" | "32861-13.html" | "32863-02.html"
            | "32863-03.html" => {}
            "32784-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32784-07.html" | "32784-08.html" if cond == 8 => {}
            "REWARD" if cond == 8 && ctx.npc_id == ELCADIA => {
                if ctx.is_subclass_active() {
                    return Some("32784-10.html".to_string());
                }
                ctx.add_exp_and_sp(15_000_000, 1_500_000);
                ctx.exit_quest(false, true);
                return Some("32784-09.html".to_string());
            }
            "32785-02.html" if cond == 1 => {}
            "32785-07.html" if cond == 4 && ctx.npc_id == ELCADIA_INSTANCE => ctx.set_cond(5, true),
            "32596-03.html" | "32596-04.html" if (1..8).contains(&cond) => {}
            "32861-02.html" | "32861-03.html" if cond == 1 => {}
            "32861-04.html" if cond == 1 && at_sophia => ctx.set_cond(2, true),
            "32861-07.html" if cond == 3 => {}
            "32861-08.html" if cond == 3 && at_sophia => ctx.set_cond(4, true),
            "32861-11.html" if cond == 5 && at_sophia => ctx.set_cond(6, true),
            "32809-02.html" if cond == 6 && ctx.npc_id == PILE_OF_BOOKS1 => {
                ctx.set_cond(7, true);
                ctx.give_items(SOLINAS_BIOGRAPHY, 1);
            }
            "32810-02.html" | "32811-02.html" | "32812-02.html" | "32813-02.html" if cond == 6 => {}
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if (1..8).contains(&ctx.cond()) {
            "32863-01.html"
        } else {
            "32863-04.html"
        };
        Some(page.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match (ctx.npc_id, ctx.cond()) {
            (ELCADIA, _) if ctx.is_completed() => "32784-02.html",
            (ELCADIA, _) if ctx.is_created() => "32784-01.htm",
            (ELCADIA, 1) => "32784-06.html",
            (ELCADIA, 8) => "32784-07.html",
            (ELCADIA_INSTANCE, 1) => "32785-01.html",
            (ELCADIA_INSTANCE, 2) => {
                ctx.set_cond(3, true);
                "32785-04.html"
            }
            (ELCADIA_INSTANCE, 3) => "32785-05.html",
            (ELCADIA_INSTANCE, 4) => "32785-06.html",
            (ELCADIA_INSTANCE, 5) => "32785-08.html",
            (ELCADIA_INSTANCE, 6) => "32785-09.html",
            (ELCADIA_INSTANCE, 7) => {
                ctx.set_cond(8, true);
                "32785-11.html"
            }
            (ELCADIA_INSTANCE, 8) => "32785-12.html",
            (SOPHIA1, 1..=7) => "32596-01.html",
            (SOPHIA1, 8) => "32596-05.html",
            (SOPHIA2, 1) => "32861-01.html",
            (SOPHIA2, 2) => "32861-05.html",
            (SOPHIA2, 3) => "32861-06.html",
            (SOPHIA2, 4) => "32861-09.html",
            (SOPHIA2, 5) => "32861-10.html",
            (SOPHIA2, 6 | 7) => "32861-12.html",
            (SOPHIA2, 8) => "32861-14.html",
            (pile @ PILE_OF_BOOKS1..=PILE_OF_BOOKS5, 6) => {
                return Some(format!("{pile}-01.html"));
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
