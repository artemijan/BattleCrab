//! Finding the Lost Soldiers (452) — port of
//! `dist/game/data/scripts/quests/Q00452_FindingtheLostSoldiers/`: Jakan's
//! daily from 84: the ID tag of a Gracian soldier fallen in the Seed of
//! Annihilation. Half the corpses have none left. F176: the start button
//! checked nothing; the port checks level and state. F206: a corpse with no
//! tag finished the search all the same, and Jakan paid for nothing; the
//! port sends the player on to another corpse. Round 9: the search is
//! answered only at a corpse; Java searched, and deleted, whatever NPC the
//! player stood by.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

pub const QUEST_NAME: &str = "Q00452_FindingtheLostSoldiers";

const JAKAN: i32 = 32773;
const SOLDIER_CORPSES: [i32; 4] = [32769, 32770, 32771, 32772];
const TALK_NPCS: [i32; 5] = [JAKAN, 32769, 32770, 32771, 32772];
const TAG_ID: i32 = 15513;
const MIN_LEVEL: i32 = 84;

pub struct Q00452FindingTheLostSoldiers;

impl QuestScript for Q00452FindingTheLostSoldiers {
    fn id(&self) -> i32 {
        452
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00452_FindingtheLostSoldiers"
    }
    fn start_npcs(&self) -> &[i32] {
        &[JAKAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &TALK_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[TAG_ID]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "32773-0.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        if ctx.npc_id == JAKAN {
            match event {
                "32773-2.htm" => {}
                "32773-3.htm" => {
                    if ctx.is_created() {
                        if self.start_condition_html(ctx).is_some() {
                            return None;
                        }
                        ctx.start_quest();
                    }
                }
                _ => return None,
            }
            return Some(event.to_string());
        }
        if event != "corpse-2.html" || !SOLDIER_CORPSES.contains(&ctx.npc_id) {
            return None;
        }
        if !ctx.is_started() || !ctx.is_cond(1) {
            return Some("corpse-3.html".to_string());
        }
        let found = ctx.roll(10) < 5;
        if found {
            ctx.give_items(TAG_ID, 1);
            ctx.set_cond(2, true);
        }
        ctx.delete_npc();
        Some(if found { event } else { "corpse-3.html" }.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.npc_id != JAKAN {
            return Some(if ctx.is_started() && ctx.is_cond(1) {
                "corpse-1.html".to_string()
            } else {
                ctx.no_quest_html()
            });
        }
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("32773-6.html".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        let page = if ctx.is_created() {
            return self
                .start_condition_html(ctx)
                .or_else(|| Some("32773-1.htm".to_string()));
        } else if ctx.is_cond(1) {
            "32773-4.html"
        } else {
            ctx.take_items(TAG_ID, -1);
            ctx.give_adena(95200, true);
            ctx.add_exp_and_sp(435024, 50366);
            ctx.exit_quest_type(QuestType::Daily, true);
            "32773-5.html"
        };
        Some(page.to_string())
    }
}
