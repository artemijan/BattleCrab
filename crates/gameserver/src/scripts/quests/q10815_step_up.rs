//! Step Up (10815) — port of `dist/game/data/scripts/quests/Q10815_StepUp/`: a
//! hundred and twenty lines on the world chat for Sir Eric Rodemai's rune and
//! certificate, once, from 99 while Lionel's first test is on. F176 on the
//! start button.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Begun, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{Finish, Give, NeedLevel, Tell},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;

const SIR_ERIC_RODEMAI: i32 = 30868;
const RODEMAI_RUNE: i32 = 45642;
const SIR_ERIC_RODEMAI_CERTIFICATE: i32 = 45626;
const MIN_LEVEL: i32 = 99;
const WORLD_CHAT_COUNT: i32 = 120;
const WORLD_CHAT: i32 = 581_511;

const MAIN: &str = "Q10811_ExaltedOneWhoFacesTheLimit";

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "30868-09.htm"),
    (Begun(MAIN), "30868-05.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("30868-02.htm", Show),
    ("30868-03.htm", Show),
    ("30868-04.html", Accept),
    (
        "30868-08.html",
        Do(
            2,
            &[
                NeedLevel(MIN_LEVEL),
                Give(RODEMAI_RUNE, 1),
                Give(SIR_ERIC_RODEMAI_CERTIFICATE, 1),
                Finish,
                Tell(MAIN, "SUBQUEST_FINISHED_NOTIFY"),
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "30868-01.htm"),
    (ANY, At(1), "30868-06.html"),
    (ANY, At(2), "30868-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10815StepUp;

impl QuestScript for Q10815StepUp {
    fn id(&self) -> i32 {
        10815
    }

    fn name(&self) -> &'static str {
        "Q10815_StepUp"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10815_StepUp"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SIR_ERIC_RODEMAI]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SIR_ERIC_RODEMAI]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log(ctx, 1, (WORLD_CHAT, true), "chat")
    }

    fn on_world_chat(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        let lines = ctx.get_int("chat") + 1;
        ctx.set_var("chat", lines.to_string());
        if lines >= WORLD_CHAT_COUNT {
            ctx.set_cond(2, true);
        }
        ctx.send_npc_log_list();
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
