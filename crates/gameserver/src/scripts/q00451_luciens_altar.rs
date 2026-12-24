//! Lucien's Altar (451) — port of
//! `dist/game/data/scripts/quests/Q00451_LuciensAltar/`: Daichir's daily
//! from 80, five Replenished Beads to discharge, one at each of Lucien's
//! five altars. F176: the start button checks nothing, and gave five more
//! beads on every press; the port checks level and starts once.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00451_LuciensAltar";

const DAICHIR: i32 = 30537;
const ALTARS: [i32; 5] = [32706, 32707, 32708, 32709, 32710];
const TALK_NPCS: [i32; 6] = [32706, 32707, 32708, 32709, 32710, DAICHIR];
const REPLENISHED_BEAD: i32 = 14877;
const DISCHARGED_BEAD: i32 = 14878;
const MIN_LEVEL: i32 = 80;

pub struct Q00451LuciensAltar;

impl QuestScript for Q00451LuciensAltar {
    fn id(&self) -> i32 {
        451
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00451_LuciensAltar"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DAICHIR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &TALK_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[REPLENISHED_BEAD, DISCHARGED_BEAD]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30537-02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30537-04.htm" => {}
            "30537-05.htm" => {
                // J, fixed: Java's re-press gives five more beads.
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(REPLENISHED_BEAD, 5);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        if npc == DAICHIR {
            if ctx.is_completed() {
                if !ctx.is_now_available() {
                    return Some("30537-03.html".to_string());
                }
                ctx.set_state(state::CREATED);
            }
            if ctx.is_created() {
                let page = if ctx.player_level() >= MIN_LEVEL {
                    "30537-01.htm"
                } else {
                    "30537-02.htm"
                };
                return Some(page.to_string());
            }
            if ctx.is_cond(1) {
                let any = ALTARS.iter().any(|a| ctx.get_int(&a.to_string()) != 0);
                return Some(
                    if any {
                        "30537-10.html"
                    } else {
                        "30537-09.html"
                    }
                    .to_string(),
                );
            }
            ctx.exit_quest_type(QuestType::Daily, true);
            ctx.give_adena(742_800, true);
            if ctx.player_level() >= MIN_LEVEL {
                ctx.add_exp_and_sp(13_773_960, 3_305);
            }
            return Some("30537-08.html".to_string());
        }
        if !ctx.is_started() || !ctx.is_cond(1) || ctx.quest_items_count(REPLENISHED_BEAD) == 0 {
            return Some(ctx.no_quest_html());
        }
        let key = npc.to_string();
        if ctx.get_int(&key) != 0 {
            return Some("findother.html".to_string());
        }
        ctx.set_var(&key, "1".to_string());
        ctx.take_items(REPLENISHED_BEAD, 1);
        ctx.give_items(DISCHARGED_BEAD, 1);
        ctx.play_sound(quest_sounds::ITEMGET);
        if ctx.quest_items_count(DISCHARGED_BEAD) >= 5 {
            ctx.set_cond(2, true);
        }
        Some("recharge.html".to_string())
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() {
            return Vec::new();
        }
        let count = ctx.quest_items_count(DISCHARGED_BEAD) as i32;
        vec![(DISCHARGED_BEAD, false, count)]
    }
}
