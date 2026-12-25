//! A Sick Ambition (10459) — port of
//! `dist/game/data/scripts/quests/Q10459_ASickAmbition/`: Beleth, or his
//! right-hand Darion, for Leona Blackbird, from 99 after "Elikia's Letter".
//! F176 on the start button. F232: the quest could not be finished, for the
//! Leona who pays (33899) stands nowhere; the one in the camp pays too. And
//! only the killer's party counted, though Beleth takes 49 players.

use crate::game_loop::npc::bosses::grand_boss::BELETH;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10455_elikias_letter;

const LEONA_BLACKBIRD: i32 = 31595;
const LEONA_IN_THE_FIELD: i32 = 33899;
const DARION: i32 = 25603;
const SP_RUNE_PACK: i32 = 37903;
const MIN_LEVEL: i32 = 99;

pub struct Q10459ASickAmbition;

impl QuestScript for Q10459ASickAmbition {
    fn id(&self) -> i32 {
        10459
    }
    fn name(&self) -> &'static str {
        "Q10459_ASickAmbition"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10459_ASickAmbition"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEONA_BLACKBIRD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEONA_BLACKBIRD, LEONA_IN_THE_FIELD]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[DARION, BELETH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let ready = ctx.player_level() >= MIN_LEVEL
            && ctx.other_quest_completed(q10455_elikias_letter::QUEST_NAME);
        (!ready).then(|| "31595-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31595-02.htm" | "31595-03.htm" => {}
            "31595-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33899-02.html" if ctx.is_cond(2) => {
                ctx.give_items(SP_RUNE_PACK, 1);
                ctx.add_exp_and_sp(555_716_700, 2_133_952);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = if ctx.is_created() {
            if ctx.npc_id != LEONA_BLACKBIRD {
                return Some(ctx.no_quest_html());
            }
            "31595-01.htm"
        } else if ctx.is_cond(2) {
            "33899-01.html"
        } else if ctx.npc_id == LEONA_BLACKBIRD {
            "31595-05.html"
        } else {
            "33899-03.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, true) {
            if ctx.check_if_in_range(player, range, false) {
                ctx.retarget(player);
                if ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                }
            }
        }
    }
}
