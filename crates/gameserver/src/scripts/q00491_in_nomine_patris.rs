//! In Nomine Patris (491) — port of
//! `dist/game/data/scripts/quests/Q00491_InNominePatris/`: Sirik's daily for
//! awakened players of 76–81, fifty Dimensional Fragments from the succubi,
//! paid in exp by level. F176: the start button checks nothing; the port
//! checks level and awakening. F200: the reward button paid from any state,
//! and again on every press after the day's run; the port pays once, at the
//! end. The level refusal named `no_level.html`, not in the folder; the port
//! shows `no_level.htm`.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

pub const QUEST_NAME: &str = "Q00491_InNominePatris";

const SIRIK: i32 = 33649;
const MONSTERS: [i32; 4] = [
    23181, // Succubus Soldier
    23182, // Succubus Warrior
    23183, // Succubus Archer
    23184, // Succubus Shaman
];
const DIMENSIONAL_FRAGMENT: i32 = 34768;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 81;
const HURRY_AND_DEFEAT_THOSE_MONSTERS: i32 = 49151;
const THANK_YOU_MAYBE_I_WONT_HAVE_TO_GET_INVOLVED: i32 = 49153;

fn awakened(ctx: &QuestCtx) -> bool {
    ctx.is_in_category("SIXTH_CLASS_GROUP")
}

pub struct Q00491InNominePatris;

impl QuestScript for Q00491InNominePatris {
    fn id(&self) -> i32 {
        491
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00491_InNominePatris"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SIRIK]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SIRIK]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[DIMENSIONAL_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "no_level.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        let npc = ctx.npc;
        match event {
            "33649-02.htm" | "33649-03.htm" => {}
            "33649-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() || !awakened(ctx) {
                        return None;
                    }
                    ctx.start_quest();
                }
                ctx.npc_say_known_of(npc, HURRY_AND_DEFEAT_THOSE_MONSTERS);
            }
            "33649-06.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.npc_say_known_of(npc, THANK_YOU_MAYBE_I_WONT_HAVE_TO_GET_INVOLVED);
                let level = i64::from(ctx.player_level());
                ctx.add_exp_and_sp(184210 * level, 45 * level);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("complete.htm".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        let page = if ctx.is_created() {
            Some(if awakened(ctx) {
                "33649-01.htm"
            } else {
                "33649-00.html"
            })
        } else {
            match ctx.cond() {
                1 => Some("33649-07.html"),
                2 => Some("33649-05.html"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(1)
            && ctx.give_item_randomly(DIMENSIONAL_FRAGMENT, 1, 50, 0.5, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
