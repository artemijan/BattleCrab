//! Embryo in the Swamp of Screams (10410) — port of
//! `dist/game/data/scripts/quests/Q10410_EmbryoInTheSwampOfScreams/`: after 10409, Dokara wants
//! three hundred embryos killed; every stakato monster a player on the quest
//! kills calls one up to avenge it. F176: the start button checks nothing;
//! the port checks race, class group, level and 10409.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10410_EmbryoInTheSwampOfScreams";

const DOKARA: i32 = 33847;
const EMBRYO: i32 = 27508;
const MONSTERS: [i32; 10] = [
    21508, // Splinter Stakato
    21509, // Splinter Stakato Worker
    21510, // Splinter Stakato Soldier
    21511, // Splinter Stakato Drone
    21513, // Needle Stakato
    21514, // Needle Stakato Worker
    21515, // Needle Stakato Soldier
    21516, // Needle Stakato Drone
    21517, // Needle Stakato Drone
    21518, // Frenzied Stakato Soldier
];
const MIN_LEVEL: i32 = 65;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const KILL_COUNT: &str = "KillCount";
const YOU_DARE_INTERFERE_WITH_EMBRYO: i32 = 1802372;
/// The kill list: the zone's monsters and the embryo.
const KILL_NPCS: [i32; 11] = {
    let mut ids = [EMBRYO; 11];
    let mut i = 0;
    while i < 10 {
        ids[i] = MONSTERS[i];
        i += 1;
    }
    ids
};

pub struct Q10410EmbryoInTheSwampOfScreams;

impl QuestScript for Q10410EmbryoInTheSwampOfScreams {
    fn id(&self) -> i32 {
        10410
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10410_EmbryoInTheSwampOfScreams"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DOKARA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DOKARA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33847-09.html".to_string());
        }
        let refused = !ctx.is_in_category("FIGHTER_GROUP")
            || ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some()
            || !ctx.other_quest_completed(
                super::q10409_a_suspicious_vagabond_in_the_swamp::QUEST_NAME,
            );
        refused.then(|| "33847-08.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33847-02.htm" | "33847-03.htm" => {}
            "33847-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33847-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(161046201, 4072);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33847-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33847-05.html"
            } else {
                "33847-06.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        if ctx.npc_id == EMBRYO {
            let count = ctx.get_int(KILL_COUNT) + 1;
            ctx.set_var(KILL_COUNT, count.to_string());
            if count >= 300 {
                ctx.set_cond(2, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            return;
        }
        let Some(at) = ctx.npc_location(ctx.npc) else {
            return;
        };
        let player = ctx.player;
        if let Some(embryo) = ctx.add_spawn(EMBRYO, at, false, 60_000, 0) {
            ctx.npc_attack_player_desire(embryo, player);
            ctx.npc_say_of(embryo, YOU_DARE_INTERFERE_WITH_EMBRYO);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(EMBRYO, false, ctx.get_int(KILL_COUNT))]
    }
}
