//! Acquisition of Divine Sword (10284) — port of
//! `dist/game/data/scripts/quests/Q10284_AcquisitionOfDivineSword/`: after
//! Request of Ice Merchant, from 82, Rafforty sends the player to Jinia's
//! hideout ([`crate::scripts::instances::jinia_guild_hideout`]) for her three stories, then to
//! Kegor in the Mithril Mine ([`crate::scripts::instances::mithril_mine`]). Memo state 1 is the
//! hideout, 2 the mine, 3 Kegor saved; he pays inside, Krun or Tarun
//! outside. F176 on the start button. Round 9: Jinia's story and farewell
//! buttons work only at Jinia.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10284_AcquisitionOfDivineSword";

const RAFFORTY: i32 = 32020;
const KRUN: i32 = 32653;
const TARUN: i32 = 32654;
const JINIA: i32 = 32760;
pub const COLD_RESISTANCE_POTION: i32 = 15514;
const EXIT_LOC: (i32, i32, i32) = (113793, -109342, -845);
const MIN_LEVEL: i32 = 82;

/// Jinia's three stories; each is 1 once told.
const STORIES: [&str; 3] = ["ex1", "ex2", "ex3"];

pub struct Q10284AcquisitionOfDivineSword;

/// Adena, experience and the end of the quest. `ctx` is this quest's context.
pub fn reward(ctx: &mut QuestCtx) {
    ctx.give_adena(296_425, true);
    ctx.add_exp_and_sp(921_805, 82_230);
    ctx.exit_quest(false, true);
}

/// The letter Jinia's pages carry for the stories told so far, none before
/// the first.
fn told(ctx: &QuestCtx) -> &'static str {
    match STORIES.map(|s| ctx.get_int(s) == 1) {
        [false, false, false] => "",
        [true, false, false] => "a",
        [false, true, false] => "b",
        [false, false, true] => "c",
        [false, true, true] => "d",
        [true, false, true] => "e",
        [true, true, false] => "f",
        [true, true, true] => "g",
    }
}

impl QuestScript for Q10284AcquisitionOfDivineSword {
    fn id(&self) -> i32 {
        10284
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10284_AcquisitionOfDivineSword"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAFFORTY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RAFFORTY, JINIA, TARUN, KRUN]
    }
    fn quest_items(&self) -> &[i32] {
        &[COLD_RESISTANCE_POTION]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10283_request_of_ice_merchant::QUEST_NAME,
            ))
        .then(|| "32020-04.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32020-02.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.set_memo_state(1);
                }
            }
            "32020-03.html" | "32760-02a.html" | "32760-02b.html" | "32760-03a.html"
            | "32760-03b.html" | "32760-04a.html" | "32760-04b.html" => {
                if !ctx.is_memo_state(1) {
                    return None;
                }
            }
            "32760-02c.html" | "32760-03c.html" | "32760-04c.html" => {
                if !ctx.is_memo_state(1) || ctx.npc_id != JINIA {
                    return None;
                }
                let story = match event {
                    "32760-02c.html" => STORIES[0],
                    "32760-03c.html" => STORIES[1],
                    _ => STORIES[2],
                };
                ctx.set_var(story, "1");
            }
            "another_story" => {
                let told = told(ctx);
                return (ctx.is_memo_state(1) && !told.is_empty())
                    .then(|| format!("32760-05{told}.html"));
            }
            "32760-06.html" => {
                if !ctx.is_memo_state(1) || told(ctx) != "g" {
                    return None;
                }
            }
            "32760-07.html" => {
                if !ctx.is_memo_state(1) || told(ctx) != "g" || ctx.npc_id != JINIA {
                    return None;
                }
                for story in STORIES {
                    ctx.unset(story);
                }
                ctx.set_cond(3, true);
                ctx.set_memo_state(2);
                let world = ctx.player_instance();
                if world != 0 {
                    ctx.finish_instance(world, 0);
                }
            }
            "exit_instance" => {
                if ctx.is_memo_state(2) {
                    ctx.teleport_to(EXIT_LOC.0, EXIT_LOC.1, EXIT_LOC.2);
                }
                return None;
            }
            "32654-02.html" | "32654-03.html" | "32653-02.html" | "32653-03.html" => {
                if !ctx.is_memo_state(2) {
                    return None;
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        if !ctx.is_started() {
            let page = match npc {
                RAFFORTY if ctx.is_completed() => "32020-05.html",
                RAFFORTY => "32020-01.htm",
                _ => return Some(ctx.no_quest_html()),
            };
            return Some(page.to_string());
        }
        let old_enough = ctx.player_level() >= MIN_LEVEL;
        let page = match (npc, ctx.memo_state()) {
            (RAFFORTY, 1) if old_enough => "32020-06.html".to_string(),
            (RAFFORTY, 1) => "32020-08.html".to_string(),
            (RAFFORTY, 2) => "32020-07.html".to_string(),
            (JINIA, 1) => format!("32760-01{}.html", told(ctx)),
            (TARUN | KRUN, 2) if old_enough => format!("{npc}-01.html"),
            (TARUN | KRUN, 2) => format!("{npc}-05.html"),
            (TARUN | KRUN, 3) => {
                reward(ctx);
                format!("{npc}-04.html")
            }
            _ => ctx.no_quest_html(),
        };
        Some(page)
    }
}
