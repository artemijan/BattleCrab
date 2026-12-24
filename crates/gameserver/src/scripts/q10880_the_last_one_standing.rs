//! The Last One Standing (10880) — port of
//! `dist/game/data/scripts/quests/Q10880_TheLastOneStanding/`: ten thousand
//! proofs from the monsters of the four new lands for Cyphona, and Ferin's
//! certificate with the trust of one faction, once, from 104 while Lionel's
//! fifth test is on. F176 on the start button. F237: proofs went on falling
//! after the hunt, and the step with them.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const CYPHONA: i32 = 34055;
const FERIN: i32 = 34054;
const FERIN_CERTIFICATE: i32 = 47835;
const PROOF_OF_STRENGTH: i32 = 47843;
const LIONEL_HUNTERS_LIST_PART_5: (i32, i64) = (47834, 1);
const MONSTERS: [i32; 53] = [
    23566, 23567, 23568, 23569, 23570, 23571, 23572, 23573, 23578, 23541, 23550, 23542, 23551,
    23543, 23552, 23544, 23553, 23546, 23555, 23547, 23556, 23545, 23557, 23549, 23558, 23505,
    23506, 23537, 23538, 23536, 23535, 23532, 23530, 23507, 23508, 23509, 23510, 23511, 23512,
    24117, 24118, 24119, 24120, 24121, 24122, 24123, 24124, 24125, 24126, 24139, 24140, 24141,
    24142,
];
const MIN_LEVEL: i32 = 104;
const FP: i32 = 4500;
const PROOF_OF_STRENGTH_NEEDED: i32 = 10000;

/// Every proof is there: the certificate, and the trust of `faction`.
fn pay(ctx: &mut QuestCtx, faction: Faction) {
    ctx.take_items(PROOF_OF_STRENGTH, -1);
    ctx.give_items(FERIN_CERTIFICATE, 1);
    ctx.add_faction_points(faction, FP);
    ctx.exit_quest(false, true);
}
pub struct Q10880TheLastOneStanding;

impl QuestScript for Q10880TheLastOneStanding {
    fn id(&self) -> i32 {
        10880
    }

    fn name(&self) -> &'static str {
        "Q10880_TheLastOneStanding"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10880_TheLastOneStanding"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CYPHONA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CYPHONA, FERIN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[PROOF_OF_STRENGTH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL || ctx.other_quest_cond("Q10879_ExaltedGuideToPower") == 0
        {
            Some("34055-00.htm".to_string())
        } else if !(ctx.quest_items_count(LIONEL_HUNTERS_LIST_PART_5.0) > 0) {
            Some("noItem.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34055-02.htm" | "34055-03.htm" => {}
            "34055-04.htm" => {
                // Java's case: the page, and a start, while the hunter's list is held
                // (J, fixed: a re-press starts nothing again).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                } else if ctx.quest_items_count(LIONEL_HUNTERS_LIST_PART_5.0) == 0 {
                    return None;
                }
            }
            "34054-07.html" | "34054-07a.html" | "34054-07b.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                pay(
                    ctx,
                    match event {
                        "34054-07.html" => Faction::MotherTreeGuardians,
                        "34054-07a.html" => Faction::UnworldlyVisitors,
                        _ => Faction::KingdomRoyalGuards,
                    },
                );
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
            (CYPHONA, _) if ctx.is_created() => "34055-01.htm",
            (CYPHONA, 1) if ctx.is_started() => "34055-05.html",
            (FERIN, 2) if ctx.is_started() => "34054-06.html",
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
            if !ctx.is_cond(1) {
                continue;
            }
            ctx.give_items(PROOF_OF_STRENGTH, 1);
            // Java plays the item sound for every one, and the step's on top
            // at the last.
            ctx.play_sound(quest_sounds::ITEMGET);
            if ctx.quest_items_count(PROOF_OF_STRENGTH) >= i64::from(PROOF_OF_STRENGTH_NEEDED) {
                ctx.set_cond(2, true);
            }
        }
    }
}
