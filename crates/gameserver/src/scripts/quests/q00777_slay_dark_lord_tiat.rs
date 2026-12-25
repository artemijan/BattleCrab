//! Slay Dark Lord Tiat (777) — port of
//! `dist/game/data/scripts/quests/Q00777_SlayDarkLordTiat/`: Tiat's death for
//! Sergeant Allenos, between 93 and 97, daily. F176 on the start button. F235:
//! only the killer's party counted, though Tiat takes a command channel.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::ai::bosses::tiat::seed_of_destruction::{ALLENOS, TIAT};
use data::model::quest::state;

pub(crate) const LEVELS: std::ops::RangeInclusive<i32> = 93..=97;
pub(crate) const TIATS_CHARM: i32 = 38575;

pub struct Q00777SlayDarkLordTiat;

impl QuestScript for Q00777SlayDarkLordTiat {
    fn id(&self) -> i32 {
        777
    }
    fn name(&self) -> &'static str {
        "Q00777_SlayDarkLordTiat"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00777_SlayDarkLordTiat"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ALLENOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ALLENOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[TIAT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!LEVELS.contains(&ctx.player_level())).then(|| "32526-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32526-02.htm" => {}
            "32526-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32526-06.html" if ctx.is_cond(2) => {
                ctx.give_items(TIATS_CHARM, 100);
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
        let page = match ctx.cond() {
            _ if ctx.is_created() => "32526-01.htm",
            1 => "32526-04.html",
            _ => "32526-05.html",
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, true) {
            if ctx.in_range_of_npc(player, range, true) {
                ctx.retarget(player);
                if ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                }
            }
        }
    }
}
