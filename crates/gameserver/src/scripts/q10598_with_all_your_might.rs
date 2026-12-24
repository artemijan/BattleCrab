//! With All Your Might (10598) — port of
//! `dist/game/data/scripts/quests/Q10598_WithAllYourMight/`: two thousand
//! tokens of Lithra's regard from the giants under the Mother Tree, for
//! Asterios, with the party near the kill, once, from 103 with the Mother Tree
//! Guardians' highest trust after "Escape to the Shadow of the Mother Tree".
//! F176 on the start button. F237: it asked for faction level 10, where that
//! faction ends at 6.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const ASTERIOS: i32 = 34411;
const NERUPA: i32 = 34412;
const MONSTERS: [i32; 16] = [
    24117, 24118, 24119, 24120, 24121, 24122, 24123, 24124, 24125, 24126, 24139, 24140, 24141,
    24142, 24127, 24128,
];
const LITHRAS_CONSIDERATION: i32 = 48366;
const ELCYUM_CRYSTAL: i32 = 36514;
const RUNE_STONE: i32 = 39738;
const MIN_LEVEL: i32 = 103;

/// The last level the faction has.
const TRUST: i32 = 6;
const NEEDED: i64 = 2000;
pub struct Q10598WithAllYourMight;

impl QuestScript for Q10598WithAllYourMight {
    fn id(&self) -> i32 {
        10598
    }

    fn name(&self) -> &'static str {
        "Q10598_WithAllYourMight"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10598_WithAllYourMight"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ASTERIOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ASTERIOS, NERUPA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[LITHRAS_CONSIDERATION]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10597_EscapeToTheShadowOfTheMotherTree")
            || ctx.faction_level(Faction::MotherTreeGuardians) < TRUST)
            .then(|| "34411-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34411-02.htm" | "34411-03.htm" | "34412-02.html" | "34412-03.html"
            | "34411-07.html" => {}
            "34411-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34412-04.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34411-08.html" if ctx.is_cond(3) => {
                ctx.add_exp_and_sp(543_832_495_200, 543_832_200);
                ctx.take_items(LITHRAS_CONSIDERATION, -1);
                ctx.give_items(ELCYUM_CRYSTAL, 3);
                ctx.give_items(RUNE_STONE, 1);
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
            (ASTERIOS, _) if ctx.is_created() => "34411-01.htm",
            (ASTERIOS, 1) if ctx.is_started() => "34411-04.htm",
            (ASTERIOS, 2) if ctx.is_started() => "34411-05.html",
            (ASTERIOS, 3) if ctx.is_started() => "34411-06.html",
            (NERUPA, 1) if ctx.is_started() => "34412-01.html",
            (NERUPA, 2) if ctx.is_started() => "34412-05.html",
            (NERUPA, 3) if ctx.is_started() => "34412-06.html",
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
            if !ctx.is_cond(2) {
                continue;
            }
            ctx.give_items(LITHRAS_CONSIDERATION, 1);
            // Java plays the item sound for every one, and the step's on top
            // at the last.
            ctx.play_sound(quest_sounds::ITEMGET);
            if ctx.quest_items_count(LITHRAS_CONSIDERATION) >= NEEDED {
                ctx.set_cond(3, true);
            }
        }
    }
}
