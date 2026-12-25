//! Beyond the Memories (580) — port of
//! `dist/game/data/scripts/quests/Q00580_BeyondTheMemories/`: Hadel's daily
//! for who has Penny's mission 561: 200 ghosts in the Harnak Underground
//! Ruins.
//!
//! F176 on the start button. F212: the way into the ruins was open to
//! anyone who had talked to Hadel once, the reward page thanked at any step,
//! and a party's kill could fall to a member who had finished.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quests::q00561_basic_mission_harnak_underground_ruins;
use data::model::quest::state;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00580_BeyondTheMemories";
const HADEL: i32 = 33344;
#[rustfmt::skip]
const MONSTERS: [i32; 18] = [
    22931, 22932, 22933, // Krakia Bathus, Carcass, Lotus
    22934, // Rakzan
    22935, 22936, // Weiss Khan, Ele
    22937, // Bamonti
    22938, // Seknus
    23349, // Noctum
    22939, 22940, 22941, 22942, 22943, 22944, 22945, 22946, 23350, // Demonic ones
];
const MIN_LEVEL: i32 = 85;
const NEEDED: i32 = 200;
/// How many ghosts have fallen; Java's name.
const KILLS: &str = "AncientGhosts";
const HARNAK_UNDERGROUND_RUINS: (i32, i32, i32) = (-114700, 147909, -7715);
/// `NpcStringId.DEFEAT_MONSTERS_IN_THE_UNDERGROUND_RUINS`.
const DEFEAT_MONSTERS: i32 = 58011;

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
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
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
        let page = if ctx.is_created() {
            "33344-01.htm"
        } else if ctx.is_cond(1) {
            "33344-04.htm"
        } else {
            "33344-05.html"
        };
        Some(page.to_string())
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
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(DEFEAT_MONSTERS, true, ctx.get_int(KILLS))]
    }
}
