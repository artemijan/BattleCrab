//! Story of Those Left (10287) — port of
//! `dist/game/data/scripts/quests/Q10287_StoryOfThoseLeft/`: after Reunion
//! with Sirra, from 82, Jinia and Kegor say farewell in the hideout
//! ([`crate::scripts::instances::jinia_guild_hideout`], memo state 1, `ex1` and `ex2`), and
//! Rafforty gives one Forgotten Scroll of the player's choice.
//!
//! F176 on the start button. F208: Jinia's last page closed the hideout, so
//! its "Go out" button had no Jinia left to answer it. Round 9: the
//! hideout's step buttons work only at the NPC whose page carries them.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10287_StoryOfThoseLeft";

const RAFFORTY: i32 = 32020;
const JINIA: i32 = 32760;
const KEGOR: i32 = 32761;
const EXIT_LOC: (i32, i32, i32) = (113793, -109342, -845);
const MIN_LEVEL: i32 = 82;
const SCROLLS: [i32; 6] = [10549, 10550, 10551, 10552, 10553, 14219];

/// Jinia, then Kegor, has been heard.
const JINIA_TOLD: &str = "ex1";
const KEGOR_TOLD: &str = "ex2";

pub struct Q10287StoryOfThoseLeft;

/// Who has been heard, `None` when the hideout talk is not on.
fn told(ctx: &QuestCtx) -> Option<(bool, bool)> {
    (ctx.is_started() && ctx.is_memo_state(1))
        .then(|| (ctx.get_int(JINIA_TOLD) == 1, ctx.get_int(KEGOR_TOLD) == 1))
}

impl QuestScript for Q10287StoryOfThoseLeft {
    fn id(&self) -> i32 {
        10287
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10287_StoryOfThoseLeft"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAFFORTY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RAFFORTY, JINIA, KEGOR]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10286_reunion_with_sirra::QUEST_NAME,
            ))
        .then(|| "32020-03.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let told = told(ctx);
        match event {
            "32020-02.htm" => {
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
            "32020-08.html" if ctx.is_memo_state(2) => {}
            "32760-02.html" if told.is_some() => {}
            "32760-03.html" if told == Some((false, false)) && ctx.npc_id == JINIA => {
                ctx.set_var(JINIA_TOLD, "1");
                ctx.set_cond(3, true);
            }
            "32760-06.html" => {
                if ctx.npc_id == JINIA && ctx.is_memo_state(2) {
                    ctx.leave_instance_to(EXIT_LOC);
                }
                return None;
            }
            "32761-02.html" if told == Some((true, false)) => {}
            "32761-03.html" if told == Some((true, false)) && ctx.npc_id == KEGOR => {
                ctx.set_var(KEGOR_TOLD, "1");
                ctx.set_cond(4, true);
            }
            _ => {
                let scroll = event.parse().ok().filter(|id| SCROLLS.contains(id))?;
                if ctx.npc_id != RAFFORTY || !ctx.is_started() || !ctx.is_memo_state(2) {
                    return None;
                }
                ctx.reward_items(scroll, 1);
                ctx.exit_quest(false, true);
                return Some("32020-09.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if !ctx.is_started() {
            let page = match ctx.npc_id {
                RAFFORTY if ctx.is_completed() => "32020-04.html",
                RAFFORTY => "32020-01.htm",
                _ => return Some(ctx.no_quest_html()),
            };
            return Some(page.to_string());
        }
        let page = match (ctx.npc_id, told(ctx)) {
            (RAFFORTY, Some(_)) if ctx.player_level() >= MIN_LEVEL => "32020-05.html",
            (RAFFORTY, Some(_)) => "32020-06.html",
            (RAFFORTY, None) => "32020-07.html",
            (JINIA, Some((false, _))) => "32760-01.html",
            (JINIA, Some((true, false))) => "32760-04.html",
            (JINIA, Some((true, true))) => {
                ctx.set_cond(5, true);
                ctx.set_memo_state(2);
                ctx.unset(JINIA_TOLD);
                ctx.unset(KEGOR_TOLD);
                "32760-05.html"
            }
            (JINIA, None) => "32760-05.html",
            (KEGOR, Some((true, false))) => "32761-01.html",
            (KEGOR, Some((false, _))) => "32761-04.html",
            (KEGOR, Some((true, true))) => "32761-05.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
