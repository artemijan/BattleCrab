//! Block The Exit (760) — port of
//! `dist/game/data/scripts/quests/Q00760_BlockTheExit/`: The Dark Rider's
//! death for Kurtiz, daily, from 99. F176 on the start button. Round 6: the
//! kill counts for the party in range only.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const KURTIZ: i32 = 30870;
const DARK_RIDER: i32 = 26102;
const REWARD_BOX: i32 = 46560;
const MIN_LEVEL: i32 = 99;

pub struct Q00760BlockTheExit;

impl QuestScript for Q00760BlockTheExit {
    fn id(&self) -> i32 {
        760
    }

    fn name(&self) -> &'static str {
        "Q00760_BlockTheExit"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00760_BlockTheExit"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KURTIZ]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KURTIZ]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[DARK_RIDER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30870-07.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30870-02.htm" | "30870-03.htm" => {}
            "30870-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30870-06.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest_type(QuestType::Daily, true);
                ctx.give_items(REWARD_BOX, 1);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "30870-01.htm",
            (_, 2) if ctx.is_started() => "30870-05.html",
            (_, _) if ctx.is_started() => "30870-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // Round 6: Java counts the Dark Rider for every member of the party
        // wherever they are; like the other party quests (F202), only those
        // within `AltPartyRange` of him.
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.set_cond(2, true);
            }
        }
    }
}
