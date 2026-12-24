//! For Reputation (10875) — port of
//! `dist/game/data/scripts/quests/Q10875_ForReputation/`: the trust of the
//! Blackbird Clan and of the Giant Trackers, of level 6, for Kekropus'
//! certificate, once, from 103 while Lionel's fourth test is on. F176 on the
//! start button. F237: nobody writes the two certificates of that trust, so
//! the trust itself is looked at too; the certificate was given twice in place
//! of the spellbook; two pages are named wrongly.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const KRENAHT: i32 = 34237;
const KEKROPUS: i32 = 34222;
const BLACKBIRD_CLAN_CERTIFICATION: i32 = 47840;
const GIANT_TRACKERS_CERTIFICATION: i32 = 47841;
const KEKROPUS_CERTIFICATE: i32 = 47831;
const MIN_LEVEL: i32 = 103;

const TRUST: i32 = 6;
/// "Spellbook: Vitality of the Exalted".
const SPELLBOOK: i32 = 47854;
fn trusted(ctx: &QuestCtx) -> bool {
    ((ctx.quest_items_count(BLACKBIRD_CLAN_CERTIFICATION) > 0)
        || ctx.faction_level(Faction::BlackbirdClan) >= TRUST)
        && ((ctx.quest_items_count(GIANT_TRACKERS_CERTIFICATION) > 0)
            || ctx.faction_level(Faction::GiantTrackers) >= TRUST)
}
pub struct Q10875ForReputation;

impl QuestScript for Q10875ForReputation {
    fn id(&self) -> i32 {
        10875
    }

    fn name(&self) -> &'static str {
        "Q10875_ForReputation"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10875_ForReputation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KRENAHT, KEKROPUS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || ctx.other_quest_cond("Q10873_ExaltedReachingAnotherLevel") == 0)
            .then(|| "34237-00.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34237-02.htm" | "34237-03.htm" => {}
            "34237-04.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34237-07.html" if ctx.is_cond(1) && trusted(ctx) => {
                ctx.set_cond(2, true);
            }
            "34222-02.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                if !trusted(ctx) {
                    return Some("34222-00.html".to_string());
                }
                ctx.give_items(KEKROPUS_CERTIFICATE, 1);
                ctx.give_items(SPELLBOOK, 1);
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
            (KRENAHT, _) if ctx.is_created() => "34237-01.htm",
            (KRENAHT, 1) if ctx.is_started() && trusted(ctx) => "34237-06.htm",
            (KRENAHT, 1) if ctx.is_started() => "34237-05.html",
            (KRENAHT, 2) if ctx.is_started() => "34237-07.html",
            (KEKROPUS, 2) if ctx.is_started() => "34222-01.htm",
            (KEKROPUS, 1) if ctx.is_started() => "34222-00.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
