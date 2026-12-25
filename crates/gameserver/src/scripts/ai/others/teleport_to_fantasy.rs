//! TeleportToFantasy — port of `ai/others/TeleportToFantasy`. The town
//! gatekeepers send a player to Fantasy Isle and remember which of them it
//! was; Paddies sends them back to that gatekeeper, or to Rune when the
//! player arrived some other way.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const PADDIES: i32 = 32378;
const RUNE_TELEPORTER: i32 = 31320;

const ISLE_LOCATIONS: [(i32, i32, i32); 4] = [
    (-58752, -56898, -2032),
    (-59716, -57868, -2032),
    (-60691, -56893, -2032),
    (-59720, -55921, -2032),
];

/// `TELEPORTER_LOCATIONS`: each gatekeeper and where Paddies returns to.
const TELEPORTERS: [(i32, (i32, i32, i32)); 11] = [
    (30320, (-80826, 149775, -3043)), // Richlin
    (30256, (-12672, 122776, -3116)), // Bella
    (30059, (15670, 142983, -2705)),  // Trisha
    (30080, (83400, 147943, -3404)),  // Clarissa
    (30899, (111409, 219364, -3545)), // Flauen
    (30177, (82956, 53162, -1495)),   // Valentina
    (30848, (146331, 25762, -2018)),  // Elisa
    (30233, (116819, 76994, -2714)),  // Esmeralda
    (31320, (43835, -47749, -792)),   // Ilyana
    (31275, (147930, -55281, -2728)), // Tatiana
    (31964, (87386, -143246, -1293)), // Bilia
];
const NPCS: [i32; 12] = [
    PADDIES, 30320, 30256, 30059, 30080, 30899, 30177, 30848, 30233, 31320, 31275, 31964,
];

const FANTASY_RETURN: &str = "FANTASY_RETURN";
const CHAT_GENERAL: i32 = 0;
const IF_YOUR_MEANS_OF_ARRIVAL_WAS_A_BIT_UNCONVENTIONAL: i32 = 1600019;

fn teleporter_location(npc_id: i32) -> Option<(i32, i32, i32)> {
    TELEPORTERS
        .iter()
        .find(|(id, _)| *id == npc_id)
        .map(|(_, loc)| *loc)
}

pub struct TeleportToFantasy;

impl QuestScript for TeleportToFantasy {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TeleportToFantasy"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/TeleportToFantasy"
    }
    fn start_npcs(&self) -> &[i32] {
        &NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !event.eq_ignore_ascii_case("TELEPORT") {
            return None;
        }
        if ctx.npc_id == PADDIES {
            let return_id = ctx.player_var_int(FANTASY_RETURN, -1);
            match teleporter_location(return_id).filter(|_| return_id > 30000) {
                Some((x, y, z)) => {
                    ctx.teleport_to(x, y, z);
                    ctx.unset_player_var(FANTASY_RETURN);
                }
                None => {
                    let npc = ctx.npc;
                    ctx.npc_say_typed(
                        npc,
                        CHAT_GENERAL,
                        IF_YOUR_MEANS_OF_ARRIVAL_WAS_A_BIT_UNCONVENTIONAL,
                    );
                    let (x, y, z) = teleporter_location(RUNE_TELEPORTER).unwrap();
                    ctx.teleport_to(x, y, z);
                }
            }
        } else {
            let (x, y, z) = ISLE_LOCATIONS[ctx.roll(ISLE_LOCATIONS.len() as i32) as usize];
            ctx.teleport_to(x, y, z);
            ctx.set_player_var_int(FANTASY_RETURN, ctx.npc_id);
        }
        None
    }
}
