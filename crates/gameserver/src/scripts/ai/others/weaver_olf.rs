//! WeaverOlf — port of `ai/others/WeaverOlf`. Olf Kanore and Olf Adams
//! unseal magic pins, pouches, rune clips and ornaments for adena; the
//! grade of what comes out is a roll, and half the time nothing does.
//!
//! F138: Java checks `getAdena() > price`, so a player holding exactly the
//! fee is sent away; the port takes the fee from anyone who has it.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const OLFS: [i32; 2] = [
    32610, // Olf Kanore
    32612, // Olf Adams
];

/// By grade: C, B, A, S.
const UNSEAL_PRICE: [i64; 4] = [3200, 11800, 26500, 136600];

/// The roll (of 200) at or under which each outcome lands: top, high, mid,
/// low; above the last nothing comes out.
const CHANCES: [i32; 4] = [1, 10, 40, 100];

/// Per grade: the sealed item, then top, high, mid and low.
const PINS: [[i32; 5]; 4] = [
    [13898, 13905, 13904, 13903, 13902], // C
    [13899, 13909, 13908, 13907, 13906], // B
    [13900, 13913, 13912, 13911, 13910], // A
    [13901, 13917, 13916, 13915, 13914], // S
];
const POUCHES: [[i32; 5]; 4] = [
    [13918, 13925, 13924, 13923, 13922], // C
    [13919, 13929, 13928, 13927, 13926], // B
    [13920, 13933, 13932, 13931, 13930], // A
    [13921, 13937, 13936, 13935, 13934], // S
];
/// Rune clips (A, S), then ornaments (A, S).
const CLIPS_ORNAMENTS: [[i32; 5]; 4] = [
    [14902, 14909, 14908, 14907, 14906], // clip A
    [14903, 14913, 14912, 14911, 14910], // clip S
    [14904, 14917, 14916, 14915, 14914], // ornament A
    [14905, 14921, 14920, 14919, 14918], // ornament S
];

/// The pages the two Olfs' buttons open. Java answers with whatever it is
/// asked for.
const PAGES: [&str; 8] = [
    "32610-2.htm",
    "32610-3.htm",
    "32610-4.htm",
    "32610-5.htm",
    "32612-2.htm",
    "32612-3.htm",
    "32612-4.htm",
    "32612-5.htm",
];

const ADENA: i32 = 57;
const WHAT_A_PREDICAMENT_MY_ATTEMPTS_WERE_UNSUCCESSFUL: i32 = 1300162;

pub struct WeaverOlf;

/// `<grade>_grade_<kind>` → the price and the item row. Java indexes the
/// arrays straight from the bypass, so an out-of-range grade throws; here it
/// is simply no answer.
fn unseal_row(event: &str) -> Option<(i64, [i32; 5])> {
    let grade = event.get(0..1)?.parse::<usize>().ok()?;
    let price = *UNSEAL_PRICE.get(grade)?;
    let row = if event.ends_with("_pin") {
        PINS.get(grade)
    } else if event.ends_with("_pouch") {
        POUCHES.get(grade)
    } else if event.ends_with("_clip") {
        grade.checked_sub(2).and_then(|i| CLIPS_ORNAMENTS.get(i))
    } else if event.ends_with("_ornament") {
        CLIPS_ORNAMENTS.get(grade)
    } else {
        None
    }?;
    Some((price, *row))
}

impl QuestScript for WeaverOlf {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "WeaverOlf"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/WeaverOlf"
    }
    fn start_npcs(&self) -> &[i32] {
        &OLFS
    }
    fn talk_npcs(&self) -> &[i32] {
        &OLFS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}-1.htm", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !event.contains("_grade_") {
            return PAGES.contains(&event).then(|| event.to_string());
        }
        let (price, items) = unseal_row(event)?;
        if ctx.quest_items_count(items[0]) == 0 {
            return Some(format!("{}-no.htm", ctx.npc_id));
        }
        if ctx.quest_items_count(ADENA) < price {
            return Some(format!("{}-low.htm", ctx.npc_id));
        }
        ctx.take_items(ADENA, price);
        ctx.take_items(items[0], 1);
        let roll = ctx.roll(200);
        match CHANCES.iter().position(|&c| roll <= c) {
            Some(i) => {
                ctx.give_items(items[i + 1], 1);
            }
            None => {
                let npc = ctx.npc;
                ctx.npc_say_of(npc, WHAT_A_PREDICAMENT_MY_ATTEMPTS_WERE_UNSUCCESSFUL);
            }
        }
        None
    }
}
