//! Facing Sadness (10812) — port of
//! `dist/game/data/scripts/quests/Q10812_FacingSadness/`: eight thousand
//! proofs from the monsters of Hellbound and the Raider's Crossroads, for
//! Elikia's certificate, once, from 99 while Lionel's first test is on. F176
//! on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const ELIKIA: i32 = 31620;
const ELIKIA_CERTIFICATE: i32 = 45623;
const PROOF_OF_DISPOSAL: i32 = 45871;
const LIONEL_HUNTERS_LIST_PART_1: (i32, i64) = (45627, 1);
const MONSTERS: [i32; 51] = [
    23811, 23812, 23813, 23814, 23815, 23354, 23355, 23356, 23357, 23358, 23360, 23361, 23362,
    23363, 23364, 23365, 23366, 23367, 23368, 23369, 23370, 23372, 23373, 23384, 23385, 23386,
    23387, 23388, 23393, 23394, 23395, 23396, 23397, 23398, 23399, 19574, 23314, 23315, 23316,
    23317, 23318, 23319, 23320, 23321, 23322, 23323, 23324, 29291, 29292, 29296, 29297,
];
const MIN_LEVEL: i32 = 99;
const PROOF_OF_DISPOSAL_NEEDED: i32 = 8000;

const MAIN: &str = "Q10811_ExaltedOneWhoFacesTheLimit";
pub struct Q10812FacingSadness;

impl QuestScript for Q10812FacingSadness {
    fn id(&self) -> i32 {
        10812
    }

    fn name(&self) -> &'static str {
        "Q10812_FacingSadness"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10812_FacingSadness"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ELIKIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ELIKIA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[PROOF_OF_DISPOSAL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("31620-09.htm".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("31620-06.htm".to_string())
        } else if !(ctx.quest_items_count(LIONEL_HUNTERS_LIST_PART_1.0) > 0) {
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
            "31620-02.htm" | "31620-03.htm" => {}
            "31620-04.html" => {
                // Java's case: the page, and a start, while the hunter's list is held
                // (J, fixed: a re-press starts nothing again).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                } else if ctx.quest_items_count(LIONEL_HUNTERS_LIST_PART_1.0) == 0 {
                    return None;
                }
            }
            "31620-08.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.take_items(PROOF_OF_DISPOSAL, -1);
                ctx.give_items(ELIKIA_CERTIFICATE, 1);
                ctx.add_exp_and_sp(0, 498_204_432);
                ctx.exit_quest(false, true);
                ctx.forward_script_event(MAIN, "SUBQUEST_FINISHED_NOTIFY");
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
        if ctx.is_created() {
            return Some("31620-01.htm".to_string());
        }
        // Java shows Elikia's page at cond 2 only with every proof in the
        // bag, the no-quest page otherwise.
        let all_proofs =
            ctx.quest_items_count(PROOF_OF_DISPOSAL) >= i64::from(PROOF_OF_DISPOSAL_NEEDED);
        match ctx.cond() {
            1 => Some("31620-05.html".to_string()),
            2 if all_proofs => Some("31620-07.html".to_string()),
            _ => Some(ctx.no_quest_html()),
        }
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
            ctx.give_items(PROOF_OF_DISPOSAL, 1);
            // Java plays the item sound for every one, and the step's on top
            // at the last.
            ctx.play_sound(quest_sounds::ITEMGET);
            if ctx.quest_items_count(PROOF_OF_DISPOSAL) >= i64::from(PROOF_OF_DISPOSAL_NEEDED) {
                ctx.set_cond(2, true);
            }
        }
    }
}
