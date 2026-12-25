//! Shadow Fox - 2 (140) — port of
//! `dist/game/data/scripts/quests/Q00140_ShadowFoxPart2/`: Kluck sends the
//! player to Xenovia, who turns Dark Crystals into Dark Oxyde until the
//! Cryptogram of the Goddess Sword comes out.
//!
//! F170: Xenovia's exchange and Kluck's reward buttons work at any step;
//! here the exchange needs cond 3 with five crystals and the reward the
//! cryptogram handed in.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00140_ShadowFoxPart2";

// NPCs
const KLUCK: i32 = 30895;
const XENOVIA: i32 = 30912;
// Items
const DARK_CRYSTAL: i32 = 10347;
const DARK_OXYDE: i32 = 10348;
const CRYPTOGRAM_OF_THE_GODDESS_SWORD: i32 = 10349;
// Monsters and their crystal chance.
const MOBS: [(i32, i32); 4] = [
    (20789, 45),  // Crokian
    (20790, 58),  // Dailaon
    (20791, 100), // Crokian Warrior
    (20792, 92),  // Farhite
];
const MOB_IDS: [i32; 4] = [MOBS[0].0, MOBS[1].0, MOBS[2].0, MOBS[3].0];

const MIN_LEVEL: i32 = 37;
const MAX_REWARD_LEVEL: i32 = 42;
const CHANCE: i32 = 8;
const CRYSTAL_COUNT: i64 = 5;
const OXYDE_COUNT: i64 = 2;

pub struct Q00140ShadowFoxPart2;

impl QuestScript for Q00140ShadowFoxPart2 {
    fn id(&self) -> i32 {
        140
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00140_ShadowFoxPart2"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KLUCK]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KLUCK, XENOVIA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOB_IDS
    }
    fn quest_items(&self) -> &[i32] {
        &[DARK_CRYSTAL, DARK_OXYDE, CRYPTOGRAM_OF_THE_GODDESS_SWORD]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        match event {
            "30895-05.html" | "30895-06.html" | "30912-03.html" | "30912-04.html"
            | "30912-05.html" | "30912-08.html" | "30895-10.html" => {}
            "30895-03.htm" => {
                if !ctx.is_created()
                    || ctx.player_level() < MIN_LEVEL
                    || !ctx.other_quest_completed(
                        crate::scripts::quests::q00139_shadow_fox_part1::QUEST_NAME,
                    )
                {
                    return None;
                }
                ctx.start_quest();
            }
            // J, fixed: Java takes these at any step (07 sent a finished hunt
            // back to the start).
            "30895-07.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "30912-06.html" if ctx.is_cond(2) => ctx.set_var("talk", "1"),
            "30912-09.html" if ctx.is_cond(2) && ctx.get_var("talk").is_some() => {
                ctx.unset("talk");
                ctx.set_cond(3, true);
            }
            "30912-14.html"
                if ctx.is_cond(3) && ctx.quest_items_count(DARK_CRYSTAL) >= CRYSTAL_COUNT =>
            {
                if ctx.roll(10) < CHANCE {
                    if ctx.quest_items_count(DARK_OXYDE) < OXYDE_COUNT {
                        ctx.give_items(DARK_OXYDE, 1);
                        ctx.take_items(DARK_CRYSTAL, 5);
                        return Some("30912-12.html".to_string());
                    }
                    ctx.give_items(CRYPTOGRAM_OF_THE_GODDESS_SWORD, 1);
                    ctx.take_items(DARK_CRYSTAL, -1);
                    ctx.take_items(DARK_OXYDE, -1);
                    ctx.set_cond(4, true);
                    return Some("30912-13.html".to_string());
                }
                ctx.take_items(DARK_CRYSTAL, 5);
            }
            "30895-11.html" if ctx.is_cond(4) && ctx.get_var("talk").is_some() => {
                ctx.give_adena(18775, true);
                if ctx.player_level() <= MAX_REWARD_LEVEL {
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
        let chance = MOBS
            .iter()
            .find(|(id, _)| *id == ctx.npc_id)
            .map_or(0, |m| m.1);
        if ctx.roll(100) < chance {
            ctx.give_items(DARK_CRYSTAL, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let no_quest = ctx.no_quest_html();
        let page = match ctx.npc_id {
            KLUCK if ctx.is_created() => {
                if ctx.player_level() < MIN_LEVEL {
                    "30895-02.htm"
                } else if ctx.other_quest_completed(
                    crate::scripts::quests::q00139_shadow_fox_part1::QUEST_NAME,
                ) {
                    "30895-01.htm"
                } else {
                    "30895-00.htm"
                }
            }
            KLUCK if ctx.is_completed() => return Some(ctx.already_completed_html()),
            KLUCK => match ctx.cond() {
                1 => "30895-04.html",
                2 | 3 => "30895-08.html",
                4 if ctx.get_var("talk").is_some() => "30895-10.html",
                4 => {
                    ctx.take_items(CRYPTOGRAM_OF_THE_GODDESS_SWORD, -1);
                    ctx.set_var("talk", "1");
                    "30895-09.html"
                }
                _ => return Some(no_quest),
            },
            XENOVIA if ctx.is_started() => match ctx.cond() {
                1 => "30912-01.html",
                2 if ctx.get_var("talk").is_some() => "30912-07.html",
                2 => "30912-02.html",
                3 if ctx.quest_items_count(DARK_CRYSTAL) >= CRYSTAL_COUNT => "30912-11.html",
                3 => "30912-10.html",
                4 => "30912-15.html",
                _ => return Some(no_quest),
            },
            _ => return Some(no_quest),
        };
        Some(page.to_string())
    }
}
