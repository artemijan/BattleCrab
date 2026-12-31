//! `BlackMarketeerOfMammon` — port of `ai/others/BlackMarketeerOfMammon`. The
//! Black Marketeer trades ancient adena for adena one for one.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const BLACK_MARKETEER: i32 = 31092;
const ANCIENT_ADENA: i32 = 5575;

pub struct BlackMarketeerOfMammon;

impl QuestScript for BlackMarketeerOfMammon {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BlackMarketeerOfMammon"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/BlackMarketeerOfMammon"
    }
    fn start_npcs(&self) -> &[i32] {
        &[BLACK_MARKETEER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BLACK_MARKETEER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[BLACK_MARKETEER]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "31092-01.html" {
            return Some(event.to_string());
        }
        if !event.starts_with("exchange") {
            return None;
        }
        let mut tokens = event.split(' ').filter(|t| !t.is_empty()).skip(1);
        let Some(value) = tokens.next() else {
            return Some("31092-02.html".to_string());
        };
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Some("31092-02.html".to_string());
        }
        // `Integer.parseInt` throws past `int`, and the event dies with it.
        let count = i64::from(value.parse::<i32>().ok()?);
        if count < 1 {
            return Some("31092-02.html".to_string());
        }
        if count > ctx.quest_items_count(ANCIENT_ADENA) {
            return Some("31092-03.html".to_string());
        }
        ctx.take_items(ANCIENT_ADENA, count);
        ctx.give_adena(count, false);
        Some("31092-04.html".to_string())
    }
}
