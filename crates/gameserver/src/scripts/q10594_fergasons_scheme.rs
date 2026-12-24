//! Fergason's Scheme (10594) — port of
//! `dist/game/data/scripts/quests/Q10594_FergasonsScheme/`: Sizrak, Aku and
//! 200 kills in the Seed of Hellfire. F176 on the start button. F225: the two
//! Kundas who stand among the others did not count. Round 22: the kill count
//! is sent at login (Java's `ON_PLAYER_LOGIN` listener), so the tracker shows
//! it again after a relog.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const FERGASON: i32 = 33681;
const SIZRAK: i32 = 33669;
const AKU: i32 = 33671;
const MONSTERS: [i32; 21] = [
    23213, // Beggar Zofan
    23214, // Beggar Zofan
    23227, // Beggar Zofan
    23228, // Beggar Zofan
    23215, // Zofan
    23216, // Zofan
    23229, // Zofan
    23230, // Zofan
    23217, // Young Zofan
    23218, // Young Zofan
    23231, // Young Zofan
    23232, // Young Zofan
    23219, // Engineer Zofan
    23237, // Engineer Zofan
    23220, // Kunda Watchman
    23224, // Kunda Guardian
    23225, // Kunda Berserker
    23226, // Kunda Executor
    23235, // Kunda
    23236, // Kunda
    19265, // Kunda Lord
];
const SEED_OF_HELLFIRE_MONSTER: i32 = 19701;
const MIN_LEVEL: i32 = 97;
const KILL_COUNT: i32 = 200;
const KILLED_COUNT: &str = "KILLED_COUNT";
const ADENA: i32 = 57;

pub struct Q10594FergasonsScheme;

impl QuestScript for Q10594FergasonsScheme {
    fn id(&self) -> i32 {
        10594
    }
    fn name(&self) -> &'static str {
        "Q10594_FergasonsScheme"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10594_FergasonsScheme"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FERGASON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FERGASON, SIZRAK, AKU]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "maestro_ferguson_q10594_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "maestro_ferguson_q10594_03.htm" | "maestro_ferguson_q10594_04.htm" => {}
            "maestro_ferguson_q10594_05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "sofa_sizraku_q10594_02.htm" if ctx.is_cond(1) => ctx.set_cond(2, false),
            "sofa_aku_q10594_02.htm" if ctx.is_cond(3) => ctx.set_cond(4, false),
            "maestro_ferguson_q10594_11.htm" if ctx.is_cond(5) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest(false, true);
                ctx.give_items(ADENA, 2_344_896);
                ctx.add_exp_and_sp(8_076_389_850, 8_076_330);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        if ctx.is_created() {
            return Some(if ctx.npc_id == FERGASON {
                "maestro_ferguson_q10594_01.htm".to_string()
            } else {
                ctx.no_quest_html()
            });
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (FERGASON, 1) => "maestro_ferguson_q10594_06.htm",
            (FERGASON, 2) => {
                ctx.set_cond(3, false);
                "maestro_ferguson_q10594_07.htm"
            }
            (FERGASON, 3) => "maestro_ferguson_q10594_08.htm",
            (FERGASON, 4) => "maestro_ferguson_q10594_09.htm",
            (FERGASON, 5) => "maestro_ferguson_q10594_10.htm",
            (SIZRAK, 1) => "sofa_sizraku_q10594_01.htm",
            (SIZRAK, 2) => "sofa_sizraku_q10594_03.htm",
            (SIZRAK, 3) => "sofa_sizraku_q10594_04.htm",
            (SIZRAK, 4) => "sofa_sizraku_q10594_05.htm",
            (SIZRAK, 5) => "sofa_sizraku_q10594_06.htm",
            (AKU, 1 | 2) => "sofa_aku_q10594_03.htm",
            (AKU, 3) => "sofa_aku_q10594_01.htm",
            (AKU, 4) => "sofa_aku_q10594_04.htm",
            (AKU, 5) => "sofa_aku_q10594_05.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_started() || !ctx.is_cond(4) {
            return;
        }
        let killed = ctx.get_int(KILLED_COUNT) + 1;
        ctx.set_var(KILLED_COUNT, killed.to_string());
        ctx.play_sound(quest_sounds::ITEMGET);
        ctx.send_npc_log_list();
        if killed >= KILL_COUNT {
            ctx.set_cond(5, true);
        }
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_started() || !ctx.is_cond(4) {
            return Vec::new();
        }
        vec![(SEED_OF_HELLFIRE_MONSTER, false, ctx.get_int(KILLED_COUNT))]
    }
}
