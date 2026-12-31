use crate::game_loop::quests::tables::{
    ANY, DONE_FOR_TODAY, TalkPage,
    When::{At, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quest_kinds::kills;
use crate::scripts::quests::q00561_basic_mission_harnak_underground_ruins;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00580_BeyondTheMemories";
const HADEL: i32 = 33344;
#[rustfmt::skip]
const MONSTERS: [i32; 18] = [
    22931, 22932, 22933,
    22934,
    22935, 22936,
    22937,
    22938,
    23349,
    22939, 22940, 22941, 22942, 22943, 22944, 22945, 22946, 23350,
];
const MIN_LEVEL: i32 = 85;
const NEEDED: i32 = 200;
const KILLS: &str = "AncientGhosts";
const HARNAK_UNDERGROUND_RUINS: (i32, i32, i32) = (-114_700, 147_909, -7715);
const DEFEAT_MONSTERS: i32 = 58011;

const TALK: &[TalkPage] = &[
    (ANY, DoneToday, DONE_FOR_TODAY),
    (ANY, Created, "33344-01.htm"),
    (ANY, At(1), "33344-04.htm"),
    (ANY, Started, "33344-05.html"),
];

pub struct Q00580BeyondTheMemories;

impl QuestScript for Q00580BeyondTheMemories {
    fn id(&self) -> i32 {
        580
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00580_BeyondTheMemories"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HADEL]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HADEL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some(ctx.no_quest_html());
        }
        let mission = q00561_basic_mission_harnak_underground_ruins::QUEST_NAME;
        (ctx.other_quest_cond(mission) == 0).then(|| "33344-01.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33344-02.htm" | "33344-03.htm" => {}
            "33344-04.htm" => {
                ctx.accept_quest()?;
            }
            "gotoharnak" => {
                if ctx.is_started() {
                    let (x, y, z) = HARNAK_UNDERGROUND_RUINS;
                    ctx.teleport_to(x, y, z);
                }
                return None;
            }
            "33344-06.html" if ctx.is_cond(2) => {
                ctx.add_exp_and_sp(231_860_550, 231_840);
                ctx.give_adena(505_080, false);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let kills = ctx.get_int(KILLS) + 1;
        ctx.set_var(KILLS, kills.to_string());
        ctx.play_sound(quest_sounds::ITEMGET);
        if kills >= NEEDED {
            ctx.set_cond(2, true);
        }
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log(ctx, 1, (DEFEAT_MONSTERS, true), KILLS)
    }
}
