//! For Victory (10825) — port of
//! `dist/game/data/scripts/quests/Q10825_ForVictory/`: ten castle sieges
//! fought to their end, for Captain Kurtiz' certificate, once, from 100 while
//! Lionel's third test is on. F176 on the start button. F237: Java gives the
//! quest to Merlot (34019), who stands nowhere, though its pages are Kurtiz'
//! (30870), and it listens for the sieges where nobody calls.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const MARK_OF_VALOR: i32 = 46059;
const MERLOT_SERTIFICATE: i32 = 46056;
const MAMMON_CERTIFICATE: i32 = 45635;
const GUSTAV_CERTIFICATE: i32 = 45636;
const KURTIZ_CERTIFICATE: i32 = 46057;
const SPELLBOOK_SUMMON_BATTLE_POTION: i32 = 45927;
const MIN_LEVEL: i32 = 100;

const MAIN: &str = "Q10823_ExaltedOneWhoShattersTheLimit";
/// Captain Kurtiz in the Town of Aden.
const CAPTAIN: i32 = 30870;
const MARKS: i64 = 10;
pub struct Q10825ForVictory;

impl QuestScript for Q10825ForVictory {
    fn id(&self) -> i32 {
        10825
    }

    fn name(&self) -> &'static str {
        "Q10825_ForVictory"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10825_ForVictory"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CAPTAIN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CAPTAIN]
    }

    fn quest_items(&self) -> &[i32] {
        &[MARK_OF_VALOR]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("30870-02.html".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("30870-03.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30870-04.htm" | "30870-05.htm" => {}
            "30870-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30870-09.html" if ctx.is_cond(1) && ctx.quest_items_count(MARK_OF_VALOR) >= MARKS => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let last = [MERLOT_SERTIFICATE, MAMMON_CERTIFICATE, GUSTAV_CERTIFICATE]
                    .iter()
                    .all(|&item| ctx.quest_items_count(item) > 0);
                ctx.give_items(KURTIZ_CERTIFICATE, 1);
                ctx.give_items(SPELLBOOK_SUMMON_BATTLE_POTION, 1);
                ctx.exit_quest(false, true);
                if last {
                    return Some("30870-10.html".to_string());
                }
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
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "30870-01.htm",
            (_, _) if ctx.is_started() && ctx.quest_items_count(MARK_OF_VALOR) >= MARKS => {
                "30870-08.html"
            }
            (_, _) if ctx.is_started() => "30870-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_castle_siege_finish(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_cond(1) {
            ctx.give_items(MARK_OF_VALOR, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
