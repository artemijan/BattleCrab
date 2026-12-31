//! The Other Side of Truth (115) — port of
//! `dist/game/data/scripts/quests/Q00115_TheOtherSideOfTruth/`: Rafforty in
//! the Frozen Labyrinth, Misa's letter, the four ice sculptures and the
//! tablet pieces, and Kier's report.
//!
//! The four sculptures keep their visits in the `ex` bits (1, 2, 4, 8).
//! Java writes the same rules out once per sculpture; the port writes them
//! once, by bit. Visiting two sculptures moves on, the third offers its
//! tablet piece, the fourth ends the search.
//!
//! F184: the first sculpture's "already visited" check is always true
//! (`ex % 2 <= 1`), so talking to it twice marked it again and the record
//! read as if another sculpture had been seen; the third sculpture's "leave
//! the piece" button checks a different pair from its page (12 for 10), so
//! it did nothing for one pair and marked the sculpture twice for another;
//! and Misa, Kier and the sculptures offer Rafforty's start page. The port
//! checks the sculpture's own bit, takes the pairs its page offers, and only
//! Rafforty offers the quest. F176: the start button checks nothing; the
//! port checks the level. Round 22: every page answers at its own NPC.

use crate::game_loop::quests::tables::{Cond::MinLevel, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::util::lookup;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00115_TheOtherSideOfTruth";

// NPCs
const MISA: i32 = 32018;
const RAFFORTY: i32 = 32020;
const ICE_SCULPTURE1: i32 = 32021;
const KIER: i32 = 32022;
const ICE_SCULPTURE2: i32 = 32077;
const ICE_SCULPTURE3: i32 = 32078;
const ICE_SCULPTURE4: i32 = 32079;
// Items
const MISAS_LETTER: i32 = 8079;
const RAFFORTYS_LETTER: i32 = 8080;
const PIECE_OF_TABLET: i32 = 8081;
const REPORT_PIECE: i32 = 8082;

const MIN_LEVEL: i32 = 53;
const EX: &str = "ex";

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "32020-03.htm")];

const TALK_NPCS: &[i32] = &[
    RAFFORTY,
    MISA,
    KIER,
    ICE_SCULPTURE1,
    ICE_SCULPTURE2,
    ICE_SCULPTURE3,
    ICE_SCULPTURE4,
];

pub struct Q00115TheOtherSideOfTruth;

/// The bit each sculpture sets.
const SCULPTURE_BITS: [(i32, i32); 4] = [
    (ICE_SCULPTURE1, 1),
    (ICE_SCULPTURE2, 2),
    (ICE_SCULPTURE3, 4),
    (ICE_SCULPTURE4, 8),
];

/// `ex` names this sculpture as the third of four: it is unseen and exactly
/// two others are seen.
fn is_third(ex: i32, bit: i32) -> bool {
    ex & bit == 0 && (ex & 15).count_ones() == 2
}

fn reward(ctx: &mut QuestCtx, page: &'static str) -> String {
    if ctx.player_level() < MIN_LEVEL {
        return ctx.no_quest_level_reward_html();
    }
    ctx.give_adena(193_350, true);
    ctx.add_exp_and_sp(956_590, 229);
    ctx.exit_quest(false, true);
    page.to_string()
}

impl QuestScript for Q00115TheOtherSideOfTruth {
    fn id(&self) -> i32 {
        115
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00115_TheOtherSideOfTruth"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAFFORTY]
    }
    fn talk_npcs(&self) -> &[i32] {
        TALK_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[
            MISAS_LETTER,
            RAFFORTYS_LETTER,
            PIECE_OF_TABLET,
            REPORT_PIECE,
        ]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        // J, fixed: Java acts on whichever NPC was last talked to; Rafforty's,
        // Misa's and Kier's pages answer at their own NPC (the sculptures'
        // pages already go by the sculpture's bit).
        let owner = if event.starts_with("32021-") {
            ctx.npc_id
        } else if event.starts_with("finish") {
            RAFFORTY
        } else {
            event.split('-').next()?.parse().ok()?
        };
        if owner != ctx.npc_id {
            return None;
        }
        let cond = if ctx.is_started() { ctx.cond() } else { 0 };
        let ex = ctx.get_int(EX);
        match event {
            "32020-02.html" => {
                if !ctx.is_created()
                    || ctx.npc_id != RAFFORTY
                    || self.start_condition_html(ctx).is_some()
                {
                    return None;
                }
                ctx.start_quest();
            }
            "32020-07.html" if cond == 2 => {
                ctx.take_items(MISAS_LETTER, -1);
                ctx.set_cond(3, true);
            }
            "32020-05.html" if cond == 2 => {
                ctx.take_items(MISAS_LETTER, -1);
                ctx.exit_quest(true, true);
            }
            "32020-10.html" | "32020-11.html" if cond == 3 => ctx.set_cond(4, true),
            "32020-12.html" if cond == 3 => ctx.exit_quest(true, true),
            "32020-08.html" | "32020-09.html" | "32020-13.html" | "32020-14.html" => {}
            "32020-15.html" if cond == 4 => {
                ctx.set_cond(5, true);
                ctx.play_sound(quest_sounds::WINGFLAP);
            }
            "32020-23.html" if cond == 9 => ctx.set_cond(10, true),
            "finish" | "finish2" if cond == 10 => {
                let first = event == "finish";
                if ctx.quest_items_count(PIECE_OF_TABLET) > 0 {
                    return Some(reward(
                        ctx,
                        if first {
                            "32020-25.html"
                        } else {
                            "32020-27.html"
                        },
                    ));
                }
                ctx.set_cond(11, true);
                ctx.play_sound(quest_sounds::THUNDER);
                return Some(
                    if first {
                        "32020-26.html"
                    } else {
                        "32020-28.html"
                    }
                    .to_string(),
                );
            }
            "32018-05.html" if cond == 6 && ctx.quest_items_count(RAFFORTYS_LETTER) > 0 => {
                ctx.take_items(RAFFORTYS_LETTER, -1);
                ctx.set_cond(7, true);
            }
            "32022-02.html" if cond == 8 => {
                ctx.give_items(REPORT_PIECE, 1);
                ctx.set_cond(9, true);
            }
            "32021-02.html" | "32021-03.html" => {
                let bit = lookup(&SCULPTURE_BITS, ctx.npc_id)?;
                if cond != 7 || !is_third(ex, bit) {
                    return None;
                }
                ctx.set_var(EX, (ex + bit).to_string());
                if event == "32021-02.html" {
                    ctx.give_items(PIECE_OF_TABLET, 1);
                }
            }
            "32021-06.html" => {
                let bit = lookup(&SCULPTURE_BITS, ctx.npc_id)?;
                if cond != 7 || ex != 15 - bit {
                    return None;
                }
                ctx.set_cond(8, false);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        if ctx.is_completed() {
            return Some(if npc == RAFFORTY {
                ctx.already_completed_html()
            } else {
                ctx.no_quest_html()
            });
        }
        if ctx.is_created() {
            let page = if npc == RAFFORTY {
                "32020-01.htm".to_string()
            } else {
                ctx.no_quest_html()
            };
            return Some(page);
        }
        let cond = ctx.cond();
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let page = match npc {
            RAFFORTY => match cond {
                1 => Some("32020-04.html"),
                2 if has(ctx, MISAS_LETTER) => Some("32020-06.html"),
                2 => Some("32020-05.html"),
                3 => Some("32020-16.html"),
                4 => Some("32020-17.html"),
                5 => {
                    ctx.give_items(RAFFORTYS_LETTER, 1);
                    ctx.set_cond(6, true);
                    Some("32020-18.html")
                }
                6 if has(ctx, RAFFORTYS_LETTER) => Some("32020-19.html"),
                6 => {
                    ctx.give_items(RAFFORTYS_LETTER, 1);
                    Some("32020-20.html")
                }
                7 | 8 => Some("32020-21.html"),
                9 => has(ctx, REPORT_PIECE).then_some("32020-22.html"),
                10 => Some("32020-24.html"),
                11 if !has(ctx, PIECE_OF_TABLET) => Some("32020-29.html"),
                11 => return Some(reward(ctx, "32020-30.html")),
                _ => None,
            },
            MISA => match cond {
                1 => {
                    ctx.give_items(MISAS_LETTER, 1);
                    ctx.set_cond(2, true);
                    Some("32018-01.html")
                }
                2 => Some("32018-02.html"),
                3 | 4 => Some("32018-03.html"),
                6 => has(ctx, RAFFORTYS_LETTER).then_some("32018-04.html"),
                7 => Some("32018-06.html"),
                _ => None,
            },
            KIER => match cond {
                8 => Some("32022-01.html"),
                9 if has(ctx, REPORT_PIECE) => Some("32022-03.html"),
                9 => {
                    ctx.give_items(REPORT_PIECE, 1);
                    Some("32022-04.html")
                }
                11 => (!has(ctx, REPORT_PIECE)).then_some("32022-05.html"),
                _ => None,
            },
            _ => {
                let bit = lookup(&SCULPTURE_BITS, npc)?;
                match cond {
                    7 => {
                        let ex = ctx.get_int(EX);
                        Some(if ex & bit != 0 {
                            "32021-04.html"
                        } else if is_third(ex, bit) {
                            "32021-01.html"
                        } else if ex == 15 - bit {
                            "32021-05.html"
                        } else {
                            ctx.set_var(EX, (ex + bit).to_string());
                            "32021-07.html"
                        })
                    }
                    8 => Some("32021-08.html"),
                    11 if !has(ctx, PIECE_OF_TABLET) => {
                        ctx.give_items(PIECE_OF_TABLET, 1);
                        Some("32021-09.html")
                    }
                    11 => Some("32021-10.html"),
                    _ => None,
                }
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
