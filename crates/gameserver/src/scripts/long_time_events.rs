//! The NPC halves of the `events/*` `LongTimeEvent` scripts. The event
//! lifecycle (dates, spawns, drops, messages) is
//! `game_loop/events/long_time_event.rs`; these answer the event NPCs once
//! they stand in town.

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// Adela.
const ADELA: [i32; 1] = [34456];
/// Leona.
const LEONA: [i32; 1] = [15985];

/// `events/LegendOfTheWaterTemple`: Adela's one page.
pub struct LegendOfTheWaterTemple;

impl QuestScript for LegendOfTheWaterTemple {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LegendOfTheWaterTemple"
    }
    fn html_dir(&self) -> &'static str {
        "events/LegendOfTheWaterTemple"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &ADELA
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34456.html".to_string())
    }
}

/// `events/LeonasDungeonEvent`: Leona's page and the ranking it links to.
/// The login listener is `leonas_dungeon::on_enter_world`.
pub struct LeonasDungeonEvent;

impl QuestScript for LeonasDungeonEvent {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LeonasDungeonEvent"
    }
    fn html_dir(&self) -> &'static str {
        "events/LeonasDungeonEvent"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &LEONA
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &LEONA
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("15985.htm".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // `NpcHtmlMessage(html)`: no NPC object id, sent directly.
        if event == "showRanking" {
            let html = crate::game_loop::events::leonas_dungeon::ranking_html(ctx.world);
            crate::game_loop::helpers::send_to_client(
                ctx.world,
                ctx.client_id,
                crate::network::server_packets::npc_html_message(0, &html),
            );
        }
        None
    }
}
