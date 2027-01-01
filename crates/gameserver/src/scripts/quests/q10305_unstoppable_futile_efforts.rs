use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule,
    Step::{ExpSp, Finish},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10302_unsettling_shadow_and_rumors::{
    QUEST_NAME as SHADOW_AND_RUMORS, pay_in_stones,
};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10305_UnstoppableFutileEfforts";

const NOETI_MIMILEAD: i32 = 32895;
const COCOON: i32 = 32919;
const LARGE_COCOON: i32 = 32920;
const COCOONS_NEEDED: i32 = 5;
const MIN_LEVEL: i32 = 88;

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32895-06.htm"),
    (Finished(SHADOW_AND_RUMORS), "32895-06.htm"),
];

const TALK: &[TalkPage] = &[
    (ANY, Created, "32895-01.htm"),
    (ANY, At(1), "32895-07.html"),
    (ANY, Started, "32895-08.html"),
    (ANY, Completed, "32895-10.html"),
];

pub struct Q10305UnstoppableFutileEfforts;

/// Called directly, never as a button event: a client could send that.
pub(in crate::scripts) fn cocoon_broken(ctx: &mut QuestCtx) {
    if !ctx.is_cond(1) {
        return;
    }
    let broken = ctx.memo_state_ex(LARGE_COCOON) + 1;
    if broken < COCOONS_NEEDED {
        ctx.set_memo_state_ex(LARGE_COCOON, broken);
        ctx.play_sound(quest_sounds::ITEMGET);
        ctx.send_npc_log_list();
    } else {
        ctx.set_cond(2, true);
    }
}

impl QuestScript for Q10305UnstoppableFutileEfforts {
    fn id(&self) -> i32 {
        10305
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10305_UnstoppableFutileEfforts"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NOETI_MIMILEAD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NOETI_MIMILEAD]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32895-02.htm" | "32895-03.htm" | "32895-04.htm" => {}
            "32895-05.html" => {
                ctx.accept_quest()?;
            }
            _ => {
                let rest = &[ExpSp(34_971_975, 8_393), Finish];
                return pay_in_stones(ctx, event, 2, (1_007_735, rest), "32895-09.html");
            }
        }
        Some(event.to_string())
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(COCOON, false, ctx.memo_state_ex(LARGE_COCOON))]
    }
}
