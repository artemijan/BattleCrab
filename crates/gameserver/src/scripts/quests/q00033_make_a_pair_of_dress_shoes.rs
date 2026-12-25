//! Make a Pair of Dress Shoes (33) — `quests/Q00033_MakeAPairOfDressShoes`,
//! Salvation's level-85 version. Trader Woodley sends the player to Maid
//! Leikar, then Trader Ian sells 360 Leather and 90 Threads for 300,000 Adena,
//! which Woodley makes into a Dress Shoes Box for a further 200,000.
//!
//! As in Java, the events check no cond and the quest has no prerequisite.
//!
//! F57: Java's Ian answers "go see Woodley" (30164-04) at cond 4, which the
//! quest never sets; once paid (cond 5) he had nothing to say. The port
//! answers at cond 5.

use crate::game_loop::quests::{QuestCtx, QuestScript};

// NPCs
const IAN: i32 = 30164;
const WOODLEY: i32 = 30838;
const LEIKAR: i32 = 31520;
// Items
const LEATHER: i32 = 36516;
const THREAD: i32 = 36556;
const ADENA: i32 = 57;
const DRESS_SHOES_BOX: i32 = 7113;
// Misc
const MIN_LEVEL: i32 = 85;
const LEATHER_COUNT: i64 = 360;
const THREAD_COUNT: i64 = 90;
/// What Woodley wants to see at cond 3 (`ADENA_COUNT`).
const ADENA_COUNT: i64 = 500_000;
/// Woodley's fee (`ADENA_COUNT2`).
const ADENA_COUNT2: i64 = 200_000;
/// Ian's price (`ADENA_COUNT3`).
const ADENA_COUNT3: i64 = 300_000;

fn count(ctx: &QuestCtx, item: i32) -> i64 {
    ctx.quest_items_count(item)
}

pub struct Q00033MakeAPairOfDressShoes;

impl QuestScript for Q00033MakeAPairOfDressShoes {
    fn id(&self) -> i32 {
        33
    }
    fn name(&self) -> &'static str {
        "Q00033_MakeAPairOfDressShoes"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00033_MakeAPairOfDressShoes"
    }
    fn start_npcs(&self) -> &[i32] {
        &[WOODLEY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[WOODLEY, IAN, LEIKAR]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let cond = ctx.cond();
        let html = match ctx.npc_id {
            WOODLEY => {
                if ctx.is_created() {
                    if ctx.player_level() >= MIN_LEVEL {
                        "30838-01.htm".to_string()
                    } else {
                        "30838-02.html".to_string()
                    }
                } else if ctx.is_completed() {
                    ctx.already_completed_html()
                } else {
                    match cond {
                        1 => "30838-04.html".to_string(),
                        2 => "30838-05.html".to_string(),
                        3 => {
                            if count(ctx, LEATHER) >= LEATHER_COUNT
                                && count(ctx, THREAD) >= THREAD_COUNT
                                && count(ctx, ADENA) >= ADENA_COUNT
                            {
                                "30838-07.html".to_string()
                            } else {
                                "30838-08.html".to_string()
                            }
                        }
                        5 => "30838-07.html".to_string(),
                        _ => ctx.no_quest_html(),
                    }
                }
            }
            LEIKAR if ctx.is_started() => match cond {
                1 => "31520-01.html".to_string(),
                2 => "31520-03.html".to_string(),
                _ => ctx.no_quest_html(),
            },
            IAN if ctx.is_started() => match cond {
                3 => "30164-01.html".to_string(),
                5 => "30164-04.html".to_string(),
                _ => ctx.no_quest_html(),
            },
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30838-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30838-06.html" => ctx.set_cond(3, true),
            "30838-13.html" => {
                if count(ctx, ADENA) < ADENA_COUNT2 {
                    return Some("30838-10.html".to_string());
                }
                ctx.take_items(LEATHER, LEATHER_COUNT);
                ctx.take_items(THREAD, THREAD_COUNT);
                ctx.take_items(ADENA, ADENA_COUNT2);
                ctx.give_items(DRESS_SHOES_BOX, 1);
                ctx.exit_quest(false, true);
            }
            "31520-02.html" => ctx.set_cond(2, true),
            "30164-02.html" => {
                if count(ctx, ADENA) < ADENA_COUNT3 {
                    return Some("30164-03.html".to_string());
                }
                ctx.give_items(LEATHER, LEATHER_COUNT);
                ctx.give_items(THREAD, THREAD_COUNT);
                ctx.take_items(ADENA, ADENA_COUNT3);
                ctx.set_cond(5, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }
}
