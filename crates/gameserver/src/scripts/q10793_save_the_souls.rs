//! Save the Souls (10793) — port of
//! `dist/game/data/scripts/quests/Q10793_SaveTheSouls/`: after 10792, Hatuba
//! has an Ertheia mage kill two hundred undead in the Forest of the Dead.
//! F176: the start button checks nothing; the port checks race, level and
//! class.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10793_SaveTheSouls";

const HATUBA: i32 = 33849;
const MONSTERS: [i32; 11] = [
    18119, // Corpse of Deadman
    21547, // Corrupted Knight
    21548, // Resurrected Knight
    21549, // Corrupted Royal Guard
    21551, // Resurrected Royal Guard
    21553, // Trampled Man
    21555, // Slaughter Executioner
    21557, // Bone Snatcher
    21559, // Bone Maker
    21560, // Bone Shaper
    21561, // Sacrificed Man
];
pub(super) const MIN_LEVEL: i32 = 65;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const KILL_COUNT: &str = "KillCount";
const KILL_THE_UNDEAD: i32 = 579311;

/// Race, level and class — the start conditions 10793 and 10794 share.
pub(super) fn ertheia_mage_start_condition_html(ctx: &mut QuestCtx) -> Option<String> {
    if ctx.player_race() != ERTHEIA {
        return Some("33849-00.htm".to_string());
    }
    let refused = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some() || !ctx.is_mage_class();
    refused.then(|| "33849-01.htm".to_string())
}

pub struct Q10793SaveTheSouls;

impl QuestScript for Q10793SaveTheSouls {
    fn id(&self) -> i32 {
        10793
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10793_SaveTheSouls"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HATUBA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HATUBA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ertheia_mage_start_condition_html(ctx)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33849-03.htm" | "33849-04.htm" => {}
            "33849-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33849-08.html" => {
                if ctx.is_started() && ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    if ctx.player_level() >= MIN_LEVEL {
                        ctx.add_exp_and_sp(86636593, 226);
                    }
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33849-02.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33849-06.html"
            } else {
                "33849-07.html"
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
        let count = ctx.get_int(KILL_COUNT) + 1;
        ctx.set_var(KILL_COUNT, count.to_string());
        if count >= 200 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let count = ctx.get_int(KILL_COUNT);
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) || count == 0 {
            return Vec::new();
        }
        vec![(KILL_THE_UNDEAD, true, count)]
    }
}
