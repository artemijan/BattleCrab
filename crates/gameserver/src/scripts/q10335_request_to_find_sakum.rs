//! Request to Find Sakum (10335) — port of
//! `dist/game/data/scripts/quests/Q10335_RequestToFindSakum/`: Bathis sends
//! the player to Kallesin in the Ruins of Agony, who wants ten Skeleton
//! Trackers, ten Skeleton Bowmen, fifteen Ruin Spartoi and fifteen Ruin
//! Zombies; Zenath pays.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10335_RequestToFindSakum";

// NPCs
const BATHIS: i32 = 30332;
const KALLESIN: i32 = 33177;
const ZENATH: i32 = 33509;
const SKELETON_TRACKER: i32 = 20035;
const SKELETON_BOWMAN: i32 = 20051;
const RUIN_SPARTOI: i32 = 20054;
const RUIN_ZOMBIE: i32 = 20026;
const RUIN_ZOMBIE_LEADER: i32 = 20029;

const MIN_LEVEL: i32 = 23;
const MAX_LEVEL: i32 = 40;
const ERTHEIA: i32 = 6;

/// The counters and their caps; the Zombie Leader counts as a Ruin Zombie.
const COUNTERS: [(i32, i32); 4] = [
    (SKELETON_TRACKER, 10),
    (SKELETON_BOWMAN, 10),
    (RUIN_SPARTOI, 15),
    (RUIN_ZOMBIE, 15),
];

pub struct Q10335RequestToFindSakum;

fn killed(npc: i32) -> String {
    format!("killed_{npc}")
}

impl QuestScript for Q10335RequestToFindSakum {
    fn id(&self) -> i32 {
        10335
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10335_RequestToFindSakum"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BATHIS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BATHIS, KALLESIN, ZENATH]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            SKELETON_TRACKER,
            SKELETON_BOWMAN,
            RUIN_SPARTOI,
            RUIN_ZOMBIE,
            RUIN_ZOMBIE_LEADER,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("30332-08.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "30332-07.html")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30332-02.htm" | "33509-03.html" => Some(event.to_string()),
            "30332-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "33177-02.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, false);
                Some(event.to_string())
            }
            "33509-04.html" if ctx.is_cond(3) => {
                ctx.add_exp_and_sp(350000, 84);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(2) {
            return;
        }
        let slot = if ctx.npc_id == RUIN_ZOMBIE_LEADER {
            RUIN_ZOMBIE
        } else {
            ctx.npc_id
        };
        if let Some(&(_, cap)) = COUNTERS.iter().find(|(id, _)| *id == slot) {
            let n = ctx.get_int(&killed(slot));
            if n < cap {
                ctx.set_var(&killed(slot), (n + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
        if COUNTERS
            .iter()
            .all(|&(id, cap)| ctx.get_int(&killed(id)) == cap)
        {
            ctx.set_cond(3, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if ctx.npc_id == BATHIS {
                html = "30332-01.htm".to_string();
            }
        } else if ctx.is_started() {
            let page = match (ctx.npc_id, ctx.cond()) {
                (BATHIS, 1) => Some("30332-04.html"),
                (BATHIS, _) => Some("30332-05.html"),
                (KALLESIN, 1) => Some("33177-01.html"),
                (KALLESIN, 2) => Some("33177-03.html"),
                (KALLESIN, 3) => Some("33177-04.html"),
                (ZENATH, 1 | 2) => Some("33509-01.html"),
                (ZENATH, 3) => Some("33509-02.html"),
                _ => None,
            };
            if let Some(page) = page {
                html = page.to_string();
            }
        } else {
            html = match ctx.npc_id {
                BATHIS => "30332-06.html",
                KALLESIN => "33177-05.html",
                _ => "33509-05.html",
            }
            .to_string();
        }
        Some(html)
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.is_started() && ctx.is_cond(2) {
            return COUNTERS
                .iter()
                .map(|&(id, _)| (id, false, ctx.get_int(&killed(id))))
                .collect();
        }
        Vec::new()
    }
}
