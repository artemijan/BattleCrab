//! Building Up Strength (846) — port of
//! `dist/game/data/scripts/quests/Q00846_BuildingUpStrength/`: The Embryo's
//! captives of the Raiders' Crossroads set free for Dinford: two to six of
//! each of the five kinds, daily, from 101 after "Bloody Battle - Rescue the
//! Smiths", with the Kingdom's Royal Guards' trust; an amity token doubles the
//! pay. F176 on the start button. F237: the captives have no page in the
//! datapack, so nobody could free them: talking to one does it now; the count
//! was read under other names than it was written; and the boxes were the
//! Giant Trackers'. The weekly request (840) it reports to is an empty shell
//! in Java.

use crate::game_loop::quests::tables::{
    Cond::{FactionLevel, Finished, MinLevel},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::supply_missions::SupplyMissions;
use data::enums::Faction;
use network::server_packets::quest_sounds;

const DINFORD: i32 = 34236;
const CAPTIVE_MINER: i32 = 34247;
const CAPTIVE_SCOUT: i32 = 34249;
const CAPTIVE_CHEF: i32 = 34251;
const CAPTIVE_WIZARD: i32 = 34253;
const CAPTIVE_CITIZEN: i32 = 34255;
const MIN_LEVEL: i32 = 101;
/// The captives, and their lines in the quest window.
const CAPTIVES: [(i32, i32); 5] = [
    (CAPTIVE_MINER, 84605),
    (CAPTIVE_SCOUT, 84606),
    (CAPTIVE_CHEF, 84607),
    (CAPTIVE_WIZARD, 84608),
    (CAPTIVE_CITIZEN, 84609),
];
const FREED_MS: u64 = 180_000;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "roayl_quartermaster_q0846_02.htm"),
    (
        FactionLevel(Faction::KingdomRoyalGuards, 3),
        "roayl_quartermaster_q0846_02a.htm",
    ),
    (
        Finished("Q10845_BloodyBattleRescueTheSmiths"),
        "roayl_quartermaster_q0846_02.htm",
    ),
];

const MISSIONS: SupplyMissions = SupplyMissions {
    faction: Faction::KingdomRoyalGuards,
    pages: "roayl_quartermaster_q0846",
    offer: &["07", "07a"],
    choice: ["06", "08"],
    larger_from: &[7, 9],
    tool: None,
    boxes: [47175, 47176, 47177],
    drawn: false,
    exp: 7_262_301_690,
    sp: 17_429_400,
};

pub struct Q00846BuildingUpStrength;

impl QuestScript for Q00846BuildingUpStrength {
    fn id(&self) -> i32 {
        846
    }

    fn name(&self) -> &'static str {
        "Q00846_BuildingUpStrength"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00846_BuildingUpStrength"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DINFORD]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DINFORD]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[
            CAPTIVE_MINER,
            CAPTIVE_SCOUT,
            CAPTIVE_CHEF,
            CAPTIVE_WIZARD,
            CAPTIVE_CITIZEN,
        ]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[DINFORD]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        MISSIONS.on_event(ctx, event)
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(MISSIONS.on_talk(ctx))
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !(2..=4).contains(&ctx.cond()) {
            return Vec::new();
        }
        CAPTIVES
            .iter()
            .map(|&(captive, line)| (line, true, ctx.get_int(&captive.to_string())))
            .collect()
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        MISSIONS.on_menu_select(ctx, ask, reply);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let cond = ctx.cond();
        if !ctx.has_qs() || !(2..=4).contains(&cond) {
            return None;
        }
        let needed = (cond - 1) * 2;
        let captive = ctx.npc_id.to_string();
        let freed = ctx.get_int(&captive);
        if freed >= needed {
            return None;
        }
        ctx.set_var(&captive, (freed + 1).to_string());
        if CAPTIVES
            .iter()
            .all(|(id, _)| ctx.get_int(&id.to_string()) >= needed)
        {
            ctx.set_cond(cond + 3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        ctx.send_npc_log_list();
        let (npc, free_id) = (ctx.npc, ctx.npc_id + 1);
        let spot = ctx.npc_location(npc);
        let player = ctx.player;
        ctx.npc_do_die(npc, player);
        if let Some(spot) = spot {
            ctx.add_spawn(free_id, spot, false, FREED_MS, 0);
        }
        None
    }
}
