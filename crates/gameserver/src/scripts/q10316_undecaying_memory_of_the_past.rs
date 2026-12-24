//! Undecaying Memory of the Past (10316) — port of
//! `dist/game/data/scripts/quests/Q10316_UndecayingMemoryOfThePast/`: Opera
//! wants Spezion put back to sleep. F217.

use super::q10315_to_the_prison_of_darkness::QUEST_NAME as PRISON_OF_DARKNESS;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10316_UndecayingMemoryOfThePast";

const OPERA: i32 = 32946;
const SPEZION: i32 = 25779;
/// The Corroded Giant's Warsmith's Holder, Reorin's Mold, Arcsmith's Anvil
/// and Warsmith's Mold.
const GIANTS_MATERIALS: [(i32, i64); 4] = [(19305, 1), (19306, 1), (19307, 1), (19308, 1)];
const ENCHANT_ARMOR_R: i32 = 17527;
const POUCH: i32 = 34861;
const MIN_LEVEL: i32 = 90;

pub struct Q10316UndecayingMemoryOfThePast;

impl QuestScript for Q10316UndecayingMemoryOfThePast {
    fn id(&self) -> i32 {
        10316
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10316_UndecayingMemoryOfThePast"
    }
    fn start_npcs(&self) -> &[i32] {
        &[OPERA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[OPERA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SPEZION]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some("32946-00.htm".to_string());
        }
        (!ctx.other_quest_completed(PRISON_OF_DARKNESS)).then(|| "32946-00a.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32946-02.htm" | "32946-03.htm" | "32946-04.htm" => {}
            "32946-08.html" if ctx.is_cond(2) => {}
            "32946-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "material" | "enchant" | "pouch" if ctx.is_cond(2) => {
                let gift: &[(i32, i64)] = match event {
                    "material" => &GIANTS_MATERIALS,
                    "enchant" => &[(ENCHANT_ARMOR_R, 2)],
                    _ => &[(POUCH, 2)],
                };
                for &(item, count) in gift {
                    ctx.give_items(item, count);
                }
                ctx.add_exp_and_sp(54_093_924, 12_982);
                ctx.exit_quest(false, true);
                return Some("32946-09.html".to_string());
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            "32946-01.htm"
        } else if ctx.is_completed() {
            "Complete.html"
        } else if ctx.is_cond(1) {
            "32946-06.html"
        } else {
            "32946-07.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, false) {
            ctx.retarget(member);
            if ctx.is_cond(1) && ctx.in_range_of_npc(member, range, true) {
                ctx.set_cond(2, true);
            }
        }
    }
}
