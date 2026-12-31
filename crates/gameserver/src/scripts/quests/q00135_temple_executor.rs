//! Temple Executor (135) — port of
//! `dist/game/data/scripts/quests/Q00135_TempleExecutor/`: Shegfield sends
//! the player to Alex; ten each of stolen cargo, hate crystals and treasure
//! maps from the Delu lizardmen buy Sonin's, Pano's and Alex's credentials,
//! and Shegfield gives the Temple Executor's badge (for 137).
//!
//! F169: a kill credits a random party member on cond 3 but Java gives the
//! drops to the killer and moves the member's cond by the killer's items;
//! here both are the member's.
//! F170: Shegfield's reward button pays at any step; here it needs the three
//! credentials handed in.
//! Round 22: Shegfield's and Alex's go-ahead buttons take their own step
//! only, and every page answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::util::lookup;

pub const QUEST_NAME: &str = "Q00135_TempleExecutor";

// NPCs
const SHEGFIELD: i32 = 30068;
const PANO: i32 = 30078;
const ALEX: i32 = 30291;
const SONIN: i32 = 31773;
// Items
const STOLEN_CARGO: i32 = 10328;
const HATE_CRYSTAL: i32 = 10329;
const OLD_TREASURE_MAP: i32 = 10330;
const SONINS_CREDENTIALS: i32 = 10331;
const PANOS_CREDENTIALS: i32 = 10332;
const ALEXS_CREDENTIALS: i32 = 10333;
const BADGE_TEMPLE_EXECUTOR: i32 = 10334;
// Monsters and their chance in 1000.
const MOBS: [(i32, i32); 5] = [
    (20781, 439), // Delu Lizardman Shaman
    (21104, 439), // Delu Lizardman Supplier
    (21105, 504), // Delu Lizardman Special Agent
    (21106, 423), // Cursed Seer
    (21107, 902), // Delu Lizardman Commander
];
const MOB_IDS: [i32; 5] = [MOBS[0].0, MOBS[1].0, MOBS[2].0, MOBS[3].0, MOBS[4].0];

const MIN_LEVEL: i32 = 35;
const ITEM_COUNT: i64 = 10;
const MAX_REWARD_LEVEL: i32 = 41;

const QUEST_ITEMS: &[i32] = &[
    STOLEN_CARGO,
    HATE_CRYSTAL,
    OLD_TREASURE_MAP,
    SONINS_CREDENTIALS,
    PANOS_CREDENTIALS,
    ALEXS_CREDENTIALS,
];

pub struct Q00135TempleExecutor;

impl QuestScript for Q00135TempleExecutor {
    fn id(&self) -> i32 {
        135
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00135_TempleExecutor"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHEGFIELD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHEGFIELD, ALEX, SONIN, PANO]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOB_IDS
    }
    fn quest_items(&self) -> &[i32] {
        QUEST_ITEMS
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        match event {
            "30291-02a.html" | "30291-04.html" | "30291-05.html" | "30291-06.html"
            | "30068-08.html" | "30068-09.html" | "30068-10.html" => {}
            "30068-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            // J, fixed: Java moves both from any step, sending a finished hunt
            // back to the start.
            "30068-04.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "30291-07.html" if ctx.is_cond(2) && ctx.get_var("talk").is_some() => {
                ctx.unset("talk");
                ctx.set_cond(3, true);
            }
            "30068-11.html" if ctx.is_cond(5) && ctx.get_var("talk").is_some() => {
                ctx.give_items(BADGE_TEMPLE_EXECUTOR, 1);
                ctx.give_adena(16924, true);
                if ctx.player_level() < MAX_REWARD_LEVEL {
                    ctx.add_exp_and_sp(30000, 2000);
                }
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member_on_cond(3) {
            return;
        }
        let chance = lookup(&MOBS, ctx.npc_id).unwrap_or(0);
        if ctx.roll(1000) < chance {
            let item = if ctx.quest_items_count(STOLEN_CARGO) < ITEM_COUNT {
                STOLEN_CARGO
            } else if ctx.quest_items_count(HATE_CRYSTAL) < ITEM_COUNT {
                HATE_CRYSTAL
            } else {
                OLD_TREASURE_MAP
            };
            ctx.give_items(item, 1);
            if [STOLEN_CARGO, HATE_CRYSTAL, OLD_TREASURE_MAP]
                .iter()
                .all(|&i| ctx.quest_items_count(i) >= ITEM_COUNT)
            {
                ctx.set_cond(4, true);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let no_quest = ctx.no_quest_html();
        if ctx.npc_id != SHEGFIELD && !ctx.is_started() {
            return Some(no_quest);
        }
        let cond = ctx.cond();
        let page = match ctx.npc_id {
            SHEGFIELD if ctx.is_created() => {
                if ctx.player_level() >= MIN_LEVEL {
                    "30068-01.htm"
                } else {
                    "30068-02.htm"
                }
            }
            SHEGFIELD if ctx.is_completed() => return Some(ctx.already_completed_html()),
            #[expect(clippy::match_same_arms, reason = "one row per step, in order")]
            SHEGFIELD => match cond {
                1 => {
                    ctx.set_cond(2, true);
                    "30068-04.html"
                }
                2 | 3 => "30068-05.html",
                4 => "30068-06.html",
                5 if ctx.get_var("talk").is_some() => "30068-08.html",
                5 if [PANOS_CREDENTIALS, SONINS_CREDENTIALS, ALEXS_CREDENTIALS]
                    .iter()
                    .all(|&i| ctx.quest_items_count(i) > 0) =>
                {
                    ctx.take_items(SONINS_CREDENTIALS, -1);
                    ctx.take_items(PANOS_CREDENTIALS, -1);
                    ctx.take_items(ALEXS_CREDENTIALS, -1);
                    ctx.set_var("talk", "1");
                    "30068-07.html"
                }
                5 => "30068-06.html",
                _ => return Some(no_quest),
            },
            ALEX => match cond {
                1 => "30291-01.html",
                2 if ctx.get_var("talk").is_some() => "30291-03.html",
                2 => {
                    ctx.set_var("talk", "1");
                    "30291-02.html"
                }
                3 => "30291-08.html",
                4 if ctx.quest_items_count(PANOS_CREDENTIALS) > 0
                    && ctx.quest_items_count(SONINS_CREDENTIALS) > 0 =>
                {
                    if ctx.quest_items_count(OLD_TREASURE_MAP) < ITEM_COUNT {
                        return Some(no_quest);
                    }
                    ctx.set_cond(5, true);
                    ctx.take_items(OLD_TREASURE_MAP, -1);
                    ctx.give_items(ALEXS_CREDENTIALS, 1);
                    "30291-10.html"
                }
                4 => "30291-09.html",
                5 => "30291-11.html",
                _ => return Some(no_quest),
            },
            PANO | SONIN => {
                let (prefix, flag, item, credentials) = if ctx.npc_id == PANO {
                    ("30078", "Pano", HATE_CRYSTAL, PANOS_CREDENTIALS)
                } else {
                    ("31773", "Sonin", STOLEN_CARGO, SONINS_CREDENTIALS)
                };
                let n = match cond {
                    1 => "01",
                    2 => "02",
                    3 => "03",
                    4 if ctx.get_var(flag).is_none() => {
                        if ctx.quest_items_count(item) < ITEM_COUNT {
                            return Some(no_quest);
                        }
                        ctx.take_items(item, -1);
                        ctx.give_items(credentials, 1);
                        ctx.set_var(flag, "1");
                        "04"
                    }
                    5 => "05",
                    _ => return Some(no_quest),
                };
                return Some(format!("{prefix}-{n}.html"));
            }
            _ => return Some(no_quest),
        };
        Some(page.to_string())
    }
}
