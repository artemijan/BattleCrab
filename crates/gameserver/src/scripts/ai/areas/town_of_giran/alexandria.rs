//! Alexandria — port of `ai/areas/TownOfGiran/Alexandria`: Giran's luxury
//! trader turns a set of materials into a random Little Angel or Little
//! Devil agathion.
//!
//! Java's roll compares the draw with the running total *before* each entry
//! (`chance >= chance2`), which is true for the first one every time: only
//! the common agathion could ever drop. The roll here is the cumulative one
//! the chances describe.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ALEXANDRIA: i32 = 30098;

const REQUIRED_ITEMS: [(i32, i64); 7] = [
    (57, 3_550_000),
    (5094, 400),
    (6471, 200),
    (9814, 40),
    (9815, 30),
    (9816, 50),
    (9817, 50),
];

/// Big Head Elixir, which comes with the common agathion.
const ADDITIONAL: i32 = 10408;

/// `(item, chance of 1000)`; the first is the one with the extra item.
const LITTLE_DEVILS: [(i32, i32); 6] = [
    (10321, 600),
    (10322, 10),
    (10323, 10),
    (10324, 5),
    (10325, 5),
    (10326, 370),
];
const LITTLE_ANGELS: [(i32, i32); 6] = [
    (10315, 600),
    (10316, 10),
    (10317, 10),
    (10318, 5),
    (10319, 5),
    (10320, 370),
];

pub struct Alexandria;

impl QuestScript for Alexandria {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Alexandria"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/TownOfGiran/Alexandria"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ALEXANDRIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ALEXANDRIA]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[ALEXANDRIA]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let agathions = match event {
            "30098-02.html" => return Some(event.into()),
            "littleAngel" => &LITTLE_ANGELS,
            "littleDevil" => &LITTLE_DEVILS,
            _ => return None,
        };
        // J, fixed: Java's walk tests `(chance >= chance2) && (chance2 <
        // chance3)`, which the first entry always passes (chance2 is 0), so
        // every trade gave the 600-in-1000 agathion. The draw picks by the
        // listed chances, as the table means.
        let draw = ctx.roll(1000);
        let mut total = 0;
        let (index, &(item, _)) = agathions.iter().enumerate().find(|(_, (_, chance))| {
            total += chance;
            draw < total
        })?;
        // `takeAllItems`: all of them or none.
        if REQUIRED_ITEMS
            .iter()
            .any(|&(id, count)| ctx.quest_items_count(id) < count)
        {
            return Some("30098-04.html".into());
        }
        for (id, count) in REQUIRED_ITEMS {
            ctx.take_items(id, count);
        }
        ctx.give_items(item, 1);
        if index == 0 {
            ctx.give_items(ADDITIONAL, 1);
            return Some("30098-03a.html".into());
        }
        Some("30098-03.html".into())
    }
}
