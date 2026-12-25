//! Pitiable Melisa (835) — port of
//! `dist/game/data/scripts/quests/Q00835_PitiableMelisa/`: the story of Freya,
//! lived again in the Mystic Tavern: it starts before Kanna's eyes and is paid
//! by Settlen. The story itself (`StoryOfFreya`), which sets the other steps,
//! is R17's. F237: the reward button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KANNA: i32 = 34173;
const SETTLEN: i32 = 34180;
const MONSTERS: [i32; 2] = [23686, 23687];
const ICE_CRYSTAL_SHARD: i32 = 46594;
const FRENZED_TAUTIS_FRAGMENT: i32 = 47884;
const INSANE_KELBIMS_FRAGMENT: i32 = 47885;
const SOE_MISTYC_TAVERN: i32 = 46564;
const MYSTIC_ARMOR_PIACE: i32 = 46587;
const MOVIE_EPIC_FREYA_SLIDE: i32 = 112;

pub struct Q00835PitiableMelisa;

impl QuestScript for Q00835PitiableMelisa {
    fn id(&self) -> i32 {
        835
    }

    fn name(&self) -> &'static str {
        "Q00835_PitiableMelisa"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00835_PitiableMelisa"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KANNA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SETTLEN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[KANNA]
    }

    fn quest_items(&self) -> &[i32] {
        &[ICE_CRYSTAL_SHARD]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34180-02.html" if ctx.is_cond(5) => {
                let prize = match ctx.roll(100) {
                    ..=10 => FRENZED_TAUTIS_FRAGMENT,
                    11..=20 => INSANE_KELBIMS_FRAGMENT,
                    21..=50 => MYSTIC_ARMOR_PIACE,
                    _ => SOE_MISTYC_TAVERN,
                };
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(6_362_541_900, 15_270_101);
                ctx.exit_quest(true, true);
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
            (_, 5) if ctx.is_started() => "34180-01.html",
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
            if ctx.is_cond(2) && ctx.give_item_randomly(ICE_CRYSTAL_SHARD, 1, 10, 1.0, true) {
                ctx.set_cond(3, true);
            }
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player == 0 {
            return;
        }
        ctx.ensure_qs();
        if ctx.is_created() {
            let player = ctx.player;
            ctx.play_movie(player, MOVIE_EPIC_FREYA_SLIDE);
            ctx.start_quest();
        }
    }
}
