//! More Than Meets the Eye (136) — port of
//! `dist/game/data/scripts/quests/Q00136_MoreThanMeetsTheEye/`: Hardin's
//! ectoplasm from the Errickin's ghosts, Clayton's glass jaguar crystals,
//! the book of seal, and a transformation book.
//!
//! F183: every step button checks no step: Hardin's last button paid the
//! transformation book and the adena right after the start, his order
//! button handed out orders and moved the quest at any step, and the
//! go-ahead buttons of Hardin, Errickin and Clayton moved it back or ahead
//! from anywhere. The port takes each button at its own step. F176: the
//! start button checks nothing; the port checks Hardin's offer (level 50).
//! Round 22: every page answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00136_MoreThanMeetsTheEye";

// NPCs
const HARDIN: i32 = 30832;
const ERRICKIN: i32 = 30701;
const CLAYTON: i32 = 30464;
// Monsters
const GLASS_JAGUAR: i32 = 20250;
const GHOST1: i32 = 20636;
const GHOST2: i32 = 20637;
const GHOST3: i32 = 20638;
const MIRROR: i32 = 20639;
// Items
const ECTOPLASM: i32 = 9787;
const STABILIZED_ECTOPLASM: i32 = 9786;
const ORDER: i32 = 9788;
const GLASS_JAGUAR_CRYSTAL: i32 = 9789;
const BOOK_OF_SEAL: i32 = 9790;
const TRANSFORM_BOOK: i32 = 9648;

const MIN_LEVEL: i32 = 50;
const ECTOPLASM_COUNT: i64 = 35;
const CRYSTAL_COUNT: i64 = 5;
/// Extra ectoplasm chance (out of 1000) per ghost, from Ghost1 to the Mirror.
const CHANCES: [i32; 4] = [0, 40, 90, 290];
const TALKED: &str = "talked";

pub struct Q00136MoreThanMeetsTheEye;

/// `giveItem(qs, item, count, max, cond)`.
fn give_item(ctx: &mut QuestCtx, item: i32, count: i64, max: i64, cond: i32) {
    ctx.give_items(item, count);
    if ctx.quest_items_count(item) >= max {
        ctx.set_cond(cond, true);
    } else {
        ctx.play_sound(quest_sounds::ITEMGET);
    }
}

impl QuestScript for Q00136MoreThanMeetsTheEye {
    fn id(&self) -> i32 {
        136
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00136_MoreThanMeetsTheEye"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HARDIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HARDIN, ERRICKIN, CLAYTON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[GHOST1, GHOST2, GHOST3, GLASS_JAGUAR, MIRROR]
    }
    fn quest_items(&self) -> &[i32] {
        &[
            ECTOPLASM,
            STABILIZED_ECTOPLASM,
            ORDER,
            GLASS_JAGUAR_CRYSTAL,
            BOOK_OF_SEAL,
        ]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        let cond = if ctx.is_started() { ctx.cond() } else { 0 };
        let talked = ctx.get_int(TALKED);
        match event {
            "30832-05.html" | "30832-06.html" | "30832-12.html" | "30832-13.html"
            | "30832-18.html" => {}
            "30832-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30832-07.html" if cond == 1 => ctx.set_cond(2, true),
            "30832-11.html" if cond == 5 && talked == 1 => ctx.set_var(TALKED, "2".to_string()),
            "30832-14.html" if cond == 5 && talked == 2 => {
                ctx.unset(TALKED);
                ctx.give_items(ORDER, 1);
                ctx.set_cond(6, true);
            }
            "30832-17.html" if cond == 9 && talked == 1 => ctx.set_var(TALKED, "2".to_string()),
            "30832-19.html" if cond == 9 && talked == 2 => {
                ctx.give_items(TRANSFORM_BOOK, 1);
                ctx.give_adena(67550, true);
                ctx.exit_quest(false, true);
            }
            "30701-03.html" if cond == 2 => ctx.set_cond(3, true),
            "30464-03.html" if cond == 6 => {
                ctx.take_items(ORDER, -1);
                ctx.set_cond(7, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        let npc = ctx.npc_id;
        if npc != GLASS_JAGUAR && ctx.is_cond(3) {
            let have = ctx.quest_items_count(ECTOPLASM);
            let count = if npc == MIRROR && have + 2 < ECTOPLASM_COUNT {
                2
            } else {
                1
            };
            let chance = CHANCES[(npc - GHOST1).to_usize()];
            if ctx.roll(1000) < chance && have + count < ECTOPLASM_COUNT {
                ctx.give_items(ECTOPLASM, 1);
            }
            give_item(ctx, ECTOPLASM, count, ECTOPLASM_COUNT, 4);
        } else if npc == GLASS_JAGUAR && ctx.is_cond(7) {
            give_item(ctx, GLASS_JAGUAR_CRYSTAL, 1, CRYSTAL_COUNT, 8);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let cond = ctx.cond();
        let page = match ctx.npc_id {
            HARDIN if ctx.is_created() => Some(if ctx.player_level() >= MIN_LEVEL {
                "30832-01.htm"
            } else {
                "30832-02.htm"
            }),
            HARDIN if ctx.is_completed() => return Some(ctx.already_completed_html()),
            HARDIN => match cond {
                1 => Some("30832-04.html"),
                2..=4 => Some("30832-08.html"),
                5 => match ctx.get_int(TALKED) {
                    1 => Some("30832-10.html"),
                    2 => Some("30832-12.html"),
                    _ if ctx.quest_items_count(STABILIZED_ECTOPLASM) > 0 => {
                        ctx.take_items(STABILIZED_ECTOPLASM, -1);
                        ctx.set_var(TALKED, "1".to_string());
                        Some("30832-09.html")
                    }
                    _ => Some("30832-08.html"),
                },
                6..=8 => Some("30832-15.html"),
                9 => match ctx.get_int(TALKED) {
                    1 => {
                        ctx.set_var(TALKED, "2".to_string());
                        Some("30832-17.html")
                    }
                    2 => Some("30832-18.html"),
                    _ => {
                        ctx.take_items(BOOK_OF_SEAL, -1);
                        ctx.set_var(TALKED, "1".to_string());
                        Some("30832-16.html")
                    }
                },
                _ => None,
            },
            _ if !ctx.is_started() => None,
            ERRICKIN => match cond {
                1 => Some("30701-01.html"),
                2 => Some("30701-02.html"),
                3 => Some("30701-04.html"),
                4 => {
                    if ctx.quest_items_count(ECTOPLASM) < ECTOPLASM_COUNT {
                        ctx.give_items(STABILIZED_ECTOPLASM, 1);
                        ctx.set_cond(5, true);
                        Some("30701-06.html")
                    } else {
                        ctx.take_items(ECTOPLASM, -1);
                        Some("30701-05.html")
                    }
                }
                _ => Some("30701-07.html"),
            },
            _ => match cond {
                1..=5 => Some("30464-01.html"),
                6 => Some("30464-02.html"),
                7 => Some("30464-04.html"),
                8 => {
                    ctx.give_items(BOOK_OF_SEAL, 1);
                    ctx.take_items(GLASS_JAGUAR_CRYSTAL, -1);
                    ctx.set_cond(9, true);
                    Some("30464-05.html")
                }
                _ => Some("30464-06.html"),
            },
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
