//! The Broken Device (10784) — port of
//! `dist/game/data/scripts/quests/Q10784_TheBrokenDevice/`, the Ertheia
//! counterpart of 10403: Novian's two hundred broken device fragments from
//! the plateau.
//!
//! F176: Novian's start button checks nothing; the port checks his offer.

use super::q10403_the_guardian_giant::PLATEAU_MONSTERS;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10784_TheBrokenDevice";

const NOVIAN: i32 = 33866;
const BROKEN_MAGIC_DEVICE_FRAGMENT: i32 = 39723;
const SOULSHOT: i32 = 1466;
const SPIRITSHOT: i32 = 3951;
const PAULINA_EQUIPMENT_SET: i32 = 46851;
const BLESSED_SCROLL_OF_ESCAPE: i32 = 33640;

const MIN_LEVEL: i32 = 56;
const MAX_LEVEL: i32 = 61;
const ERTHEIA: i32 = 6;

pub struct Q10784TheBrokenDevice;

impl QuestScript for Q10784TheBrokenDevice {
    fn id(&self) -> i32 {
        10784
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10784_TheBrokenDevice"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NOVIAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NOVIAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &PLATEAU_MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[BROKEN_MAGIC_DEVICE_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some("33866-00.html".to_string());
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33866-01.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(super::q10783_traces_of_an_ambush::QUEST_NAME))
            .then(|| "33866-01.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33866-03.htm" | "33866-04.htm" => {}
            "33866-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33866-08.html" => {
                if ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    ctx.give_adena(990000, true);
                    ctx.give_items(SOULSHOT, 6000);
                    ctx.give_items(SPIRITSHOT, 6000);
                    ctx.give_items(BLESSED_SCROLL_OF_ESCAPE, 3);
                    ctx.give_items(PAULINA_EQUIPMENT_SET, 1);
                    ctx.add_exp_and_sp(14369328, 1578);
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
            "33866-02.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33866-06.html"
            } else {
                "33866-07.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        ctx.give_items(BROKEN_MAGIC_DEVICE_FRAGMENT, 1);
        if ctx.quest_items_count(BROKEN_MAGIC_DEVICE_FRAGMENT) >= 200 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
