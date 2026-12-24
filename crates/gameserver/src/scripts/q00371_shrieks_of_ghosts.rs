//! Shrieks of Ghosts (371) — port of
//! `dist/game/data/scripts/quests/Q00371_ShrieksOfGhosts/`, a repeatable
//! quest at 59: Reva buys the ancient ash urns from the Elmoreden ghosts,
//! and Patrin appraises their ancient porcelain.
//!
//! F182: Reva's start button checks nothing, Patrin offers the quest too,
//! and the ghosts drop for a player who only opened the offer. The port
//! starts at Reva from level 59 and drops for a started quest only.
//! Round 22: Reva's low-level page is the `.html` the file is, and each
//! button answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00371_ShrieksOfGhosts";

const REVA: i32 = 30867;
const PATRIN: i32 = 30929;
const ANCIENT_ASH_URN: i32 = 5903;
const ANCIENT_PORCELAIN: i32 = 6002;
const ANCIENT_PORCELAIN_EXCELLENT: i32 = 6003;
const ANCIENT_PORCELAIN_HIGH_QUALITY: i32 = 6004;
const ANCIENT_PORCELAIN_LOW_QUALITY: i32 = 6005;
const ANCIENT_PORCELAIN_LOWEST_QUALITY: i32 = 6006;
/// Monster, urn chance, urn-or-porcelain chance (out of 1000).
const MOBS: [(i32, i32, i32); 4] = [
    (20977, 350, 400), // Elmoreden's Lady
    (20978, 583, 673), // Elmoreden's Archer
    (20979, 458, 538), // Elmoreden's Maid
    (21073, 540, 620), // Elmoreden's Warrior
];
const MOB_IDS: [i32; 4] = [MOBS[0].0, MOBS[1].0, MOBS[2].0, MOBS[3].0];

const MIN_LEVEL: i32 = 59;

pub struct Q00371ShrieksOfGhosts;

impl QuestScript for Q00371ShrieksOfGhosts {
    fn id(&self) -> i32 {
        371
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00371_ShrieksOfGhosts"
    }
    fn start_npcs(&self) -> &[i32] {
        &[REVA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[REVA, PATRIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOB_IDS
    }
    fn quest_items(&self) -> &[i32] {
        &[ANCIENT_ASH_URN]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; Reva's
        // purchase and Patrin's appraisal answer at their own NPC.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        let page = match event {
            "30867-02.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.npc_id != REVA || ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
                event
            }
            "30867-05.html" => {
                let urns = ctx.quest_items_count(ANCIENT_ASH_URN);
                if urns < 1 {
                    event
                } else {
                    let (bonus, page) = if urns < 100 {
                        (15000, "30867-06.html")
                    } else {
                        (37700, "30867-07.html")
                    };
                    ctx.give_adena(urns * 1000 + bonus, true);
                    ctx.take_items(ANCIENT_ASH_URN, -1);
                    page
                }
            }
            "30867-08.html" | "30929-01.html" | "30929-02.html" => event,
            "30867-09.html" if ctx.is_started() => {
                let urns = ctx.quest_items_count(ANCIENT_ASH_URN);
                ctx.give_adena(urns * 1000, true);
                ctx.exit_quest(true, true);
                event
            }
            "30929-03.html" => {
                if ctx.quest_items_count(ANCIENT_PORCELAIN) == 0 {
                    event
                } else {
                    let roll = ctx.roll(100);
                    let page = match roll {
                        0..=1 => Some((ANCIENT_PORCELAIN_EXCELLENT, "30929-04.html")),
                        2..=31 => Some((ANCIENT_PORCELAIN_HIGH_QUALITY, "30929-05.html")),
                        32..=61 => Some((ANCIENT_PORCELAIN_LOW_QUALITY, "30929-06.html")),
                        62..=76 => Some((ANCIENT_PORCELAIN_LOWEST_QUALITY, "30929-07.html")),
                        _ => None,
                    };
                    let page = match page {
                        Some((item, page)) => {
                            ctx.give_items(item, 1);
                            page
                        }
                        None => "30929-08.html",
                    };
                    ctx.take_items(ANCIENT_PORCELAIN, 1);
                    page
                }
            }
            _ => return None,
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        let range = ctx.world.cfg.character.alt_party_range;
        if !ctx.check_if_in_range(ctx.player, range, true) {
            return;
        }
        let Some(&(_, urn, porcelain)) = MOBS.iter().find(|m| m.0 == ctx.npc_id) else {
            return;
        };
        let roll = ctx.roll(1000);
        if roll < urn {
            ctx.give_item_randomly(ANCIENT_ASH_URN, 1, 0, 1.0, true);
        } else if roll < porcelain {
            ctx.give_item_randomly(ANCIENT_PORCELAIN, 1, 0, 1.0, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            (ctx.npc_id == REVA).then(|| {
                if ctx.player_level() >= MIN_LEVEL {
                    "30867-01.htm"
                } else {
                    // J, fixed: Java names `30867-03.htm`; the file is `.html`,
                    // so a player under 59 got a blank window.
                    "30867-03.html"
                }
            })
        } else if ctx.is_started() {
            Some(if ctx.npc_id != REVA {
                "30929-01.html"
            } else if ctx.quest_items_count(ANCIENT_PORCELAIN) > 0 {
                "30867-04.html"
            } else {
                "30867-10.html"
            })
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
