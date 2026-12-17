//! Frintezza Embroidered Soul Cloak (10503) — port of
//! `dist/game/data/scripts/quests/Q10503_FrintezzaEmbroideredSoulCloak/`:
//! Olf Adams wants twenty of Frintezza's Soul Fragments from 80 on; every
//! player of the command channel (or party) on the quest and in range gets
//! one to three when Scarlet van Halisha dies. F176: the start button
//! answered from any state; the port answers only a new quest.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10503_FrintezzaEmbroideredSoulCloak";

const OLF_ADAMS: i32 = 32612;
const BOSS: i32 = 29047; // Scarlet van Halisha
const SOUL_FRAGMENT: i32 = 21724;
const SOUL_CLOAK: i32 = 21721;
const MIN_LEVEL: i32 = 80;
const FRAGMENT_COUNT: i64 = 20;

pub struct Q10503FrintezzaEmbroideredSoulCloak;

impl QuestScript for Q10503FrintezzaEmbroideredSoulCloak {
    fn id(&self) -> i32 {
        10503
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10503_FrintezzaEmbroideredSoulCloak"
    }
    fn start_npcs(&self) -> &[i32] {
        &[OLF_ADAMS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[OLF_ADAMS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BOSS]
    }
    fn quest_items(&self) -> &[i32] {
        &[SOUL_FRAGMENT]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs()
            || !ctx.is_created()
            || ctx.player_level() < MIN_LEVEL
            || event != "32612-04.html"
        {
            return None;
        }
        ctx.start_quest();
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            if ctx.player_level() < MIN_LEVEL {
                "32612-02.html"
            } else {
                "32612-01.htm"
            }
        } else if ctx.is_completed() {
            "32612-03.html"
        } else if ctx.is_cond(1) {
            "32612-05.html"
        } else if ctx.is_cond(2) && ctx.quest_items_count(SOUL_FRAGMENT) >= FRAGMENT_COUNT {
            ctx.give_items(SOUL_CLOAK, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
            ctx.exit_quest(false, true);
            "32612-06.html"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let range = f64::from(ctx.world.cfg.character.alt_party_range);
        for player in ctx.players_for_each(true, true) {
            ctx.retarget(player);
            if !ctx.has_qs()
                || !ctx.is_started()
                || !ctx.is_cond(1)
                || !crate::geo::distance::within_3d(ctx.world, player, npc, range)
            {
                continue;
            }
            let current = ctx.quest_items_count(SOUL_FRAGMENT);
            let count = i64::from(1 + ctx.roll(3));
            if count >= FRAGMENT_COUNT - current {
                ctx.give_items(SOUL_FRAGMENT, FRAGMENT_COUNT - current);
                ctx.set_cond(2, true);
            } else {
                ctx.give_items(SOUL_FRAGMENT, count);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }
}
