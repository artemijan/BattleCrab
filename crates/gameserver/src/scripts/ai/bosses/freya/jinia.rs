//! Jinia at the gate of the Ice Queen's Castle — port of
//! `dist/game/data/scripts/ai/bosses/Freya/Jinia/`: her pages before the
//! fight with Freya ([`crate::scripts::ai::bosses::freya::ice_queens_castle_battle`]), and one Frozen
//! Core for a player who has none.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const JINIA: i32 = 32781;
const FROZEN_CORE: i32 = 15469;
const BLACK_FROZEN_CORE: i32 = 15470;
const MIN_LEVEL: i32 = 82;
/// The pages her pages open. Java answers with whatever it is asked for.
const PAGES: [&str; 6] = [
    "32781-05.html",
    "32781-06.html",
    "32781-07.html",
    "32781-08.html",
    "32781-10.html",
    "32781-11.html",
];
const REUNION_WITH_SIRRA: &str = "Q10286_ReunionWithSirra";

pub struct FreyaJinia;

impl QuestScript for FreyaJinia {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Jinia"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Freya/Jinia"
    }
    fn start_npcs(&self) -> &[i32] {
        &[JINIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[JINIA]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[JINIA]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "check" {
            return PAGES.contains(&event).then(|| event.to_string());
        }
        if ctx.quest_items_count(FROZEN_CORE) + ctx.quest_items_count(BLACK_FROZEN_CORE) > 0 {
            return Some("32781-03.html".to_string());
        }
        let core = if ctx.other_quest_completed(REUNION_WITH_SIRRA) {
            FROZEN_CORE
        } else {
            BLACK_FROZEN_CORE
        };
        ctx.give_items(core, 1);
        Some("32781-04.html".to_string())
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = match ctx.other_quest_cond(REUNION_WITH_SIRRA) {
            _ if ctx.player_level() < MIN_LEVEL => "32781-02.html",
            5 | 6 => "32781-09.html",
            7 => "32781-01.html",
            _ => "32781-02.html",
        };
        Some(page.to_string())
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
}
