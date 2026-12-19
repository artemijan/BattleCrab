//! Sayhas Energy (932) — port of
//! `dist/game/data/scripts/quests/Q00932_SayhasEnergy/`: Two or four hundred
//! of Sayha's creatures for Belas, daily, from 102 after "Unbelievable Sight",
//! with the Unworldly Visitors' trust. F176 on the start button. F237: the
//! larger missions could be taken by a forged button, or changed for another
//! once under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const BELAS: i32 = 34056;
const MONSTERS: [i32; 2] = [23545, 23554];
const UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX: i32 = 47181;
const UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX: i32 = 47182;
const UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX: i32 = 47183;
const MIN_LEVEL: i32 = 102;
const SELECT_QUEST_STAGE_15: i32 = 93211;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::UnworldlyVisitors)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..5 => "34056-04.htm",
        _ => "34056-04a.htm",
    }
}
const KILLED: &str = "AncientGhosts";
pub struct Q00932SayhasEnergy;

impl QuestScript for Q00932SayhasEnergy {
    fn id(&self) -> i32 {
        932
    }

    fn name(&self) -> &'static str {
        "Q00932_SayhasEnergy"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00932_SayhasEnergy"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BELAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BELAS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10831_UnbelievableSight")
            || ctx.faction_level(Faction::UnworldlyVisitors) < 4)
            .then(|| "34056-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34056-02.htm" | "34056-03.htm" | "34056-04.htm" | "34056-04a.htm"
            | "34056-06.html" | "34056-06a.html" => {}
            "select_mission" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                return Some(missions(ctx).to_string());
            }
            "return" => {
                return Some(missions(ctx).to_string());
            }
            "34056-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34056-07a.html" if ctx.is_cond(1) && trust(ctx) >= 5 => {
                ctx.set_cond(3, true);
            }
            "34056-10.html" if ctx.cond() > 3 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let size = ctx.cond() - 3;
                let (rare, some, most) = match size {
                    1 => (
                        UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
                    ),
                    _ => (
                        UNWORLDLY_VISITORS_ADVANCED_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_BASIC_SUPPLY_BOX,
                        UNWORLDLY_VISITORS_INTERMEDIATE_SUPPLY_BOX,
                    ),
                };
                let prize = match ctx.roll(100) {
                    ..2 => rare,
                    2..20 => some,
                    _ => most,
                };
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(
                    22_221_427_950 * i64::from(size),
                    22_221_360 * i64::from(size),
                );
                ctx.add_faction_points(Faction::UnworldlyVisitors, 100 * size);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34056-01.htm",
            (_, 1) if ctx.is_started() => missions(ctx),
            (_, 2) if ctx.is_started() => "34056-08.html",
            (_, 3) if ctx.is_started() => "34056-08a.html",
            (_, _) if ctx.is_started() => "34056-09.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(-1, 3) {
            return;
        }
        let cond = ctx.cond();
        if !(2..=3).contains(&cond) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        if killed >= (cond - 1) * 200 {
            ctx.set_cond(cond + 2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![(SELECT_QUEST_STAGE_15, true, ctx.get_int(KILLED))]
    }
}
