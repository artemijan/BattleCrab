use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{Begun, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::exalted::{self, PROOF_OF_BATTLE};

const OLYMPIAD_MANAGER: i32 = 31688;
const ISHUMA_CERTIFICATE: i32 = 45630;
const SIR_KRISTOF_RODEMAI_CERTIFICATE: i32 = 45631;
const DAICHIR_SERTIFICATE: i32 = 45628;
const OLYMPIAD_MANAGER_CERTIFICATE: i32 = 45629;
const BATTLE_QUICK_HEALING_POTION: i32 = 45945;
const MIN_LEVEL: i32 = 99;

const MAIN: &str = "Q10817_ExaltedOneWhoOvercomesTheLimit";

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "31688-02.html"),
    (Begun(MAIN), "31688-03.html"),
];

const TALK: &[TalkPage] = &[
    (ANY, Created, "31688-01.htm"),
    (ANY, At(1), "31688-07.html"),
    (ANY, At(2), "31688-08.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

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

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31688-04.htm" | "31688-05.htm" => {}
            "31688-06.html" => {
                ctx.accept_quest()?;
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

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn handles_olympiad_results(&self) -> bool {
        true
    }

    /// Winner and loser each get a proof; a tie gives none.
    fn on_olympiad_match_result(&self, ctx: &mut QuestCtx, won: Option<bool>) {
        let needed = ctx.world.cfg.general.exalted_proofs.honor;
        exalted::olympiad_proof(ctx, won, needed);
    }

    fn handles_ceremony_results(&self) -> bool {
        true
    }

    fn on_ceremony_match_result(&self, ctx: &mut QuestCtx) {
        self.on_olympiad_match_result(ctx, Some(true));
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
