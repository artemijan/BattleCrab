//! Temple Champion - 2 (138) — port of
//! `dist/game/data/scripts/quests/Q00138_TempleChampionPart2/`: Sylvain's
//! manifesto goes round Pupina, Angus (ten Relics of the Dark Elf Trainee)
//! and Sla.
//!
//! F170: Sylvain's reward button pays at any step; here only at cond 7.
//! Round 22: every page answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00138_TempleChampionPart2";

// NPCs
const SYLVAIN: i32 = 30070;
const PUPINA: i32 = 30118;
const ANGUS: i32 = 30474;
const SLA: i32 = 30666;
const MOBS: [i32; 4] = [
    20176, // Wyrm
    20550, // Guardian Basilisk
    20551, // Road Scavenger
    20552, // Fettered Soul
];
// Items
const TEMPLE_MANIFESTO: i32 = 10341;
const RELICS_OF_THE_DARK_ELF_TRAINEE: i32 = 10342;
const ANGUS_RECOMMENDATION: i32 = 10343;
const PUPINAS_RECOMMENDATION: i32 = 10344;

const MIN_LEVEL: i32 = 36;
const MAX_LEVEL: i32 = 42;

pub struct Q00138TempleChampionPart2;

impl QuestScript for Q00138TempleChampionPart2 {
    fn id(&self) -> i32 {
        138
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00138_TempleChampionPart2"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SYLVAIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SYLVAIN, PUPINA, ANGUS, SLA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[
            TEMPLE_MANIFESTO,
            RELICS_OF_THE_DARK_ELF_TRAINEE,
            ANGUS_RECOMMENDATION,
            PUPINAS_RECOMMENDATION,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some("30070-10.htm".to_string());
        }
        if !ctx
            .other_quest_completed(crate::scripts::quests::q00137_temple_champion_part1::QUEST_NAME)
        {
            return Some("30070-11.htm".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        match event {
            "30070-02.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(TEMPLE_MANIFESTO, 1);
                }
            }
            "30070-05.html" if ctx.is_cond(7) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_adena(84593, true);
                if ctx.player_level() < MAX_LEVEL {
                    ctx.add_exp_and_sp(187062, 20);
                }
                ctx.exit_quest(false, true);
            }
            "30070-05.html" => return None,
            "30070-03.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "30118-06.html" if ctx.is_cond(2) => ctx.set_cond(3, true),
            "30118-09.html" if ctx.is_cond(5) => {
                ctx.set_cond(6, true);
                ctx.give_items(PUPINAS_RECOMMENDATION, 1);
            }
            "30474-02.html" if ctx.is_cond(3) => ctx.set_cond(4, true),
            "30666-02.html" if ctx.quest_items_count(PUPINAS_RECOMMENDATION) > 0 => {
                ctx.set_memo_state(1);
                ctx.take_items(PUPINAS_RECOMMENDATION, -1);
            }
            "30666-03.html" if ctx.quest_items_count(TEMPLE_MANIFESTO) > 0 => {
                ctx.set_memo_state(2);
                ctx.take_items(TEMPLE_MANIFESTO, -1);
            }
            "30666-08.html" if ctx.is_cond(6) => {
                ctx.set_cond(7, true);
                ctx.set_memo_state(0);
            }
            _ => {}
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs()
            || !ctx.is_cond(4)
            || ctx.quest_items_count(RELICS_OF_THE_DARK_ELF_TRAINEE) >= 10
        {
            return;
        }
        ctx.give_items(RELICS_OF_THE_DARK_ELF_TRAINEE, 1);
        if ctx.quest_items_count(RELICS_OF_THE_DARK_ELF_TRAINEE) >= 10 {
            ctx.play_sound(quest_sounds::MIDDLE);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let no_quest = ctx.no_quest_html();
        if ctx.is_created() {
            return Some(if ctx.npc_id == SYLVAIN {
                "30070-01.htm".to_string()
            } else {
                no_quest
            });
        }
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let cond = ctx.cond();
        let page = match ctx.npc_id {
            SYLVAIN => match cond {
                1 => "30070-02.htm",
                2..=6 => "30070-03.html",
                7 => "30070-04.html",
                _ => return Some(no_quest),
            },
            PUPINA => match cond {
                2 => "30118-01.html",
                3 | 4 => "30118-07.html",
                5 if ctx.quest_items_count(ANGUS_RECOMMENDATION) > 0 => {
                    ctx.take_items(ANGUS_RECOMMENDATION, -1);
                    "30118-08.html"
                }
                6 => "30118-10.html",
                _ => return Some(no_quest),
            },
            ANGUS => match cond {
                3 => "30474-01.html",
                4 if ctx.quest_items_count(RELICS_OF_THE_DARK_ELF_TRAINEE) >= 10 => {
                    ctx.take_items(RELICS_OF_THE_DARK_ELF_TRAINEE, -1);
                    ctx.give_items(ANGUS_RECOMMENDATION, 1);
                    ctx.set_cond(5, true);
                    "30474-04.html"
                }
                4 => "30474-03.html",
                5 => "30474-05.html",
                _ => return Some(no_quest),
            },
            SLA => match cond {
                6 => match ctx.memo_state() {
                    1 => "30666-02.html",
                    2 => "30666-03.html",
                    _ => "30666-01.html",
                },
                7 => "30666-09.html",
                _ => return Some(no_quest),
            },
            _ => return Some(no_quest),
        };
        Some(page.to_string())
    }
}
