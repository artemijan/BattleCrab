//! In Search of the Eye of Argos (10416) — port of
//! `dist/game/data/scripts/quests/Q10416_InSearchOfTheEyeOfArgos/`: Janitt
//! (whom 10414 and 10415 lead to, though no finished quest is required) has
//! a non-Ertheia player kill two hundred beasts of
//! the valley at the Wall of Argos, then seek out the Eye of Argos. F176:
//! the start button checks nothing; the port checks race and level.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10416_InSearchOfTheEyeOfArgos";

// NPCs
const JANITT: i32 = 33851;
const EYE_OF_ARGOS: i32 = 31683;
/// The beasts of the valley, hunted by 10416, 10796 and 10797.
pub(super) const MONSTERS: [i32; 8] = [
    21294, // Canyon Antelope
    21296, // Canyon Bandersnatch
    23311, // Valley Buffalo
    23312, // Valley Grendel
    21295, // Canyon Antelope Slave
    21297, // Canyon Bandersnatch Slave
    21299, // Valley Buffalo Slave
    21304, // Valley Grendel Slave
];
const MIN_LEVEL: i32 = 70;
const MAX_LEVEL: i32 = 75;
const ERTHEIA: i32 = 6;
const KILL_COUNT: &str = "KillCount";
const DEFEAT_THE_BEASTS_OF_THE_VALLEY: i32 = 541611;

pub struct Q10416InSearchOfTheEyeOfArgos;

impl QuestScript for Q10416InSearchOfTheEyeOfArgos {
    fn id(&self) -> i32 {
        10416
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10416_InSearchOfTheEyeOfArgos"
    }
    fn start_npcs(&self) -> &[i32] {
        &[JANITT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[JANITT, EYE_OF_ARGOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33851-06.html".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33851-07.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33851-02.htm" | "33851-03.htm" => {}
            "33851-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31683-02.html" if ctx.is_started() && ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(178732196, 261);
                ctx.give_story_quest_reward();
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let janitt = ctx.npc_id == JANITT;
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if janitt {
                html = "33851-01.htm".to_string();
            }
        } else if ctx.is_started() {
            if ctx.is_cond(1) && janitt {
                html = "33851-05.html".to_string();
            }
            if ctx.is_cond(2) && !janitt {
                html = "31683-01.html".to_string();
            }
        } else if janitt {
            html = ctx.already_completed_html();
        }
        Some(html)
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
        vec![(DEFEAT_THE_BEASTS_OF_THE_VALLEY, true, count)]
    }
}
