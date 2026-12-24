//! Fioren's three daily quests of the Crystal Caverns: Breaking Through The
//! Emerald Square (471), Challenge Steam Corridor (472) and In The Coral
//! Garden (473), ports of `dist/game/data/scripts/quests/Q0047N_*/`.
//!
//! Each is the death of one boss of the caverns for Fioren of Parnassus,
//! daily, from 97, for eight certificates. They differ in the boss alone.
//!
//! Each quest file holds its `CrystalCavernsDaily` as `QUEST`; the logic is
//! here once.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const FIOREN: i32 = 33044;
const MIN_LEVEL: i32 = 97;
const CERTIFICATE: i32 = 30387;

/// What one of the three differs from the others in.
pub(super) struct CrystalCavernsDaily {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The boss whose death the quest wants.
    pub boss: i32,
}

impl QuestScript for CrystalCavernsDaily {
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
        &[FIOREN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[FIOREN]
    }

    fn kill_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.boss)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "33044-02.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33044-03.htm" => {}
            "33044-04.html" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33044-07.html" if ctx.is_cond(2) => {
                ctx.give_items(CERTIFICATE, 8);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("33044-08.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "33044-01.htm",
            (_, 1) if ctx.is_started() => "33044-05.html",
            (_, 2) if ctx.is_started() => "33044-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.set_cond(2, true);
            }
        }
    }
}
