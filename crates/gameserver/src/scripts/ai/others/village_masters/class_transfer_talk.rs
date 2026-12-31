//! `ClassTransferTalk` — port of `ai/others/VillageMasters/ClassTransferTalk`:
//! the "Can you tell me about the 1st Class Transfer?" pages of the village
//! masters. It only explains; the transfer itself is Q10331 Start of Fate.
//!
//! Java's `onEvent` lists every sub-page but Franco's (`32153-03` to
//! `32153-06`) and Devon's last two (`32160-10`, `32160-11`, which his
//! fighter page `32160-07` links), so those buttons answer nothing there.
//! They are served here (Devon's: round 9).

use crate::game_loop::quests::{QuestCtx, QuestScript};

const HUMAN: i32 = 0;
const ELF: i32 = 1;
const DARK_ELF: i32 = 2;
const ORC: i32 = 3;
const DWARF: i32 = 4;

// Talking Island Village (Administrative office).
const FRANCO: i32 = 32153;
const RIVIAN: i32 = 32147;
const DEVON: i32 = 32160;
const TOOK: i32 = 32150;
const KAKAI: i32 = 30565;
const MOKA: i32 = 32157;
const VALFAR: i32 = 32146;

const FIRST_CLASS_TOWNS: [i32; 28] = [
    // Town of Gludio
    30289, 30288, 30297, 30505, 30504, 30503, 32196, // Town of Dion
    30070, 30066, 30462, 30508, 30595, 30594, 32199, // Gludin Village
    30290, 30499, 30498, 30500, 32193, 30373, 30037, // Town of Schuttgart
    32095, 32098, 32094, 32092, 32093, 32097, 32202,
];

const SECOND_CLASS_TOWNS: [i32; 63] = [
    // Town of Goddard
    31279, 31755, 31276, 32226, 32225, 31272, 31269, 31288, 31285, // Town of Aden
    30865, 30862, 32221, 32222, 30854, 30857, 30849, 30847, 30845, // Town of Giran
    30512, 30474, 32213, 32214, 30513, 30511, 30109, 30120, 30115, // Town of Rune
    31317, 31314, 31324, 31321, 31326, 31336, 31334, 31328, 31331, // Town of Oren
    30681, 30677, 30676, 30187, 30191, 30195, 32205, 32206, // Heine
    30905, 30900, 30894, 30897, 32210, 32209, 30913, 30910, // Hunters Village
    30687, 30685, 32218, 32217, 30694, 30689, 30699, 30704, // Ivory Tower
    30174, 30175, 30176,
];

const NPCS: [i32; 98] = {
    let mut all = [0; 98];
    let masters = [FRANCO, RIVIAN, DEVON, TOOK, KAKAI, MOKA, VALFAR];
    let mut i = 0;
    while i < masters.len() {
        all[i] = masters[i];
        i += 1;
    }
    let mut j = 0;
    while j < FIRST_CLASS_TOWNS.len() {
        all[i] = FIRST_CLASS_TOWNS[j];
        i += 1;
        j += 1;
    }
    let mut j = 0;
    while j < SECOND_CLASS_TOWNS.len() {
        all[i] = SECOND_CLASS_TOWNS[j];
        i += 1;
        j += 1;
    }
    all
};

/// The sub-pages a button may ask for: `<npc>-<page>.html`.
const PAGES: [(i32, std::ops::RangeInclusive<u32>); 6] = [
    (KAKAI, 2..=9),
    (RIVIAN, 2..=11),
    (TOOK, 2..=9),
    (FRANCO, 3..=6),
    (MOKA, 1..=4),
    (DEVON, 2..=11),
];

pub struct ClassTransferTalk;

impl QuestScript for ClassTransferTalk {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "ClassTransferTalk"
    }

    fn html_dir(&self) -> &'static str {
        "ai/others/VillageMasters/ClassTransferTalk"
    }

    fn start_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn talk_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn on_event(&self, _ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // Franco's own first page, which his sub-pages link back to.
        if event == "32153-02.html" {
            return Some(event.to_string());
        }
        let (npc, page) = event.strip_suffix(".html")?.split_once('-')?;
        let (npc, page) = (npc.parse::<i32>().ok()?, page.parse::<u32>().ok()?);
        PAGES
            .iter()
            .any(|(id, pages)| *id == npc && pages.contains(&page))
            .then(|| event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let npc = ctx.npc_id;
        // "Custom... retail still use old class transfer way for quest".
        if FIRST_CLASS_TOWNS.contains(&npc) {
            return Some("first_class_transfer.html".into());
        }
        if SECOND_CLASS_TOWNS.contains(&npc) {
            return Some("second_class_transfer.html".into());
        }
        let (race, mage) = (ctx.player_race(), ctx.is_mage_class());
        #[expect(clippy::match_same_arms, reason = "one row per master and test")]
        let page = match npc {
            FRANCO if race != HUMAN => "32153-01.html",
            FRANCO if mage => "32153-02.html",
            // "Custom (missing html for fighters?!)".
            FRANCO => "first_class_transfer.html",
            RIVIAN if race != ELF => "32147-01.html",
            RIVIAN if mage => "32147-07.html",
            RIVIAN => "32147-02.html",
            DEVON if race != DARK_ELF => "32160-01.html",
            DEVON if mage => "32160-02.html",
            DEVON => "32160-07.html",
            TOOK if race != ORC => "32150-01.html",
            TOOK if mage => "32150-07.html",
            TOOK => "32150-02.html",
            KAKAI if race != ORC => "30565-01.html",
            KAKAI if mage => "30565-07.html",
            KAKAI => "30565-02.html",
            // "Custom because on retail you can access this with every race".
            MOKA if race == DWARF => "32157-01.html",
            MOKA => "32157-05.html",
            // "Retail like".
            VALFAR => "first_class_transfer.html",
            _ => return None,
        };
        Some(page.into())
    }
}
