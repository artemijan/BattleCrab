//! Kekropus' Letter (10390) — port of
//! `dist/game/data/scripts/quests/Q10390_KekropusLetter/`: after 10360, the
//! player's class master hands over Kekropus' call; Bathis gives the letter
//! and a Heine scroll, Gosta an Alligator Island scroll, and Eli pays.
//!
//! F171: the masters' start buttons ignore the level range the masters'
//! pages enforce (40–45), so a crafted bypass started it at any level. The
//! port refuses the start outside the range. Round 7: nor do they check
//! 10360, which only the talk gate reads; the port checks it too.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;

pub const QUEST_NAME: &str = "Q10390_KekropusLetter";

// NPCs
const RAYMOND: i32 = 30289;
const RAINS: i32 = 30288;
const TOBIAS: i32 = 30297;
const DRIKUS: i32 = 30505;
const MENDIO: i32 = 30504;
const GERSHWIN: i32 = 32196;
const ESRANDELL: i32 = 30158;
const ELLENIA: i32 = 30155;
const BATHIS: i32 = 30332;
const GOSTA: i32 = 30916;
const ELI: i32 = 33858;
const INVISIBLE_NPC: i32 = 19543;
const MASTERS: [i32; 8] = [
    RAYMOND, RAINS, TOBIAS, DRIKUS, MENDIO, GERSHWIN, ESRANDELL, ELLENIA,
];
// Items
const KEKROPUS_LETTER: i32 = 36706;
const HAINE_SOE: i32 = 37112; // Scroll of Escape: Heine
const ALLIGATOR_ISLAND_SOE: i32 = 37025; // Scroll of Escape: Alligator Island

const MIN_LEVEL: i32 = 40;
const MAX_LEVEL: i32 = 45;

const GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_46: i32 = 1802566;
const ALLIGATOR_ISLAND_IS_A_GOOD_HUNTING_ZONE: i32 = 1802552;

// `Race` ordinals.
const HUMAN: i32 = 0;
const ELF: i32 = 1;
const DARK_ELF: i32 = 2;
const ORC: i32 = 3;
const DWARF: i32 = 4;
const KAMAEL: i32 = 5;

pub struct Q10390KekropusLetter;

/// Java `isRightMaster`: the master of the player's own race (and, for the
/// human and elven guilds, of their fighter or mage line).
fn is_right_master(ctx: &QuestCtx) -> bool {
    let same_race = ctx.npc_race() == Some(ctx.player_race());
    match ctx.npc_id {
        RAYMOND | ESRANDELL => same_race && ctx.is_mage_class(),
        RAINS | ELLENIA => same_race && !ctx.is_mage_class(),
        TOBIAS | DRIKUS | MENDIO | GERSHWIN => same_race,
        _ => false,
    }
}

impl QuestScript for Q10390KekropusLetter {
    fn id(&self) -> i32 {
        10390
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10390_KekropusLetter"
    }
    fn start_npcs(&self) -> &[i32] {
        &MASTERS
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            RAYMOND, RAINS, TOBIAS, DRIKUS, MENDIO, GERSHWIN, ESRANDELL, ELLENIA, BATHIS, GOSTA,
            ELI,
        ]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_NPC]
    }
    fn quest_items(&self) -> &[i32] {
        &[KEKROPUS_LETTER, HAINE_SOE, ALLIGATOR_ISLAND_SOE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!ctx.other_quest_completed(
            crate::scripts::quests::q10360_certification_of_fate::QUEST_NAME,
        ))
        .then(String::new)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30289-03.htm" | "30288-03.htm" | "30297-03.htm" | "30505-03.htm" | "30504-03.htm"
            | "32196-03.htm" | "30158-03.htm" | "30155-03.htm" | "30916-02.html" => {
                Some(event.to_string())
            }
            "30289-04.htm" | "30288-04.htm" | "30297-04.htm" | "30505-04.htm" | "30504-04.htm"
            | "32196-04.htm" | "30158-04.htm" | "30155-04.htm" => {
                // Java's `startQuest` does nothing past CREATED, and the voice
                // and the page still come; a failed offer is refused (J, fixed:
                // Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some()
                        || ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some()
                    {
                        return None;
                    }
                    ctx.start_quest();
                }
                ctx.play_voice("Npcdialog1.kekrops_quest_1");
                Some(event.to_string())
            }
            "30332-09.html" if ctx.is_cond(1) => {
                ctx.give_items(KEKROPUS_LETTER, 1);
                Some(event.to_string())
            }
            "popup-letter.html" => {
                if ctx.is_cond(1) {
                    ctx.tutorial_show_html_file(event);
                    ctx.set_cond(2, true);
                }
                None
            }
            "30332-11.html" if ctx.is_cond(2) => {
                ctx.take_items(KEKROPUS_LETTER, -1);
                ctx.give_items(HAINE_SOE, 1);
                ctx.set_cond(3, true);
                Some(event.to_string())
            }
            "30916-03.html" if ctx.is_cond(3) => {
                ctx.give_items(ALLIGATOR_ISLAND_SOE, 1);
                ctx.set_cond(4, true);
                Some(event.to_string())
            }
            "33858-02.html" if ctx.is_cond(4) => {
                ctx.give_story_quest_reward();
                ctx.add_exp_and_sp(370440, 88);
                ctx.exit_quest(false, true);
                ctx.send_screen_message_npc_string(
                    GROW_STRONGER_UNTIL_KEKROPUS_AT_LV_46,
                    TOP_CENTER,
                    6000,
                );
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        let master = MASTERS.contains(&npc);
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if master {
                html = if ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some() {
                    format!("{npc}-06.html")
                } else if is_right_master(ctx) {
                    format!("{npc}-02.htm")
                } else {
                    format!("{npc}-01.htm")
                };
            }
        } else if ctx.is_started() {
            let cond = ctx.cond();
            let page = match npc {
                _ if master => (cond == 1).then(|| format!("{npc}-05.html")),
                BATHIS => match cond {
                    1 => {
                        let mage = ctx.is_mage_class();
                        match ctx.player_race() {
                            HUMAN if mage => Some("30332-01.html"),
                            HUMAN => Some("30332-02.html"),
                            DARK_ELF => Some("30332-03.html"),
                            ORC => Some("30332-04.html"),
                            DWARF => Some("30332-05.html"),
                            KAMAEL => Some("30332-06.html"),
                            ELF if mage => Some("30332-08.html"),
                            ELF => Some("30332-07.html"),
                            _ => None,
                        }
                        .map(str::to_string)
                    }
                    2 => Some("30332-10.html".to_string()),
                    3 => Some("30332-11.html".to_string()),
                    _ => None,
                },
                GOSTA => match cond {
                    3 => Some("30916-01.html".to_string()),
                    4 => Some("30916-04.html".to_string()),
                    _ => None,
                },
                ELI => (cond == 4).then(|| "33858-01.html".to_string()),
                _ => None,
            };
            if let Some(page) = page {
                html = page;
            }
        }
        Some(html)
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && ctx.has_qs() && ctx.is_cond(4) {
            ctx.send_screen_message_npc_string(
                ALLIGATOR_ISLAND_IS_A_GOOD_HUNTING_ZONE,
                TOP_CENTER,
                6000,
            );
        }
    }
}
