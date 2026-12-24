//! For The Pride (10881) — port of
//! `dist/game/data/scripts/quests/Q10881_ForThePride/`: the trust of two of
//! three factions, of level 6, for Logart Van Dyke's certificate, once, from
//! 104 while Lionel's fifth test is on. F176 on the start button. F237: every
//! page was asked for under another NPC's number, so the quest could not be
//! taken; nobody writes the certificates of that trust, so the trust itself is
//! looked at too; having two of the three was taken for having none.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const DINFORD: i32 = 34236;
const LOGART_VAN_DYKE: i32 = 34235;
const LOGART_VAN_DYKE_CERTIFICATE: i32 = 47836;
const MOTHER_TREE_GUARDIAN_CERTIFICATION: i32 = 47844;
const UNWORLDLY_VISITORS_CERTIFICATION: i32 = 47845;
const KINGDOM_ROYAL_GUARD_CERTIFICATION: i32 = 47846;
const LIONEL_HUNTERS_LIST_PART_5: (i32, i64) = (47834, 1);
const SPELLBOOK_VITALITY_OF_THE_EXALTED: i32 = 47855;
const MIN_LEVEL: i32 = 104;

const TRUST: i32 = 6;
fn trusted(ctx: &QuestCtx) -> bool {
    [
        (
            MOTHER_TREE_GUARDIAN_CERTIFICATION,
            Faction::MotherTreeGuardians,
        ),
        (UNWORLDLY_VISITORS_CERTIFICATION, Faction::UnworldlyVisitors),
        (
            KINGDOM_ROYAL_GUARD_CERTIFICATION,
            Faction::KingdomRoyalGuards,
        ),
    ]
    .into_iter()
    .filter(|&(item, faction)| {
        ctx.quest_items_count(item) > 0 || ctx.faction_level(faction) >= TRUST
    })
    .count()
        >= 2
}
pub struct Q10881ForThePride;

impl QuestScript for Q10881ForThePride {
    fn id(&self) -> i32 {
        10881
    }

    fn name(&self) -> &'static str {
        "Q10881_ForThePride"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10881_ForThePride"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DINFORD]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DINFORD, LOGART_VAN_DYKE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL || ctx.other_quest_cond("Q10879_ExaltedGuideToPower") == 0
        {
            Some("34236-00.htm".to_string())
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
            "34236-02.htm" | "34236-03.htm" => {}
            "34236-04.htm" => {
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
            "34235-07.html" if ctx.is_cond(1) => {
                if trusted(ctx) {
                    ctx.set_cond(2, true);
                    return Some("34235-08.htm".to_string());
                }
            }
            "34235-09.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_items(LOGART_VAN_DYKE_CERTIFICATE, 1);
                ctx.give_items(SPELLBOOK_VITALITY_OF_THE_EXALTED, 1);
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
            (DINFORD, _) if ctx.is_created() => "34236-01.htm",
            (DINFORD, 1) if ctx.is_started() && trusted(ctx) => "34236-05.html",
            (DINFORD, 1) if ctx.is_started() => "34236-04.htm",
            (LOGART_VAN_DYKE, 1) if ctx.is_started() => "34235-06.htm",
            (LOGART_VAN_DYKE, 2) if ctx.is_started() => "34235-08.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
