use crate::game_loop::quests::tables::{
    Cond::{Finished, Levels},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10371_GraspThyPower";

const GERKENSHTEIN: i32 = 33648;
const TARGETS: [(i32, i32); 5] = [(23181, 12), (23182, 12), (23183, 8), (23184, 8), (23185, 5)];
const MONSTERS: [i32; 5] = [23181, 23182, 23183, 23184, 23185];
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 81;

const START: &[StartRule] = &[
    (Levels(MIN_LEVEL, MAX_LEVEL), "no_level.htm"),
    (
        Finished(super::q10370_menacing_times::QUEST_NAME),
        "restriction.html",
    ),
];

pub struct Q10371GraspThyPower;

impl QuestScript for Q10371GraspThyPower {
    fn id(&self) -> i32 {
        10371
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10371_GraspThyPower"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GERKENSHTEIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GERKENSHTEIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "33648-02.htm" | "33648-03.htm" | "33648-07.html" => {}
            "33648-04.htm"
                if ctx.is_created()
                    && self.start_condition_html(ctx).is_none()
                    && ctx.is_in_category("FOURTH_CLASS_GROUP") =>
            {
                ctx.start_quest();
            }
            "33648-08.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.add_exp_and_sp(22_641_900, 5434);
                ctx.give_items(57, 484_990);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() && ctx.is_in_category("FOURTH_CLASS_GROUP") {
            "33648-01.htm"
        } else if ctx.is_started() && ctx.is_cond(1) {
            "33648-05.html"
        } else if ctx.is_started() && ctx.is_cond(2) {
            "33648-06.html"
        } else if ctx.is_completed() {
            "complete.htm"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killer = ctx.player;
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let npc_id = ctx.npc_id;
        if let Some(&(_, needed)) = TARGETS.iter().find(|(id, _)| *id == npc_id) {
            let key = npc_id.to_string();
            let kills = ctx.get_int(&key);
            if kills < needed {
                ctx.set_var(&key, (kills + 1).to_string());
                // The killer hears the sound, not the member who took the
                // credit.
                let member = ctx.player;
                ctx.retarget(killer);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.retarget(member);
            }
        }
        let log: Vec<_> = TARGETS
            .iter()
            .map(|&(id, _)| (id, false, ctx.get_int(&id.to_string())))
            .collect();
        ctx.send_npc_log(&log);
        if TARGETS
            .iter()
            .all(|&(id, needed)| ctx.get_int(&id.to_string()) >= needed)
        {
            ctx.set_cond(2, true);
        }
    }
}
