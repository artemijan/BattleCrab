//! Reunion with Sirra (10286) — port of
//! `dist/game/data/scripts/quests/Q10286_ReunionWithSirra/`: after Meeting
//! Sirra, from 82, Jinia and Sirra talk in the hideout
//! ([`crate::scripts::instances::jinia_guild_hideout`], memo state 1, `ex` 0–2), then Freya falls
//! in her castle ([`crate::scripts::ai::bosses::freya::ice_queens_castle_battle`], which makes memo state
//! 10) and Jinia at the gate pays.
//!
//! F176 on the start button. F208: Jinia's last page closed the hideout, and
//! its "Go outside" button, which makes cond 5, had no Jinia left to answer
//! it, so nobody could get past cond 4. Cond 5 now comes with the page, and
//! the button does what it says. Round 9: the hideout's step buttons work
//! only at the NPC whose page carries them.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10286_ReunionWithSirra";

const RAFFORTY: i32 = 32020;
const JINIA: i32 = 32760;
const SIRRA: i32 = 32762;
/// Jinia at the castle gate.
const JINIA2: i32 = 32781;
const BLACK_FROZEN_CORE: i32 = 15470;
const EXIT_LOC: (i32, i32, i32) = (113793, -109342, -845);
const SIRRA_LOC: (i32, i32, i32, i32) = (-23905, -8790, -5384, 56238);
const MIN_LEVEL: i32 = 82;

/// The step of the hideout talk.
const STEP: &str = "ex";
/// [`STEP`] while Sirra waits to be spoken to.
pub const SIRRA_WAITS: i32 = 1;

const YOU_ADVANCED_BRAVELY_BUT_GOT_SUCH_A_TINY_RESULT_HOHOHO: i32 = 528651;

pub struct Q10286ReunionWithSirra;

/// Sirra appears in hideout `world`.
pub fn bring_sirra(ctx: &mut QuestCtx, world: i32) {
    if let Some(sirra) = ctx.add_spawn(SIRRA, SIRRA_LOC, false, 0, world) {
        ctx.npc_say_of(
            sirra,
            YOU_ADVANCED_BRAVELY_BUT_GOT_SUCH_A_TINY_RESULT_HOHOHO,
        );
    }
}

impl QuestScript for Q10286ReunionWithSirra {
    fn id(&self) -> i32 {
        10286
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10286_ReunionWithSirra"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAFFORTY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RAFFORTY, JINIA, SIRRA, JINIA2]
    }
    fn quest_items(&self) -> &[i32] {
        &[BLACK_FROZEN_CORE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(crate::scripts::quests::q10285_meeting_sirra::QUEST_NAME))
        .then(|| "32020-04.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let step = crate::scripts::quests::q10285_meeting_sirra::hideout_step(ctx);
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
            "32020-03.html" | "32760-02.html" | "32760-03.html" | "32760-04.html" if step >= 0 => {}
            "32760-05.html" if step == 0 && ctx.npc_id == JINIA => {
                let world = ctx.npc_instance();
                bring_sirra(ctx, world);
                ctx.set_var(STEP, SIRRA_WAITS.to_string());
                ctx.set_cond(3, true);
            }
            "32762-02.html" | "32762-03.html" if step == SIRRA_WAITS => {}
            "32762-04.html" if step == SIRRA_WAITS && ctx.npc_id == SIRRA => {
                if ctx.quest_items_count(BLACK_FROZEN_CORE) == 0 {
                    ctx.give_items(BLACK_FROZEN_CORE, 5);
                }
                ctx.set_var(STEP, "2");
                ctx.set_cond(4, true);
            }
            "32760-07.html" if step == 2 && ctx.npc_id == JINIA => {
                ctx.unset(STEP);
                ctx.set_memo_state(2);
                ctx.set_cond(5, true);
            }
            "32760-08.html" => {
                if ctx.npc_id == JINIA && ctx.is_memo_state(2) {
                    ctx.leave_instance_to(EXIT_LOC);
                }
                return None;
            }
            "32781-02.html" | "32781-03.html" if ctx.is_memo_state(2) => {}
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if !ctx.is_started() {
            let page = match ctx.npc_id {
                RAFFORTY if ctx.is_completed() => "32020-05.html",
                RAFFORTY => "32020-01.htm",
                _ => return Some(ctx.no_quest_html()),
            };
            return Some(page.to_string());
        }
        let page = match (
            ctx.npc_id,
            ctx.memo_state(),
            crate::scripts::quests::q10285_meeting_sirra::hideout_step(ctx),
        ) {
            (RAFFORTY, 1, _) if ctx.player_level() >= MIN_LEVEL => "32020-06.html",
            (RAFFORTY, 1, _) => "32020-08.html",
            (RAFFORTY, 2, _) => "32020-07.html",
            (JINIA, 1, 0) => "32760-01.html",
            (JINIA, 1, 1) => "32760-05.html",
            (JINIA, 1, 2) => "32760-06.html",
            (JINIA, 2, _) => "32760-07.html",
            (SIRRA, 1, 1) => "32762-01.html",
            (SIRRA, 1, 2) => "32762-05.html",
            (JINIA2, 10, _) => {
                ctx.add_exp_and_sp(2_152_200, 181_070);
                ctx.exit_quest(false, true);
                "32781-01.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
