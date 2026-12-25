//! Unsettling Shadow and Rumors (10302) — port of
//! `dist/game/data/scripts/quests/Q10302_UnsettlingShadowAndRumors/`:
//! Kantarubis wants to know who Josephina is, and the player asks around the
//! Ancient City of Arcan. It ends with the Old Roll of Paper of 10304. F216.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10301_shadow_of_terror_blackish_red_fog::QUEST_NAME as BLACKISH_RED_FOG;

pub const QUEST_NAME: &str = "Q10302_UnsettlingShadowAndRumors";

const KANTARUBIS: i32 = 32898;
const IZAEL: i32 = 32894;
const CAS: i32 = 32901;
const MR_KAY: i32 = 32903;
const KITT: i32 = 32902;
const OLD_ROLL_OF_PAPER: i32 = 34033;
const MIN_LEVEL: i32 = 88;

/// `giveReward_<item>`: one of the six attribute stones the page offers. Java
/// gives whatever item the client names.
pub(in crate::scripts) fn chosen_stone(event: &str) -> Option<i32> {
    let stone = event.strip_prefix("giveReward_")?.parse().ok()?;
    (9546..=9551).contains(&stone).then_some(stone)
}

pub struct Q10302UnsettlingShadowAndRumors;

impl QuestScript for Q10302UnsettlingShadowAndRumors {
    fn id(&self) -> i32 {
        10302
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10302_UnsettlingShadowAndRumors"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KANTARUBIS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KANTARUBIS, IZAEL, CAS, MR_KAY, KITT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed(BLACKISH_RED_FOG))
            .then(|| "32898-10.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32898-02.htm" | "32898-06.html" | "32898-07.html" | "32894-05.html" => {}
            "32898-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32894-02.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "32901-02.html" if ctx.is_cond(2) => ctx.set_cond(3, true),
            "32903-02.html" if ctx.is_cond(3) => ctx.set_cond(4, true),
            "32902-02.html" if ctx.is_cond(4) => ctx.set_cond(5, true),
            "32894-06.html" if ctx.is_cond(5) => ctx.set_cond(6, true),
            _ => {
                let stone = chosen_stone(event)?;
                if !ctx.is_cond(6) {
                    return None;
                }
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_adena(2_177_190, false);
                ctx.give_items(stone, 15);
                ctx.give_items(OLD_ROLL_OF_PAPER, 1);
                ctx.add_exp_and_sp(6_728_850, 1_614);
                ctx.exit_quest(false, true);
                return Some("32898-08.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match (ctx.npc_id, ctx.cond()) {
            (KANTARUBIS, _) if ctx.is_created() => "32898-01.htm",
            (KANTARUBIS, _) if ctx.is_completed() => "32898-09.html",
            (KANTARUBIS, 1..=5) => "32898-04.html",
            (KANTARUBIS, 6) => "32898-05.html",
            (IZAEL, 1) => "32894-01.html",
            (IZAEL, 2..=4) => "32894-03.html",
            (IZAEL, 5) => "32894-04.html",
            (IZAEL, 6) => "32894-07.html",
            (CAS, 2) => "32901-01.html",
            (CAS, 3) => "32901-03.html",
            (MR_KAY, 3) => "32903-01.html",
            (MR_KAY, 4) => "32903-03.html",
            (KITT, 4) => "32902-01.html",
            (KITT, 5) => "32902-03.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
