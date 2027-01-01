use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills::{self, Reach};
use crate::scripts::quests::q10310_twisted_creation_tree::QUEST_NAME as CREATION_TREE;

pub const QUEST_NAME: &str = "Q10312_AbandonedGodsCreature";

const HORPINA: i32 = 33031;
const APHERUS: i32 = 25775;
const GIFTS: [&[(i32, i64)]; 3] = [
    &[(19305, 1), (19306, 1), (19307, 1), (19308, 1)],
    &[(17527, 2)],
    &[(34861, 2)],
];
const MIN_LEVEL: i32 = 90;

/// Ends this quest and 10316 at cond 2 with the experience and the gift of the
/// pressed button, one of `buttons`. `None` for another event or step.
pub(in crate::scripts) fn choose_gift(
    ctx: &mut QuestCtx,
    event: &str,
    buttons: [&str; 3],
    (exp, sp): (i64, i64),
) -> Option<()> {
    let choice = buttons.iter().position(|button| *button == event)?;
    if !ctx.is_cond(2) {
        return None;
    }
    for &(item, count) in GIFTS[choice] {
        ctx.give_items(item, count);
    }
    ctx.add_exp_and_sp(exp, sp);
    ctx.exit_quest(false, true);
    Some(())
}

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33031-00.htm"),
    (Finished(CREATION_TREE), "33031-00.htm"),
];

const TALK: &[TalkPage] = &[
    (ANY, Created, "33031-01.htm"),
    (ANY, At(1), "33031-05.html"),
    (ANY, Started, "33031-07.html"),
    (ANY, Completed, "Complete.html"),
];

pub struct Q10312AbandonedGodsCreature;

impl QuestScript for Q10312AbandonedGodsCreature {
    fn id(&self) -> i32 {
        10312
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10312_AbandonedGodsCreature"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HORPINA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HORPINA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[APHERUS]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33031-02.htm" | "33031-03.htm" | "33031-06.html" => {}
            "33031-04.htm" => {
                ctx.accept_quest()?;
            }
            _ => {
                let buttons = ["gift1", "gift2", "gift3"];
                choose_gift(ctx, event, buttons, (46_847_289, 11_243))?;
                return Some("33031-08.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_party_near(ctx, false, Reach::Centres);
    }
}
