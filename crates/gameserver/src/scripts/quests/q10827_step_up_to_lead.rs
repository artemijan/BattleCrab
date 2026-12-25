//! Step Up To Lead (10827) — port of
//! `dist/game/data/scripts/quests/Q10827_StepUpToLead/`: thirty raid bosses
//! felled at the head of a party, for Sir Gustav's certificate, once, from 100
//! while Lionel's third test is on. F176 on the start button. F237: this step
//! alone made the player one of the Exalted, which is what Lionel's own test
//! is for.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const GUSTAV: i32 = 30760;
const MERLOT_SERTIFICATE: i32 = 46056;
const KURTIZ_CERTIFICATE: i32 = 46057;
const MAMMON_CERTIFICATE: i32 = 45635;
const GUSTAV_CERTIFICATE: i32 = 45636;
const SPELLBOOK_FAVOR_OF_THE_EXALTED: i32 = 45870;
const MIN_LEVEL: i32 = 100;

const MAIN: &str = "Q10823_ExaltedOneWhoShattersTheLimit";
const NEEDED: i32 = 30;
pub struct Q10827StepUpToLead;

impl QuestScript for Q10827StepUpToLead {
    fn id(&self) -> i32 {
        10827
    }

    fn name(&self) -> &'static str {
        "Q10827_StepUpToLead"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10827_StepUpToLead"
    }

    fn start_npcs(&self) -> &[i32] {
        &[GUSTAV]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[GUSTAV]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("30760-02.html".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("30760-03.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30760-04.htm" | "30760-05.htm" => {}
            "30760-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30760-09.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let last = [KURTIZ_CERTIFICATE, MERLOT_SERTIFICATE, MAMMON_CERTIFICATE]
                    .iter()
                    .all(|&item| ctx.quest_items_count(item) > 0);
                ctx.give_items(GUSTAV_CERTIFICATE, 1);
                ctx.give_items(SPELLBOOK_FAVOR_OF_THE_EXALTED, 1);
                ctx.exit_quest(false, true);
                if last {
                    return Some("30760-10.html".to_string());
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "30760-01.htm",
            (_, 1) if ctx.is_started() => "30760-07.html",
            (_, _) if ctx.is_started() => "30760-08.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_monster_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs()
            || !ctx.is_cond(1)
            || !crate::game_loop::npc::is_raid_npc(ctx.world, ctx.npc)
            || crate::game_loop::npc::minions::is_raid_minion(ctx.world, ctx.npc)
        {
            return;
        }
        let leads = crate::game_loop::party::leader_and_members(ctx.world, ctx.player)
            .is_some_and(|(leader, _)| leader == ctx.player);
        if !leads {
            return;
        }
        let felled = ctx.memo_state() + 1;
        ctx.set_memo_state(felled);
        if felled >= NEEDED {
            ctx.set_cond(2, true);
        }
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
