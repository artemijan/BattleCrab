//! `ai/others/Mammons/Mammons.java` — the chat windows of the Blacksmith,
//! Merchant and Priest of Mammon. Their hourly move between towns lives in
//! [`crate::game_loop::npc::area::respawn_mammons`].
//!
//! The first-talk page is `<npcId>.html`; `onEvent` serves the listed pages
//! and ignores anything else (the shop buttons are `multisell` bypasses).

use crate::game_loop::npc::area::{BLACKSMITH_OF_MAMMON, MERCHANT_OF_MAMMON, PRIEST_OF_MAMMON};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const NPCS: [i32; 3] = [BLACKSMITH_OF_MAMMON, MERCHANT_OF_MAMMON, PRIEST_OF_MAMMON];

/// The pages Java's `onEvent` echoes back.
const PAGES: [&str; 8] = [
    "31126.html",
    "31126-01.html",
    "31126-02.html",
    "31126-03.html",
    "31126-04.html",
    "31126-05.html",
    "31126-06.html",
    "33739-01.html",
];

pub struct Mammons;

impl QuestScript for Mammons {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Mammons"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/Mammons"
    }
    fn start_npcs(&self) -> &[i32] {
        &NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        &NPCS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &NPCS
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_event(&self, _ctx: &mut QuestCtx, event: &str) -> Option<String> {
        PAGES.contains(&event).then(|| event.to_string())
    }
}
