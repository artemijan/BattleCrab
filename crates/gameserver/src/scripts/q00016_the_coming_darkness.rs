//! The Coming Darkness (16) — port of
//! `dist/game/data/scripts/quests/Q00016_TheComingDarkness/`: after 17, the
//! Hierarch gives five crystals of seal, one for each of the five evil
//! altars.
//!
//! F192: the start button gives the five crystals on every press and checks
//! nothing (F176); the port checks the level and 17, and gives them once.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00016_TheComingDarkness";

const HIERARCH: i32 = 31517;
/// The altars in the order they are visited; altar `i` takes the quest from
/// cond `i + 1` to `i + 2`.
const ALTARS: [i32; 5] = [31512, 31513, 31514, 31515, 31516];
const CRYSTAL_OF_SEAL: i32 = 7167;
const MIN_LEVEL: i32 = 62;

pub struct Q00016TheComingDarkness;

/// The altar's place in the round, from 1.
fn altar_step(npc_id: i32) -> Option<i32> {
    ALTARS
        .iter()
        .position(|&a| a == npc_id)
        .map(|i| i as i32 + 1)
}

impl QuestScript for Q00016TheComingDarkness {
    fn id(&self) -> i32 {
        16
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00016_TheComingDarkness"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HIERARCH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HIERARCH, 31512, 31513, 31514, 31515, 31516]
    }
    fn quest_items(&self) -> &[i32] {
        &[CRYSTAL_OF_SEAL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some("31517-07.html".to_string());
        }
        (!ctx.other_quest_completed(super::q00017_light_and_darkness::QUEST_NAME)).then(String::new)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(event.to_string());
        }
        if event == "31517-03.htm" {
            if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                return None;
            }
            ctx.start_quest();
            ctx.give_items(CRYSTAL_OF_SEAL, 5);
            return Some(event.to_string());
        }
        // "<altar>-02.htm": the altar takes one crystal and moves the quest on.
        let Some(step) = altar_step(ctx.npc_id) else {
            return Some(event.to_string());
        };
        if event != format!("{}-02.htm", ctx.npc_id) {
            return Some(event.to_string());
        }
        if !ctx.is_started() || !ctx.is_cond(step) {
            return Some(event.to_string());
        }
        if ctx.quest_items_count(CRYSTAL_OF_SEAL) == 0 {
            return Some(format!("{}-03.html", ctx.npc_id));
        }
        ctx.set_memo_state(step);
        ctx.set_cond(step + 1, false);
        ctx.take_items(CRYSTAL_OF_SEAL, 1);
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let npc = ctx.npc_id;
        if ctx.is_created() {
            return Some(if npc == HIERARCH {
                "31517-01.html".to_string()
            } else {
                ctx.no_quest_html()
            });
        }
        let cond = ctx.cond();
        let page = if npc == HIERARCH {
            if (1..=5).contains(&cond) {
                if ctx.quest_items_count(CRYSTAL_OF_SEAL) > 0 {
                    Some("31517-04.html".to_string())
                } else {
                    ctx.exit_quest(true, true);
                    Some("31517-06.html".to_string())
                }
            } else if cond == 6 {
                ctx.add_exp_and_sp(1_795_524, 79);
                ctx.exit_quest(false, true);
                Some("31517-05.html".to_string())
            } else {
                None
            }
        } else {
            let step = altar_step(npc)?;
            if cond == step {
                Some(format!("{npc}-01.html"))
            } else if ctx.memo_state() == step {
                Some(format!("{npc}-04.html"))
            } else {
                None
            }
        };
        Some(page.unwrap_or_else(|| ctx.no_quest_html()))
    }
}
