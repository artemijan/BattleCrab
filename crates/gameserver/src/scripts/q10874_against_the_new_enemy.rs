//! Against The New Enemy (10874) — port of
//! `dist/game/data/scripts/quests/Q10874_AgainstTheNewEnemy/`: ten thousand
//! proofs from the monsters of Beleth's Magic Circle, the Desert Quarry and
//! their like for Sporcha, and Leona's certificate, once, from 103 while
//! Lionel's fourth test is on. F176 on the start button.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const CAPTAIN_SPORCHA: i32 = 34230;
const LEONA_BLACKBIRD: i32 = 31595;
const MONSTERS: [i32; 32] = [
    23811, 23812, 23813, 23814, 23815, 23354, 23355, 23356, 23357, 23360, 23361, 23367, 23368,
    23369, 23372, 23373, 23727, 23728, 23729, 23733, 23734, 23735, 23736, 23737, 23738, 23742,
    23743, 23744, 23746, 23747, 23749, 23754,
];
const PROOF_OF_QUALIFICATION: i32 = 47839;
const LIONEL_HUNTERS_LIST_PART_4: (i32, i64) = (47829, 1);
const LEONA_CERTIFICATE: i32 = 47830;
const FP: i32 = 4500;
const MIN_LEVEL: i32 = 103;
const PROOF_OF_QUALIFICATION_NEEDED: i32 = 10000;

/// Every proof is there.
fn proofs_full(ctx: &QuestCtx) -> bool {
    ctx.quest_items_count(PROOF_OF_QUALIFICATION) >= i64::from(PROOF_OF_QUALIFICATION_NEEDED)
}

pub struct Q10874AgainstTheNewEnemy;

impl QuestScript for Q10874AgainstTheNewEnemy {
    fn id(&self) -> i32 {
        10874
    }

    fn name(&self) -> &'static str {
        "Q10874_AgainstTheNewEnemy"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10874_AgainstTheNewEnemy"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CAPTAIN_SPORCHA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CAPTAIN_SPORCHA, LEONA_BLACKBIRD]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[PROOF_OF_QUALIFICATION]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || ctx.other_quest_cond("Q10873_ExaltedReachingAnotherLevel") == 0
            || !(ctx.quest_items_count(LIONEL_HUNTERS_LIST_PART_4.0) > 0))
            .then(|| "34230-00.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31595-02.htm" | "34230-02.htm" | "34230-03.htm" | "34230-04.htm" => {}
            "34230-05.html" => {
                // Java's case: the page, and a start, while the hunter's list is held
                // (J, fixed: a re-press starts nothing again).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                } else if ctx.quest_items_count(LIONEL_HUNTERS_LIST_PART_4.0) == 0 {
                    return None;
                }
            }
            "31595-03.htm" if ctx.is_cond(2) => {
                ctx.add_faction_points(Faction::GiantTrackers, FP);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.set_cond(3, true);
            }
            "31595-04.htm" if ctx.is_cond(2) => {
                ctx.add_faction_points(Faction::BlackbirdClan, FP);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.set_cond(3, true);
            }
            "31595-05.htm" | "31595-05.html" if ctx.is_cond(3) => {
                return Some("31595-05.htm".to_string());
            }
            "31595-06.html" if ctx.is_cond(3) => {
                ctx.take_items(PROOF_OF_QUALIFICATION, -1);
                ctx.give_items(LEONA_CERTIFICATE, 1);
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
            (CAPTAIN_SPORCHA, _) if ctx.is_created() => "34230-01.htm",
            (CAPTAIN_SPORCHA, 1) if ctx.is_started() && !proofs_full(ctx) => "34230-06.html",
            (CAPTAIN_SPORCHA, _) if ctx.is_started() => "34230-07.html",
            (LEONA_BLACKBIRD, 1) if ctx.is_started() => "31595-00.html",
            (LEONA_BLACKBIRD, 2) if ctx.is_started() => "31595-01.htm",
            (LEONA_BLACKBIRD, 3) if ctx.is_started() => "31595-05.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // Java's `checkIfInRange(ALT_PARTY_RANGE, npc, player, false)`: the
        // height is not counted. The proofs stop at ten thousand, and the
        // step moves on only from level 103: who fell below it with every
        // proof moves on at the first kill after levelling up again.
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            if !ctx.is_cond(1) {
                continue;
            }
            let given = !proofs_full(ctx) && ctx.roll(100) < 90;
            if given {
                ctx.give_items(PROOF_OF_QUALIFICATION, 1);
                // Java plays the item sound for every proof, and the step's
                // on top at the last.
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if proofs_full(ctx) && ctx.player_level() >= MIN_LEVEL {
                ctx.set_cond(2, true);
            }
        }
    }
}
