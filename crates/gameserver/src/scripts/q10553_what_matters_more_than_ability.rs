//! What Matters More Than Ability (10553) — port of
//! `dist/game/data/scripts/quests/Q10553_WhatMattersMoreThanAbility/`: five
//! hatchlings and four gem dragons of McCoy's cage, for a Balthus Knight, once
//! after "Challenge! Balthus Knight". F176 on the start button. Waits for the
//! instance: `HatchlingCage` (R17) is told to let the player in, and nobody
//! answers yet.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const STIG: i32 = 34361;
const MCCOY: i32 = 34383;
const HATCHLING: i32 = 24089;
const GEM_DRAGON: i32 = 24097;
const COUNT_HATCHLING: i32 = 5;
const COUNT_GEM_DRAGON: i32 = 4;
const TALK_TO_HATCHLING_MANAGER_MCCOY: i32 = 1803464;
const TALK_TO_HATCHLING_MANAGER_MCCOY_AGAIN: i32 = 1803440;

fn killed(ctx: &QuestCtx, mob: i32) -> i32 {
    ctx.get_int(&format!("killed_{mob}"))
}
pub struct Q10553WhatMattersMoreThanAbility;

impl QuestScript for Q10553WhatMattersMoreThanAbility {
    fn id(&self) -> i32 {
        10553
    }

    fn name(&self) -> &'static str {
        "Q10553_WhatMattersMoreThanAbility"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10553_WhatMattersMoreThanAbility"
    }

    fn start_npcs(&self) -> &[i32] {
        &[STIG]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[STIG, MCCOY]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[HATCHLING, GEM_DRAGON]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[STIG, MCCOY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!ctx.other_quest_completed("Q10552_ChallengeBalthusKnight"))
            .then(|| "stig_q10553_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "quest_accept" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                ctx.send_screen_message_npc_string(TALK_TO_HATCHLING_MANAGER_MCCOY, 2, 10000);
                Some("stig_q10553_04.htm".to_string())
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
            (STIG, _) if ctx.is_created() => "stig_q10553_01.htm",
            (STIG, _) if ctx.is_started() => "stig_q10553_05.htm",
            (MCCOY, 1) if ctx.is_started() => "mccoy_q10553_01.htm",
            (MCCOY, 2) if ctx.is_started() => "mccoy_q10553_04.htm",
            (MCCOY, 3) if ctx.is_started() => "mccoy_q10553_04.htm",
            (MCCOY, 4) if ctx.is_started() => {
                ctx.exit_quest(false, true);
                ctx.send_screen_message_npc_string(TALK_TO_HATCHLING_MANAGER_MCCOY_AGAIN, 2, 10000);
                ctx.add_exp_and_sp(646_931_009, 150_000);
                "mccoy_q10553_05.htm"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        let (mob, needed) = match ctx.cond() {
            2 => (HATCHLING, COUNT_HATCHLING),
            3 => (GEM_DRAGON, COUNT_GEM_DRAGON),
            _ => return,
        };
        if ctx.npc_id != mob {
            return;
        }
        let count = killed(ctx, mob) + 1;
        ctx.set_var(&format!("killed_{mob}"), count.to_string());
        ctx.play_sound(quest_sounds::ITEMGET);
        ctx.send_npc_log_list();
        if count < needed {
            return;
        }
        if mob == HATCHLING {
            if ctx.player_var_int("BALTHUS_CAGE_EXP", 0) == 0 {
                ctx.set_player_var_int("BALTHUS_CAGE_EXP", 1);
                ctx.add_exp_and_sp(578_317_523, 100_000);
            }
            ctx.set_cond(3, true);
        } else {
            ctx.set_cond(4, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        match ctx.cond() {
            2 => vec![(HATCHLING, false, killed(ctx, HATCHLING))],
            3 => vec![(GEM_DRAGON, false, killed(ctx, GEM_DRAGON))],
            _ => Vec::new(),
        }
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        match reply {
            1 => ctx.show_html_file(if ctx.npc_id == STIG {
                "stig_q10553_03.htm"
            } else {
                "mccoy_q10553_02.htm"
            }),
            2 if ctx.is_cond(1) => {
                ctx.set_cond(2, false);
                ctx.show_html_file("mccoy_q10553_03.htm");
            }
            3 if ctx.is_cond(2) || ctx.is_cond(3) => {
                ctx.forward_script_event("HatchlingCage", "enterInstance")
            }
            _ => {}
        }
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() {
            ctx.send_npc_log_list();
        }
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
