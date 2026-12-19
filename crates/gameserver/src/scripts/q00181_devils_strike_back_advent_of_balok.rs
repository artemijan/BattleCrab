//! Devil's Strike Back, Advent of Balok (181) — port of
//! `dist/game/data/scripts/quests/Q00181_DevilsStrikeBackAdventOfBalok/`:
//! Balok's death for Fioren of Parnassus, once, from 97. He comes with R18.
//! F176 on the start button. F237: the reward button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const FIOREN: i32 = 33044;
const BALOK: i32 = 29218;
const CONTRACT: i32 = 17592;
const EAR: i32 = 17527;
const EWR: i32 = 17526;
const POUCH: i32 = 34861;
const MIN_LEVEL: i32 = 97;

pub struct Q00181DevilsStrikeBackAdventOfBalok;

impl QuestScript for Q00181DevilsStrikeBackAdventOfBalok {
    fn id(&self) -> i32 {
        181
    }

    fn name(&self) -> &'static str {
        "Q00181_DevilsStrikeBackAdventOfBalok"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00181_DevilsStrikeBackAdventOfBalok"
    }

    fn start_npcs(&self) -> &[i32] {
        &[FIOREN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[FIOREN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[BALOK]
    }

    fn quest_items(&self) -> &[i32] {
        &[CONTRACT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "33044-02.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33044-04.htm" | "33044-05.htm" => {}
            "33044-06.html" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "reward" if ctx.is_cond(2) => {
                ctx.add_exp_and_sp(886_750_000, 414_855_000);
                ctx.give_adena(37_128_000, true);
                ctx.exit_quest(false, true);
                let (prize, page) = match ctx.roll(3) {
                    0 => (EWR, "33044-09.html"),
                    1 => (EAR, "33044-10.html"),
                    _ => (POUCH, "33044-11.html"),
                };
                ctx.give_items(prize, 2);
                return Some(page.to_string());
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some("33044-03.html".to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "33044-01.htm",
            (_, 1) if ctx.is_started() => "33044-07.html",
            (_, 2) if ctx.is_started() => "33044-08.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.give_items(CONTRACT, 1);
                ctx.set_cond(2, true);
            }
        }
    }
}
