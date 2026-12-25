//! The Butler's two suggestions: Mysterious Suggestion - 1 (10748) and
//! Mysterious Suggestion - 2 (10749), ports of
//! `dist/game/data/scripts/quests/Q1074N_MysteriousSuggestionN/`.
//!
//! Each wants a number of fights in the Ceremony of Chaos, a tournament
//! remnant a fight, for fame and two mysterious relics, daily, from 85 in a
//! clan of level 3. They differ in the remnant, the number of fights and
//! the fame.
//!
//! The pages are named `grankain_lumiere_q<quest id>_<page>`.
//!
//! Each quest file holds its `MysteriousSuggestion` as `QUEST`; the logic
//! is here once.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use data::model::quest::state;

const BUTLER: i32 = 33685;
const MYSTERIOUS_POWER: i32 = 34904;
const MYSTERIOUS_SHADOW: i32 = 34903;
const MIN_LEVEL: i32 = 85;
const CLAN_LEVEL: i32 = 3;

/// What one suggestion differs from the other in.
pub(in crate::scripts) struct MysteriousSuggestion {
    /// The quest id; it is also in the name of every page.
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The remnant a fight in the Ceremony of Chaos gives.
    pub tournament_remnants: i32,
    /// How many fights, and so remnants, the Butler wants.
    pub fights: i64,
    pub fame: i32,
}

impl MysteriousSuggestion {
    fn page(&self, page: &str) -> String {
        format!("grankain_lumiere_q{}_{page}", self.id)
    }
}

impl QuestScript for MysteriousSuggestion {
    fn id(&self) -> i32 {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn html_dir(&self) -> &'static str {
        self.html_dir
    }

    fn start_npcs(&self) -> &[i32] {
        &[BUTLER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BUTLER]
    }

    fn quest_items(&self) -> &[i32] {
        std::slice::from_ref(&self.tournament_remnants)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.player_clan_level() < CLAN_LEVEL)
            .then(|| self.page("04.htm"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event.strip_prefix(&self.page(""))? {
            "02.htm" => {}
            "03.htm" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(self.page("05.htm"));
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "01.htm",
            (_, 1) if ctx.is_started() => "06.htm",
            (_, 2) if ctx.is_started() => {
                ctx.exit_quest_type(QuestType::Daily, true);
                if !ctx.has_clan() {
                    "08.htm"
                } else if ctx.player_clan_level() < CLAN_LEVEL {
                    "09.htm"
                } else {
                    let player = ctx.player;
                    crate::game_loop::siege::set_fame_clamped(ctx.world, player, |fame| {
                        fame + self.fame
                    });
                    ctx.give_items(MYSTERIOUS_POWER, 1);
                    ctx.give_items(MYSTERIOUS_SHADOW, 1);
                    "07.htm"
                }
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(self.page(page))
    }

    fn handles_ceremony_results(&self) -> bool {
        true
    }

    fn on_ceremony_match_result(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        ctx.give_items(self.tournament_remnants, 1);
        if ctx.quest_items_count(self.tournament_remnants) >= self.fights {
            ctx.set_cond(2, true);
        }
    }
}
