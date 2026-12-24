//! The Origin Of Monsters (10444) — port of
//! `dist/game/data/scripts/quests/Q10444_TheOriginOfMonsters/`: two pieces of
//! Krogel for Quincy, from every kill the party makes near it, once, from 99
//! after "The Annihilated Plains - 2". F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const PARAJAN: i32 = 33842;
const QUINCY: i32 = 33838;
const KROGEL: i32 = 25927;
const BLOODY_ETERNEL_ENHANCEMENT_STONE: i32 = 35569;
const ELMORES_SUPPORT_BOX: i32 = 37020;
const CHUNK_OF_A_CROPSE: i32 = 36679;
const MIN_LEVEL: i32 = 99;

pub struct Q10444TheOriginOfMonsters;

impl QuestScript for Q10444TheOriginOfMonsters {
    fn id(&self) -> i32 {
        10444
    }

    fn name(&self) -> &'static str {
        "Q10444_TheOriginOfMonsters"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10444_TheOriginOfMonsters"
    }

    fn start_npcs(&self) -> &[i32] {
        &[PARAJAN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[PARAJAN, QUINCY]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[KROGEL]
    }

    fn quest_items(&self) -> &[i32] {
        &[CHUNK_OF_A_CROPSE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10443_TheAnnihilatedPlains2"))
        .then(|| "33842-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33842-02.htm" | "33842-03.htm" => {}
            "33842-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33838-02.html" if ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_items(BLOODY_ETERNEL_ENHANCEMENT_STONE, 1);
                ctx.give_items(ELMORES_SUPPORT_BOX, 1);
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
            (PARAJAN, _) if ctx.is_created() => "33842-01.htm",
            (PARAJAN, 1) if ctx.is_started() => "33842-05.html",
            (PARAJAN, 2) if ctx.is_started() => "33842-06.html",
            (QUINCY, 2) if ctx.is_started() => "33838-01.html",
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
            if !ctx.is_cond(1) {
                continue;
            }
            ctx.give_items(CHUNK_OF_A_CROPSE, 1);
            // Java plays the item sound for every one, and the step's on top
            // at the last.
            ctx.play_sound(quest_sounds::ITEMGET);
            if ctx.quest_items_count(CHUNK_OF_A_CROPSE) >= 2 {
                ctx.set_cond(2, true);
            }
        }
    }
}
