//! An Ice Merchant's Dream (648) — port of
//! `dist/game/data/scripts/quests/Q00648_AnIceMerchantsDream/`, a repeatable
//! quest at 53: Rafforty buys the Frozen Labyrinth's silver and black ice
//! crystals, and after 115 the silver hemocytes too; the ice shelf turns
//! silver crystals into black ones by a guessing game.
//!
//! F185: Rafforty's start button checks nothing (his page asks for level
//! 53), and his "ask" and "later" buttons read a player who never took 115
//! as one who finished it, unlike his talk. The port checks the level and
//! reads 115 the same way everywhere. F176 as before. Round 22: each
//! button answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00648_AnIceMerchantsDream";

const RAFFORTY: i32 = 32020;
const ICE_SHELF: i32 = 32023;
const SILVER_HEMOCYTE: i32 = 8057;
const SILVER_ICE_CRYSTAL: i32 = 8077;
const BLACK_ICE_CRYSTAL: i32 = 8078;

const MIN_LEVEL: i32 = 53;
const EX: &str = "ex";
/// Monster, silver ice crystal chance, silver hemocyte chance.
const MONSTERS: [(i32, f64, f64); 19] = [
    (22080, 0.285, 0.048), // Massive Maze Bandersnatch
    (22081, 0.443, 0.0),   // Lost Watcher
    (22082, 0.510, 0.0),   // Elder Lost Watcher
    (22083, 0.477, 0.049), // Baby Panthera
    (22084, 0.477, 0.049), // Panthera
    (22085, 0.420, 0.043), // Lost Gargoyle
    (22086, 0.490, 0.050), // Lost Gargoyle Youngling
    (22087, 0.787, 0.081), // Pronghorn Spirit
    (22088, 0.480, 0.049), // Pronghorn
    (22089, 0.550, 0.056), // Ice Tarantula
    (22090, 0.570, 0.058), // Frost Tarantula
    (22091, 0.623, 0.0),   // Lost Iron Golem
    (22092, 0.623, 0.0),   // Frost Iron Golem
    (22093, 0.910, 0.093), // Lost Buffalo
    (22094, 0.553, 0.057), // Frost Buffalo
    (22095, 0.593, 0.061), // Ursus Cub
    (22096, 0.593, 0.061), // Ursus
    (22097, 0.693, 0.071), // Lost Yeti
    (22098, 0.717, 0.074), // Frost Yeti
];
const MONSTER_IDS: [i32; 19] = {
    let mut ids = [0; 19];
    let mut i = 0;
    while i < 19 {
        ids[i] = MONSTERS[i].0;
        i += 1;
    }
    ids
};

pub struct Q00648AnIceMerchantsDream;

fn q115_done(ctx: &mut QuestCtx) -> bool {
    ctx.other_quest_completed(crate::scripts::quests::q00115_the_other_side_of_truth::QUEST_NAME)
}

impl QuestScript for Q00648AnIceMerchantsDream {
    fn id(&self) -> i32 {
        648
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00648_AnIceMerchantsDream"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RAFFORTY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RAFFORTY, ICE_SHELF]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTER_IDS
    }
    fn quest_items(&self) -> &[i32] {
        &[SILVER_HEMOCYTE, SILVER_ICE_CRYSTAL, BLACK_ICE_CRYSTAL]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to, so the
        // shelf's game paid at Rafforty and his crystal purchase at the shelf.
        // Each button answers at its own NPC.
        let owner = if event.starts_with("32023-") || event.starts_with("REPLY") {
            ICE_SHELF
        } else {
            RAFFORTY
        };
        if !ctx.has_qs() || ctx.npc_id != owner {
            return None;
        }
        let done115 = q115_done(ctx);
        let going = ctx.is_started() && ctx.cond() >= 1;
        let ex = ctx.get_int(EX);
        let silver = ctx.quest_items_count(SILVER_ICE_CRYSTAL);
        let pick = |a: &'static str, b: &'static str| Some(if done115 { b } else { a }.to_string());
        match event {
            "ACCEPT" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a reset
                // step) and a failed offer is refused (J, fixed: once, from
                // CREATED).
                if ctx.is_created() {
                    if ctx.npc_id != RAFFORTY || ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                    if !done115 {
                        ctx.set_cond(2, false);
                    }
                }
                if done115 {
                    Some("32020-04.htm".to_string())
                } else {
                    Some("32020-05.htm".to_string())
                }
            }
            "ASK" if going => pick("32020-14.html", "32020-15.html"),
            "LATER" if going => pick("32020-19.html", "32020-20.html"),
            "REWARD" if going => {
                let black = ctx.quest_items_count(BLACK_ICE_CRYSTAL);
                if silver + black == 0 {
                    return Some("32020-18.html".to_string());
                }
                ctx.give_adena(silver * 300 + black * 1200, true);
                ctx.take_items(SILVER_ICE_CRYSTAL, -1);
                ctx.take_items(BLACK_ICE_CRYSTAL, -1);
                pick("32020-16.html", "32020-17.html")
            }
            "QUIT" if going => {
                if done115 {
                    Some("32020-22.html".to_string())
                } else {
                    ctx.exit_quest(true, true);
                    Some("32020-21.html".to_string())
                }
            }
            "32020-06.html" | "32020-07.html" | "32020-08.html" | "32020-09.html" if going => {
                Some(event.to_string())
            }
            "32020-23.html" if going => {
                ctx.exit_quest(true, true);
                Some(event.to_string())
            }
            "32023-04.html" if going && silver > 0 && ex == 0 => {
                let target = (ctx.roll(4) + 1) * 10;
                ctx.set_var(EX, target.to_string());
                Some(event.to_string())
            }
            "32023-05.html" | "32023-06.html" if going && silver > 0 && ex > 0 => {
                ctx.take_items(SILVER_ICE_CRYSTAL, 1);
                let step = if event == "32023-05.html" { 1 } else { 2 };
                ctx.set_var(EX, (ex + step).to_string());
                ctx.play_sound(quest_sounds::BROKEN_KEY);
                Some(event.to_string())
            }
            "REPLY4" | "REPLY5" if going && ex > 0 => {
                let target = ex / 10;
                let shift = if event == "REPLY4" { 0 } else { 2 };
                let guess = ex - target * 10 + shift;
                ctx.set_var(EX, "0".to_string());
                if target == guess {
                    ctx.give_items(BLACK_ICE_CRYSTAL, 1);
                    ctx.play_sound(quest_sounds::ENCHANT_SUCCESS);
                    Some("32023-07.html".to_string())
                } else {
                    ctx.play_sound(quest_sounds::ENCHANT_FAILED);
                    Some("32023-08.html".to_string())
                }
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some(&(_, silver, hemocyte)) = MONSTERS.iter().find(|m| m.0 == ctx.npc_id) else {
            return;
        };
        if !ctx.retarget_random_party_member(-1, 3) {
            return;
        }
        if ctx.cond() >= 1 {
            ctx.give_item_randomly(SILVER_ICE_CRYSTAL, 1, 0, silver, true);
        }
        if hemocyte > 0.0 && ctx.cond() >= 2 && q115_done(ctx) {
            ctx.give_item_randomly(SILVER_HEMOCYTE, 1, 0, hemocyte, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let done115 = q115_done(ctx);
        let page = if ctx.npc_id == RAFFORTY {
            if ctx.is_created() {
                Some(if ctx.player_level() < MIN_LEVEL {
                    "32020-01.htm"
                } else if done115 {
                    "32020-02.htm"
                } else {
                    "32020-03.htm"
                })
            } else if ctx.is_started() {
                let crystals = ctx.quest_items_count(SILVER_ICE_CRYSTAL)
                    + ctx.quest_items_count(BLACK_ICE_CRYSTAL);
                if done115 {
                    if ctx.is_cond(1) {
                        ctx.set_cond(2, true);
                    }
                    Some(if crystals > 0 {
                        "32020-13.html"
                    } else {
                        "32020-11.html"
                    })
                } else {
                    Some(if crystals > 0 {
                        "32020-12.html"
                    } else {
                        "32020-10.html"
                    })
                }
            } else {
                None
            }
        } else if !ctx.is_started() {
            Some("32023-01.html")
        } else if ctx.quest_items_count(SILVER_ICE_CRYSTAL) == 0 {
            Some("32023-02.html")
        } else if ctx.get_int(EX) % 10 == 0 {
            ctx.set_var(EX, "0".to_string());
            Some("32023-03.html")
        } else {
            Some("32023-09.html")
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
