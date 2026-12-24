//! Slay Dark Lord Ekimus (776) — port of
//! `dist/game/data/scripts/quests/Q00776_SlayDarkLordEkimus/`: Ekimus' death
//! for Officer Tepios, daily, from 95. F176 on the start button. F237: only
//! the killer's party counted, though Ekimus takes a command channel.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const TEPIOS: i32 = 32603;
const EKIMUS: i32 = 29150;
const MIN_LEVEL: i32 = 95;
const FREED_SOUL_CRYSTAL: i32 = 38576;

pub struct Q00776SlayDarkLordEkimus;

impl QuestScript for Q00776SlayDarkLordEkimus {
    fn id(&self) -> i32 {
        776
    }

    fn name(&self) -> &'static str {
        "Q00776_SlayDarkLordEkimus"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00776_SlayDarkLordEkimus"
    }

    fn start_npcs(&self) -> &[i32] {
        &[TEPIOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[TEPIOS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[EKIMUS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "32603-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32603-02.htm" => {}
            "32603-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32603-06.html" if ctx.is_cond(2) => {
                ctx.give_items(FREED_SOUL_CRYSTAL, 100);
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
                return Some("Complete.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "32603-01.htm",
            (_, 1) if ctx.is_started() => "32603-04.html",
            (_, _) if ctx.is_started() => "32603-05.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, true) {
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
