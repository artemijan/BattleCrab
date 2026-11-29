//! `ai/areas/OrcBarracks/Tarba/Tarba`: a free teleport into the barracks,
//! once a day per character.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const TARBA: i32 = 34134;
const LOCATION: (i32, i32, i32) = (-93255, 109021, -3696);
const TARBA_TIME_VAR: &str = "TARBA_TIME";
const DAY_MS: i64 = 86_400_000;

pub struct Tarba;

impl QuestScript for Tarba {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Tarba"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/OrcBarracks/Tarba"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TARBA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TARBA]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[TARBA]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34134-01.htm".to_string())
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "teleport" {
            return None;
        }
        let now = ctx.world.now_millis();
        let last: i64 = ctx
            .player_var(TARBA_TIME_VAR)
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if ctx.npc_id == TARBA && last + DAY_MS < now {
            let player = ctx.player;
            crate::game_loop::helpers::set_player_var(
                ctx.world,
                player,
                TARBA_TIME_VAR,
                now.to_string(),
            );
            ctx.teleport_to(LOCATION.0, LOCATION.1, LOCATION.2);
            return None;
        }
        Some("34134-02.htm".to_string())
    }
}
