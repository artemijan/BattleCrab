//! Jinia Guild Hideouts 1 and 2 (instance templates 140 and 141) — port of
//! `dist/game/data/scripts/instances/JiniaGuildHideout1/` and `…2/`, the
//! same script for two quests: Rafforty lets the player into a hideout of
//! their own, and the first entry makes the quest's cond 2. Hideouts 3 and 4
//! come with 10286 and 10287.
//!
//! F207: the world closes when the player leaves, and hideout 1 took only
//! cond 1, so whoever left before Jinia's last page could never go back;
//! hideout 2 put the quest back to cond 2 on every return and had no Sirra
//! for a player who had already called her. The port lets the player back in
//! while the quest's hideout talk is on, sets cond 2 only once and brings
//! Sirra again.

use super::{q10284_acquisition_of_divine_sword as q10284, q10285_meeting_sirra as q10285};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const RAFFORTY: i32 = 32020;

pub struct JiniaGuildHideout {
    name: &'static str,
    quest: &'static str,
    template: [i32; 1],
}

pub const HIDEOUT_1: JiniaGuildHideout = JiniaGuildHideout {
    name: "JiniaGuildHideout1",
    quest: q10284::QUEST_NAME,
    template: [140],
};
pub const HIDEOUT_2: JiniaGuildHideout = JiniaGuildHideout {
    name: "JiniaGuildHideout2",
    quest: q10285::QUEST_NAME,
    template: [141],
};

impl QuestScript for JiniaGuildHideout {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        "instances/JiniaGuildHideout"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAFFORTY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RAFFORTY]
    }
    fn instance_templates(&self) -> &[i32] {
        &self.template
    }

    fn on_event(&self, _ctx: &mut QuestCtx, _event: &str) -> Option<String> {
        None
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let on = ctx
            .with_other_quest(self.quest, |qs| {
                qs.has_qs() && qs.is_started() && qs.is_memo_state(1)
            })
            .unwrap_or(false);
        if on {
            ctx.enter_instance(self.template[0]);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, world: i32, first_enter: bool) {
        if !first_enter {
            return;
        }
        ctx.with_other_quest(self.quest, |qs| {
            if qs.has_qs() && qs.is_cond(1) {
                qs.set_cond(2, true);
            }
        });
        if self.quest == q10285::QUEST_NAME {
            ctx.with_other_quest(self.quest, |qs| {
                if q10285::hideout_step(qs) == q10285::SIRRA_WAITS {
                    q10285::bring_sirra(qs, world);
                }
            });
        }
    }
}
