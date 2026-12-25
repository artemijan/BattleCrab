//! Only What Remains (310) — port of
//! `dist/game/data/scripts/quests/Q00310_OnlyWhatRemains/`: Kintaijin's
//! repeatable from 81 after I'm the Only One You Can Trust (240): Stakato
//! Nest kills drop Dirty Beads to a party member on the quest, and every
//! 500 trade for a Grow Accelerator and a Multi-Colored Jewel. F176: the
//! start button checked nothing; the port checks state, level and 240.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00310_OnlyWhatRemains";

const KINTAIJIN: i32 = 32640;
const GROW_ACCELERATOR: i32 = 14832;
const MULTI_COLORED_JEWEL: i32 = 14835;
const DIRTY_BEAD: i32 = 14880;
const BEAD_COUNT: i64 = 500;
const MIN_LEVEL: i32 = 81;
/// Each Stakato Nest monster (240's `MOBS`) and its bead chance out of
/// 1000.
const MOBS: [(i32, i32); 17] = [
    (22617, 646),
    (22618, 646),
    (22619, 646),
    (22620, 666),
    (22621, 630),
    (22622, 940),
    (22623, 622),
    (22624, 630),
    (22625, 678),
    (22626, 940),
    (22627, 646),
    (22628, 646),
    (22629, 646),
    (22630, 638),
    (22631, 880),
    (22632, 722),
    (22633, 638),
];

pub struct Q00310OnlyWhatRemains;

impl QuestScript for Q00310OnlyWhatRemains {
    fn id(&self) -> i32 {
        310
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00310_OnlyWhatRemains"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KINTAIJIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KINTAIJIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &crate::scripts::quests::q00240_im_the_only_one_you_can_trust::MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[DIRTY_BEAD]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let ready = ctx.player_level() >= MIN_LEVEL
            && ctx.other_quest_completed(
                crate::scripts::quests::q00240_im_the_only_one_you_can_trust::QUEST_NAME,
            );
        (!ready).then(|| "32640-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32640-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32640-quit.html" => ctx.exit_quest(true, true),
            "32640-02.htm" | "32640-03.htm" | "32640-05.html" | "32640-06.html"
            | "32640-07.html" => {}
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            if let Some(page) = self.start_condition_html(ctx) {
                return Some(page);
            }
            "32640-01.htm"
        } else if !ctx.is_started() {
            return Some(ctx.no_quest_html());
        } else {
            let beads = ctx.quest_items_count(DIRTY_BEAD);
            if beads == 0 {
                "32640-08.html"
            } else if beads < BEAD_COUNT {
                "32640-09.html"
            } else {
                ctx.take_items(DIRTY_BEAD, BEAD_COUNT);
                ctx.give_items(GROW_ACCELERATOR, 1);
                ctx.give_items(MULTI_COLORED_JEWEL, 1);
                "32640-10.html"
            }
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some(&(_, chance)) = MOBS.iter().find(|(id, _)| *id == ctx.npc_id) else {
            return;
        };
        if !ctx.retarget_random_party_member_on_cond(1) || ctx.roll(1000) >= chance {
            return;
        }
        ctx.give_items(DIRTY_BEAD, 1);
        ctx.play_sound(quest_sounds::ITEMGET);
    }
}
