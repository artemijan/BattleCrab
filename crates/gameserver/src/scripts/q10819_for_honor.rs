//! For Honor (10819) — port of
//! `dist/game/data/scripts/quests/Q10819_ForHonor/`: a hundred fights in the
//! Olympiad, won or lost, for the Olympiad Manager's certificate, once, from
//! 99 while Lionel's second test is on. F176 on the start button. The Ceremony
//! of Chaos counts too.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const OLYMPIAD_MANAGER: i32 = 31688;
const PROOF_OF_BATTLE: i32 = 45872;
const ISHUMA_CERTIFICATE: i32 = 45630;
const SIR_KRISTOF_RODEMAI_CERTIFICATE: i32 = 45631;
const DAICHIR_SERTIFICATE: i32 = 45628;
const OLYMPIAD_MANAGER_CERTIFICATE: i32 = 45629;
const BATTLE_QUICK_HEALING_POTION: i32 = 45945;
const MIN_LEVEL: i32 = 99;

const NEEDED: i64 = 100;
const MAIN: &str = "Q10817_ExaltedOneWhoOvercomesTheLimit";
pub struct Q10819ForHonor;

impl QuestScript for Q10819ForHonor {
    fn id(&self) -> i32 {
        10819
    }

    fn name(&self) -> &'static str {
        "Q10819_ForHonor"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10819_ForHonor"
    }

    fn start_npcs(&self) -> &[i32] {
        &[OLYMPIAD_MANAGER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[OLYMPIAD_MANAGER]
    }

    fn quest_items(&self) -> &[i32] {
        &[PROOF_OF_BATTLE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("31688-02.html".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("31688-03.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31688-04.htm" | "31688-05.htm" => {}
            "31688-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31688-09.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let last = [
                    DAICHIR_SERTIFICATE,
                    ISHUMA_CERTIFICATE,
                    SIR_KRISTOF_RODEMAI_CERTIFICATE,
                ]
                .iter()
                .all(|&item| ctx.quest_items_count(item) > 0);
                ctx.take_items(PROOF_OF_BATTLE, -1);
                ctx.give_items(BATTLE_QUICK_HEALING_POTION, 180);
                ctx.give_items(OLYMPIAD_MANAGER_CERTIFICATE, 1);
                ctx.exit_quest(false, true);
                if last {
                    return Some("31688-10.html".to_string());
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
            (_, _) if ctx.is_created() => "31688-01.htm",
            (_, 1) if ctx.is_started() => "31688-07.html",
            (_, 2) if ctx.is_started() => "31688-08.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn handles_olympiad_results(&self) -> bool {
        true
    }

    /// J, fixed: Java registers this listener on the global players'
    /// container, but `OlympiadGameNormal` raises `ON_OLYMPIAD_MATCH_RESULT`
    /// on the Olympiad's own container and the global one only, so in Java
    /// no fight ever gives a proof. The port gives one to the winner and
    /// the loser, as the listener means (none for a tie, whose null winner
    /// the listener would trip over first).
    fn on_olympiad_match_result(&self, ctx: &mut QuestCtx, won: Option<bool>) {
        // A tie earns no proof (`rewardQuests`).
        if won.is_none() || !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        ctx.give_items(PROOF_OF_BATTLE, 1);
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if ctx.quest_items_count(PROOF_OF_BATTLE) >= NEEDED {
            ctx.set_cond(2, true);
        }
    }

    fn handles_ceremony_results(&self) -> bool {
        true
    }

    /// A proof whoever won, as in the Olympiad.
    fn on_ceremony_match_result(&self, ctx: &mut QuestCtx) {
        self.on_olympiad_match_result(ctx, Some(true));
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
