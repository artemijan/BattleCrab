//! Mysterious Suggestion - 2 (10749) — port of
//! `dist/game/data/scripts/quests/Q10749_MysteriousSuggestion2/`: five fights
//! in the Ceremony of Chaos for the Butler, for 3000 fame and two mysterious
//! relics, daily, from 85 in a clan of level 3. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const BUTLER: i32 = 33685;
const TOURNAMENT_REMNANTS_II: i32 = 35551;
const MYSTERIOUS_POWER: i32 = 34904;
const MYSTERIOUS_SHADOW: i32 = 34903;
const MIN_LEVEL: i32 = 85;

const CLAN_LEVEL: i32 = 3;
const FAME: i32 = 3000;
/// The level of the player's clan, 0 without one.
fn clan_level(ctx: &QuestCtx) -> i32 {
    let clan = ctx
        .world
        .objects
        .get_component::<crate::model::Player>(&ctx.player)
        .map_or(0, |p| p.clan_id);
    ctx.world.clans.get(&clan).map_or(0, |clan| clan.level)
}
pub struct Q10749MysteriousSuggestion2;

impl QuestScript for Q10749MysteriousSuggestion2 {
    fn id(&self) -> i32 {
        10749
    }

    fn name(&self) -> &'static str {
        "Q10749_MysteriousSuggestion2"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10749_MysteriousSuggestion2"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BUTLER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BUTLER]
    }

    fn quest_items(&self) -> &[i32] {
        &[TOURNAMENT_REMNANTS_II]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || clan_level(ctx) < CLAN_LEVEL)
            .then(|| "grankain_lumiere_q10749_04.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "grankain_lumiere_q10749_02.htm" => {}
            "grankain_lumiere_q10749_03.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("grankain_lumiere_q10749_05.htm".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "grankain_lumiere_q10749_01.htm",
            (_, 1) if ctx.is_started() => "grankain_lumiere_q10749_06.htm",
            (_, 2) if ctx.is_started() => {
                ctx.exit_quest_type(QuestType::Daily, true);
                if !ctx.has_clan() {
                    "grankain_lumiere_q10749_08.htm"
                } else if clan_level(ctx) < CLAN_LEVEL {
                    "grankain_lumiere_q10749_09.htm"
                } else {
                    let player = ctx.player;
                    crate::game_loop::siege::set_fame_clamped(ctx.world, player, |fame| {
                        fame + FAME
                    });
                    ctx.give_items(MYSTERIOUS_POWER, 1);
                    ctx.give_items(MYSTERIOUS_SHADOW, 1);
                    "grankain_lumiere_q10749_07.htm"
                }
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn handles_ceremony_results(&self) -> bool {
        true
    }

    fn on_ceremony_match_result(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        ctx.give_items(TOURNAMENT_REMNANTS_II, 1);
        if ctx.quest_items_count(TOURNAMENT_REMNANTS_II) >= 5 {
            ctx.set_cond(2, true);
        }
    }
}
