//! For Reputation (10875) — port of
//! `dist/game/data/scripts/quests/Q10875_ForReputation/`: the trust of the
//! Blackbird Clan and of the Giant Trackers, of level 6, for Kekropus'
//! certificate, once, from 103 while Lionel's fourth test is on. F176 on the
//! start button. F237: nobody writes the two certificates of that trust, so
//! the trust itself is looked at too; the certificate was given twice in place
//! of the spellbook; two pages are named wrongly.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{Begun, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, MeetsAt},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::enums::Faction;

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

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34237-00.html"),
    (Begun("Q10873_ExaltedReachingAnotherLevel"), "34237-00.html"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (KRENAHT, Created, "34237-01.htm"),
    (KRENAHT, MeetsAt(1, trusted), "34237-06.htm"),
    (KRENAHT, At(1), "34237-05.html"),
    (KRENAHT, At(2), "34237-07.html"),
    (KEKROPUS, At(1), "34222-00.html"),
    (KEKROPUS, At(2), "34222-01.htm"),
    (ANY, Completed, ALREADY_COMPLETED),
];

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

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34237-02.htm" | "34237-03.htm" => {}
            "34237-04.html" => {
                ctx.accept_quest()?;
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

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
