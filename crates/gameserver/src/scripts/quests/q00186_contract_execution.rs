//! Contract Execution (186) — port of
//! `dist/game/data/scripts/quests/Q00186_ContractExecution/`: after 184,
//! Lorain's certificate buys a metallograph research report for Nikola, a
//! Leto Lizardman accessory goes to Luka, and Luka pays.
//!
//! F176: Lorain's start button checks the level and the certificate but not
//! that 184 is done (185 gives the same certificate); the port checks what
//! her offer checks.
//! Round 22: every page answers at its own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00186_ContractExecution";

const MAESTRO_NIKOLA: i32 = 30621;
const RESEARCHER_LORAIN: i32 = 30673;
const BLUEPRINT_SELLER_LUKA: i32 = 31437;
// Items
const LORAINES_CERTIFICATE: i32 = 10362;
const METALLOGRAPH_RESEARCH_REPORT: i32 = 10366;
const LETO_LIZARDMAN_ACCESSORY: i32 = 10367;
// Monsters and their chance.
const MONSTERS: [(i32, i32); 6] = [
    (20577, 40),  // Leto Lizardman
    (20578, 44),  // Leto Lizardman Archer
    (20579, 46),  // Leto Lizardman Soldier
    (20580, 88),  // Leto Lizardman Warrior
    (20581, 50),  // Leto Lizardman Shaman
    (20582, 100), // Leto Lizardman Overlord
];
const MONSTER_IDS: [i32; 6] = [
    MONSTERS[0].0,
    MONSTERS[1].0,
    MONSTERS[2].0,
    MONSTERS[3].0,
    MONSTERS[4].0,
    MONSTERS[5].0,
];

const MIN_LEVEL: i32 = 41;
const MAX_LEVEL_FOR_EXP_SP: i32 = 47;

pub struct Q00186ContractExecution;

/// Lorain's offer: 184 done and her certificate held.
fn offered(ctx: &QuestCtx) -> bool {
    ctx.other_quest_completed(crate::scripts::quests::q00184_art_of_persuasion::QUEST_NAME)
        && ctx.quest_items_count(LORAINES_CERTIFICATE) > 0
}

impl QuestScript for Q00186ContractExecution {
    fn id(&self) -> i32 {
        186
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00186_ContractExecution"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RESEARCHER_LORAIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RESEARCHER_LORAIN, BLUEPRINT_SELLER_LUKA, MAESTRO_NIKOLA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTER_IDS
    }
    fn quest_items(&self) -> &[i32] {
        &[METALLOGRAPH_RESEARCH_REPORT, LETO_LIZARDMAN_ACCESSORY]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        let memo = ctx.memo_state();
        let accessory = ctx.quest_items_count(LETO_LIZARDMAN_ACCESSORY) > 0;
        match event {
            "30673-03.htm"
                if ctx.is_created() && offered(ctx) && ctx.player_level() >= MIN_LEVEL =>
            {
                ctx.start_quest();
                ctx.set_memo_state(1);
                ctx.give_items(METALLOGRAPH_RESEARCH_REPORT, 1);
                ctx.take_items(LORAINES_CERTIFICATE, -1);
            }
            "30621-02.html" if memo == 1 => {}
            "30621-03.html" if memo == 1 => {
                ctx.set_memo_state(2);
                ctx.set_cond(2, true);
            }
            "31437-03.html" if memo == 2 && accessory => {}
            "31437-04.html" if memo == 2 && accessory => ctx.set_memo_state(3),
            "31437-06.html" if memo == 3 => {
                ctx.give_adena(105_083, true);
                if ctx.player_level() < MAX_LEVEL_FOR_EXP_SP {
                    ctx.add_exp_and_sp(285_935, 18711);
                }
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || ctx.memo_state() != 2 {
            return;
        }
        let range = ctx.world.cfg.character.alt_party_range;
        let chance = MONSTERS
            .iter()
            .find(|(id, _)| *id == ctx.npc_id)
            .map_or(0, |m| m.1);
        if ctx.check_if_in_range(ctx.player, range, false)
            && ctx.roll(100) < chance
            && ctx.quest_items_count(LETO_LIZARDMAN_ACCESSORY) == 0
        {
            ctx.give_items(LETO_LIZARDMAN_ACCESSORY, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let memo = ctx.memo_state();
        let page = if ctx.is_created() {
            (ctx.npc_id == RESEARCHER_LORAIN && offered(ctx)).then(|| {
                if ctx.player_level() >= MIN_LEVEL {
                    "30673-01.htm"
                } else {
                    "30673-02.htm"
                }
            })
        } else if ctx.is_started() {
            match ctx.npc_id {
                RESEARCHER_LORAIN => (memo >= 1).then_some("30673-04.html"),
                MAESTRO_NIKOLA => match memo {
                    1 => Some("30621-01.html"),
                    2 => Some("30621-04.html"),
                    _ => None,
                },
                _ => match memo {
                    2 if ctx.quest_items_count(LETO_LIZARDMAN_ACCESSORY) > 0 => {
                        Some("31437-02.html")
                    }
                    2 => Some("31437-01.html"),
                    3 => Some("31437-05.html"),
                    _ => None,
                },
            }
        } else if ctx.npc_id == RESEARCHER_LORAIN {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
