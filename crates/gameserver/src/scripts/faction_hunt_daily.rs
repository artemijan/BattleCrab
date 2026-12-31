//! Cond 2 and 3 are the two missions (200 and 400 kills) under way, 4 and 5 the
//! same missions done.

use super::quest_kinds::faction_daily::Missions;
use super::quest_kinds::kills;
use crate::game_loop::quests::tables::StartRule;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const KILLED: &str = "AncientGhosts";

pub(super) struct FactionHuntDaily {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    pub monsters: &'static [i32],
    pub start: &'static [StartRule],
    pub missions: Missions,
    pub kill_log: i32,
}

impl QuestScript for FactionHuntDaily {
    fn id(&self) -> i32 {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn html_dir(&self) -> &'static str {
        self.html_dir
    }

    fn start_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.missions.npc)
    }

    fn talk_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.missions.npc)
    }

    fn kill_npcs(&self) -> &[i32] {
        self.monsters
    }

    fn start_rules(&self) -> &[StartRule] {
        self.start
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        self.missions.on_event(ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        self.missions.on_talk(ctx)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.retarget_random_party_member(-1, 3) {
            self.missions.count(ctx, KILLED, 200);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_mission(ctx, self.kill_log, KILLED)
    }
}
