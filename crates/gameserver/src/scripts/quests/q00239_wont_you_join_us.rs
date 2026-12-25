//! Won't You Join Us? (239) — port of
//! `dist/game/data/scripts/quests/Q00239_WontYouJoinUs/`: Athenia's errand
//! after Winds of Change (237) for a player holding the Support
//! Certificate, and not for one who sided with Helvetica (238): ten
//! Destroyed Machine Pieces from the Waste Landfill Machines, then twenty
//! Enchanted Golem Fragments. F176: the start button checked nothing; the
//! port checks what the talk does. F205: the talk took the pieces before
//! the button that moves the quest on, so a player who closed that page
//! was stuck at cond 2 for good; the port takes them at the button. Round
//! 9: the buttons are answered only at Athenia.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00239_WontYouJoinUs";

const ATHENIA: i32 = 32643;
const WASTE_LANDFILL_MACHINE: i32 = 18805;
const SUPPRESSOR: i32 = 22656;
const EXTERMINATOR: i32 = 22657;
const DESTROYED_MACHINE_PIECE: i32 = 14869;
const ENCHANTED_GOLEM_FRAGMENT: i32 = 14870;
const PIECES_NEEDED: i64 = 10;
const FRAGMENTS_NEEDED: i64 = 20;
const CHANCE_FOR_FRAGMENT: i32 = 80;
const MIN_LEVEL: i32 = 82;

pub struct Q00239WontYouJoinUs;

impl QuestScript for Q00239WontYouJoinUs {
    fn id(&self) -> i32 {
        239
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00239_WontYouJoinUs"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ATHENIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ATHENIA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[WASTE_LANDFILL_MACHINE, SUPPRESSOR, EXTERMINATOR]
    }
    fn quest_items(&self) -> &[i32] {
        &[DESTROYED_MACHINE_PIECE, ENCHANTED_GOLEM_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.other_quest_completed(
            crate::scripts::quests::q00238_success_failure_of_business::QUEST_NAME,
        ) {
            return Some("32643-12.html".to_string());
        }
        let ready = ctx
            .other_quest_completed(crate::scripts::quests::q00237_winds_of_change::QUEST_NAME)
            && ctx.player_level() >= MIN_LEVEL
            && ctx.quest_items_count(
                crate::scripts::quests::q00237_winds_of_change::SUPPORT_CERTIFICATE,
            ) > 0;
        (!ready).then(|| "32643-00.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() || ctx.npc_id != ATHENIA {
            return None;
        }
        match event {
            "32643-02.htm" => {}
            "32643-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32643-07.html" => {
                if !ctx.is_cond(2)
                    || ctx.quest_items_count(DESTROYED_MACHINE_PIECE) != PIECES_NEEDED
                {
                    return None;
                }
                ctx.take_items(DESTROYED_MACHINE_PIECE, -1);
                ctx.set_cond(3, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            "32643-11.html"
        } else if ctx.is_created() {
            if let Some(page) = self.start_condition_html(ctx) {
                return Some(page);
            }
            "32643-01.htm"
        } else if ctx.is_cond(1) {
            if ctx.quest_items_count(DESTROYED_MACHINE_PIECE) > 0 {
                "32643-05.html"
            } else {
                "32643-04.html"
            }
        } else if ctx.is_cond(2) && ctx.quest_items_count(DESTROYED_MACHINE_PIECE) == PIECES_NEEDED
        {
            "32643-06.html"
        } else if ctx.is_cond(3) {
            if ctx.quest_items_count(ENCHANTED_GOLEM_FRAGMENT) > 0 {
                "32643-08.html"
            } else {
                "32643-09.html"
            }
        } else if ctx.is_cond(4)
            && ctx.quest_items_count(ENCHANTED_GOLEM_FRAGMENT) == FRAGMENTS_NEEDED
        {
            ctx.give_adena(283346, true);
            ctx.take_items(
                crate::scripts::quests::q00237_winds_of_change::SUPPORT_CERTIFICATE,
                1,
            );
            ctx.add_exp_and_sp(1319736, 103553);
            ctx.exit_quest(false, true);
            "32643-10.html"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (cond, item, needed, done) = if ctx.npc_id == WASTE_LANDFILL_MACHINE {
            (1, DESTROYED_MACHINE_PIECE, PIECES_NEEDED, 2)
        } else {
            (3, ENCHANTED_GOLEM_FRAGMENT, FRAGMENTS_NEEDED, 4)
        };
        if !ctx.retarget_random_party_member_on_cond(cond) {
            return;
        }
        if cond == 3 && ctx.roll(100) >= CHANCE_FOR_FRAGMENT {
            return;
        }
        if ctx.quest_items_count(item) < needed {
            ctx.give_items(item, 1);
        }
        if ctx.quest_items_count(item) == needed {
            ctx.set_cond(done, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
