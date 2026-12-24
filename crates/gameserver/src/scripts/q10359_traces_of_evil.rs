//! Traces of Evil (10359) — port of
//! `dist/game/data/scripts/quests/Q10359_TracesOfEvil/`: the Adventurers'
//! Guildsman sends the player to Fred, who wants twenty Suspicious Fragments
//! (40% a kill) and then sends them, by race and fighter or mage, to one of
//! eight masters (cond 4–11). Any of the eight pays at cond 4–11; each
//! master's page for the player's race decides whether it offers the reward.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10359_TracesOfEvil";

// NPCs
const ADVENTURER_GUIDE: i32 = 31795;
const FRED: i32 = 33179;
const RAYMOND: i32 = 30289;
const RAINS: i32 = 30288;
const TOBIAS: i32 = 30297;
const DRIKUS: i32 = 30505;
const MENDIO: i32 = 30504;
const GERSHWIN: i32 = 32196;
const ESRANDELL: i32 = 30158;
const ELLENIA: i32 = 30155;
const MONSTERS: [i32; 7] = [
    20067, // Monster Eye Watcher
    20070, // Lesser Basilisk
    20072, // Basilisk
    23097, // Skeleton Marauder
    23098, // Granite Golem
    23026, // Sahara
    20192, // Tyrant
];
// Items
const FRAGMENT: i32 = 17586; // Suspicious Fragment

const MIN_LEVEL: i32 = 34;
const MAX_LEVEL: i32 = 40;

// `Race` ordinals.
const HUMAN: i32 = 0;
const ELF: i32 = 1;
const DARK_ELF: i32 = 2;
const ORC: i32 = 3;
const DWARF: i32 = 4;
const KAMAEL: i32 = 5;
const ERTHEIA: i32 = 6;

/// Each master's page by race, as Java's switches give them:
/// `(dark elf, human mage, human fighter, orc, dwarf, kamael, elf mage,
/// elf fighter)`, as page numbers.
const MASTER_PAGES: [(i32, [u8; 8]); 8] = [
    (RAYMOND, [1, 8, 2, 3, 4, 5, 6, 7]),
    (RAINS, [1, 2, 8, 3, 4, 5, 6, 7]),
    (TOBIAS, [8, 1, 2, 3, 4, 5, 6, 7]),
    (DRIKUS, [1, 2, 3, 8, 4, 5, 6, 7]),
    (MENDIO, [1, 2, 3, 4, 8, 5, 6, 7]),
    (GERSHWIN, [1, 2, 3, 4, 5, 8, 6, 7]),
    (ESRANDELL, [1, 2, 3, 4, 5, 6, 8, 7]),
    (ELLENIA, [1, 2, 3, 4, 5, 6, 7, 8]),
];

pub struct Q10359TracesOfEvil;

impl QuestScript for Q10359TracesOfEvil {
    fn id(&self) -> i32 {
        10359
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10359_TracesOfEvil"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURER_GUIDE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            ADVENTURER_GUIDE,
            FRED,
            RAYMOND,
            RAINS,
            TOBIAS,
            DRIKUS,
            MENDIO,
            GERSHWIN,
            ESRANDELL,
            ELLENIA,
        ]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("31795-09.htm".to_string());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "31795-08.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31795-02.htm" | "31795-03.htm" | "33179-02.htm" | "30297-09.html"
            | "30289-09.html" | "30288-09.html" | "30505-09.html" | "30504-09.html"
            | "30158-09.html" | "32196-09.html" | "30155-09.html" => Some(event.to_string()),
            "31795-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "33179-03.htm" if ctx.is_cond(1) => {
                ctx.set_cond(2, false);
                ctx.play_sound(quest_sounds::MIDDLE);
                Some(event.to_string())
            }
            "30297-10.html" | "30289-10.html" | "30288-10.html" | "30505-10.html"
            | "30504-10.html" | "30158-10.html" | "32196-10.html" | "30155-10.html"
                if (4..=11).contains(&ctx.cond()) =>
            {
                ctx.add_exp_and_sp(1800000, 216);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(2) {
            return;
        }
        if ctx.roll(100) < 40 {
            ctx.give_items(FRAGMENT, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if ctx.quest_items_count(FRAGMENT) == 20 {
            ctx.play_sound(quest_sounds::MIDDLE);
            ctx.set_cond(3, false);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if npc == ADVENTURER_GUIDE {
                html = "31795-01.htm".to_string();
            }
        } else if ctx.is_started() {
            match npc {
                ADVENTURER_GUIDE => html = "31795-06.htm".to_string(),
                FRED => match ctx.cond() {
                    1 => html = "33179-01.htm".to_string(),
                    2 => html = "33179-04.htm".to_string(),
                    3 => {
                        let mage = ctx.is_mage_class();
                        let step = match ctx.player_race() {
                            HUMAN if mage => Some((4, "33179-06.htm")),
                            HUMAN => Some((5, "33179-11.htm")),
                            DARK_ELF => Some((6, "33179-05.htm")),
                            ORC => Some((7, "33179-07.htm")),
                            DWARF => Some((8, "33179-08.htm")),
                            KAMAEL => Some((9, "33179-09.htm")),
                            ELF if mage => Some((11, "33179-12.htm")),
                            ELF => Some((10, "33179-10.htm")),
                            _ => None,
                        };
                        if let Some((cond, page)) = step {
                            ctx.set_cond(cond, false);
                            html = page.to_string();
                        }
                        ctx.take_items(FRAGMENT, 20);
                        ctx.play_sound(quest_sounds::MIDDLE);
                    }
                    _ => {}
                },
                _ if (4..=11).contains(&ctx.cond()) => {
                    if let Some(page) = master_page(ctx, npc) {
                        html = page;
                    }
                }
                _ => {}
            }
        } else if npc == ADVENTURER_GUIDE {
            html = "31795-07.html".to_string();
        } else if npc == FRED {
            html = "33179-13.html".to_string();
        } else {
            html = format!("{npc}-11.html");
        }
        Some(html)
    }
}

/// The master's page for the player's race and class.
fn master_page(ctx: &QuestCtx, npc: i32) -> Option<String> {
    let (_, pages) = MASTER_PAGES.iter().find(|(id, _)| *id == npc)?;
    let mage = ctx.is_mage_class();
    let slot = match ctx.player_race() {
        DARK_ELF => 0,
        HUMAN if mage => 1,
        HUMAN => 2,
        ORC => 3,
        DWARF => 4,
        KAMAEL => 5,
        ELF if mage => 6,
        ELF => 7,
        _ => return None,
    };
    Some(format!("{npc}-{:02}.html", pages[slot]))
}
