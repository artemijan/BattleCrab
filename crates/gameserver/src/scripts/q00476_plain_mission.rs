//! Plain Mission (476) — port of
//! `dist/game/data/scripts/quests/Q00476_PlainMission/`, a daily quest for
//! levels 65–69: forty-five each of antelopes, bandersnatches, buffalo and
//! grendels in the Garden of Beasts, for Captain Andrei. F176: the start
//! button checks nothing; the port checks the level band.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00476_PlainMission";

const ADVENTURER: i32 = 32327;
const ANDREI: i32 = 31292;
/// Antelopes, bandersnatches, buffalo and grendels: each group's first id
/// names its kill counter.
const GROUPS: [[i32; 3]; 4] = [
    [21278, 21279, 21280],
    [21282, 21283, 21284],
    [21286, 21287, 21288],
    [21290, 21291, 21292],
];
const MONSTERS: [i32; 12] = [
    21278, 21279, 21280, 21282, 21283, 21284, 21286, 21287, 21288, 21290, 21291, 21292,
];
const NEEDED: i32 = 45;
const MIN_LEVEL: i32 = 65;
const MAX_LEVEL: i32 = 69;

fn counter(group: &[i32; 3]) -> String {
    format!("killed_{}", group[0])
}

pub struct Q00476PlainMission;

impl QuestScript for Q00476PlainMission {
    fn id(&self) -> i32 {
        476
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00476_PlainMission"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADVENTURER, ANDREI]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32327-02.htm" | "32327-03.htm" => {}
            "32327-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let adventurer = ctx.npc_id == ADVENTURER;
        let page = if ctx.is_created() {
            adventurer.then_some("32327-01.htm")
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                Some(if adventurer {
                    "32327-05.html"
                } else {
                    "31292-03.html"
                })
            } else if adventurer {
                Some("32327-06.html")
            } else {
                ctx.exit_quest_type(QuestType::Daily, true);
                ctx.give_adena(142_200, true);
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(4_685_175, 1_124);
                }
                Some("31292-01.html")
            }
        } else if adventurer && ctx.is_now_available() {
            ctx.set_state(state::CREATED);
            Some("32327-01.htm")
        } else if !adventurer && !ctx.is_now_available() {
            Some("31292-02.html")
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let Some(group) = GROUPS.iter().find(|g| g.contains(&ctx.npc_id)) else {
            return;
        };
        let key = counter(group);
        let killed = ctx.get_int(&key);
        if killed < NEEDED {
            ctx.set_var(&key, (killed + 1).to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if GROUPS.iter().all(|g| ctx.get_int(&counter(g)) == NEEDED) {
            ctx.set_cond(2, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        GROUPS
            .iter()
            .map(|g| (g[0], false, ctx.get_int(&counter(g))))
            .collect()
    }
}
