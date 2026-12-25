//! Deep Inside Atelia Fortress (10841) — port of
//! `dist/game/data/scripts/quests/Q10841_DeepInsideAteliaFortress/`: a piece
//! of Kelbim's armour, for Elikia and Kaysia, once, from 101. F176 on the
//! start button. F237: the last button paid at any step. Kelbim's
//! own fight is in `scripts/ai/bosses/kelbim.rs`.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ELIKIA: i32 = 34057;
const KAYSIA: i32 = 34051;
const KELBIM: i32 = 26124;
const KELBIM_ARMOR_PIECE: i32 = 46144;
const SPIRIT_STONE_HAIR_ACCESSORY: i32 = 45937;
const SUPERIOR_GIANTS_CODEX: i32 = 46151;
const MIN_LEVEL: i32 = 101;

pub struct Q10841DeepInsideAteliaFortress;

impl QuestScript for Q10841DeepInsideAteliaFortress {
    fn id(&self) -> i32 {
        10841
    }

    fn name(&self) -> &'static str {
        "Q10841_DeepInsideAteliaFortress"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10841_DeepInsideAteliaFortress"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ELIKIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ELIKIA, KAYSIA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[KELBIM]
    }

    fn quest_items(&self) -> &[i32] {
        &[KELBIM_ARMOR_PIECE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34057-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34057-02.htm" | "34057-03.htm" | "34057-04.htm" => {}
            "34057-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34051-02.html" if ctx.is_cond(2) => {
                ctx.give_items(SPIRIT_STONE_HAIR_ACCESSORY, 1);
                ctx.give_items(SUPERIOR_GIANTS_CODEX, 1);
                ctx.add_exp_and_sp(7_262_301_690, 17_429_400);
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
        let page = match (ctx.npc_id, ctx.cond()) {
            (ELIKIA, _) if ctx.is_created() => "34057-01.htm",
            (ELIKIA, 1) if ctx.is_started() => "34057-06.html",
            (ELIKIA, 2) if ctx.is_started() => "34057-07.html",
            (KAYSIA, 1) if ctx.is_started() => "34051-00.html",
            (KAYSIA, 2) if ctx.is_started() => "34051-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            // Java: another piece (and the step sound) at every Kelbim kill
            // while the quest is on, not only at cond 1.
            if ctx.is_started() {
                ctx.give_items(KELBIM_ARMOR_PIECE, 1);
                ctx.set_cond(2, true);
            }
        }
    }
}
