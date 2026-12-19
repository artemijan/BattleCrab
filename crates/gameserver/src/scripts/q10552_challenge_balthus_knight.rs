//! Challenge Balthus Knight (10552) — port of
//! `dist/game/data/scripts/quests/Q10552_ChallengeBalthusKnight/`: three
//! hatchling scales out of the Hatchling Nest, for Stig Mach, the first test
//! of a Balthus Knight, once. F176 on the start button. Waits for the
//! instance: `HatchlingNest` (R17) is told to let the player in, and nobody
//! answers yet.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const TARTI: i32 = 34359;
const STIG: i32 = 34361;
const HATCHLING_SCALE: i32 = 48192;
const HATCHLING: i32 = 24089;
const SKILL_BALTHUS_KNIGHT_MEMBER: (i32, i32) = (32130, 1);
const ITEM_COUNT: i32 = 3;
const TALK_TO_BALTHUS_KNIGHT_CAPTAIN_STIG_MACH: i32 = 1803444;
const TALK_TO_BALTHUS_KNIGHT_CAPTAIN_STIG_MACH_AGAIN: i32 = 1803439;

const NEST: &str = "HatchlingNest";
pub struct Q10552ChallengeBalthusKnight;

impl QuestScript for Q10552ChallengeBalthusKnight {
    fn id(&self) -> i32 {
        10552
    }

    fn name(&self) -> &'static str {
        "Q10552_ChallengeBalthusKnight"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10552_ChallengeBalthusKnight"
    }

    fn start_npcs(&self) -> &[i32] {
        &[TARTI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[TARTI, STIG]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[HATCHLING]
    }

    fn quest_items(&self) -> &[i32] {
        &[HATCHLING_SCALE]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[TARTI, STIG]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "quest_accept" => {
                if !ctx.is_created() {
                    return None;
                }
                ctx.start_quest();
                ctx.tutorial_show_id(13);
                ctx.forward_script_event(NEST, "enterInstance");
                Some("tarti_balthus_q10552_03.htm".to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (TARTI, _) if ctx.is_created() => "tarti_balthus_q10552_01.htm",
            (TARTI, 1) if ctx.is_started() => {
                ctx.take_items(HATCHLING_SCALE, -1);
                ctx.forward_script_event(NEST, "enterInstance");
                "tarti_balthus_q10552_04.htm"
            }
            (TARTI, 5) if ctx.is_started() => "tarti_balthus_q10552_05.htm",
            (STIG, 1) if ctx.is_started() => "stig_q10552_01.htm",
            (STIG, 5) if ctx.is_started() => "stig_q10552_02.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1)
            || !ctx.give_item_randomly(HATCHLING_SCALE, 1, ITEM_COUNT.into(), 0.5, true)
        {
            return;
        }
        let nest = ctx.player_instance();
        if nest != 0 {
            ctx.finish_instance(nest, 0);
        }
        ctx.tutorial_show_id(11);
        ctx.set_player_var_int("BALTHUS_PHASE", 2);
        ctx.send_screen_message_npc_string(TALK_TO_BALTHUS_KNIGHT_CAPTAIN_STIG_MACH, 2, 10000);
        ctx.set_cond(5, true);
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        if reply == 1 {
            ctx.show_html_file("tarti_balthus_q10552_02.htm");
        } else if reply == 10 && ctx.is_cond(5) {
            ctx.exit_quest(false, true);
            ctx.send_screen_message_npc_string(
                TALK_TO_BALTHUS_KNIGHT_CAPTAIN_STIG_MACH_AGAIN,
                2,
                10000,
            );
            ctx.add_exp_and_sp(414_745_398, 50_000);
            let player = ctx.player;
            ctx.npc_cast(
                player,
                player,
                SKILL_BALTHUS_KNIGHT_MEMBER.0,
                SKILL_BALTHUS_KNIGHT_MEMBER.1,
            );
            ctx.show_html_file("stig_q10552_03.htm");
        }
    }
}
