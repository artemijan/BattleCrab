//! `DelusionTeleport` — port of `ai/others/DelusionTeleport`. The Pathfinder
//! Workers outside the towns send a player into the Chamber of Delusion hall,
//! remembering which town (the worker's `Level` parameter) they came from;
//! the seal guardians inside send them back there. No spawn in this dist
//! sets `Level`, so in Java as here every return is to Rune.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const PATHFINDER_WORKER: i32 = 32484;
const NPCS: [i32; 7] = [
    PATHFINDER_WORKER,
    32658, // Guardian of Eastern Seal
    32659, // Guardian of Western Seal
    32660, // Guardian of Southern Seal
    32661, // Guardian of Northern Seal
    32662, // Guardian of Great Seal
    32663, // Guardian of Tower of Seal
];

const HALL_LOCATIONS: [(i32, i32, i32); 2] =
    [(-114_597, -152_501, -6750), (-114_589, -154_162, -6750)];

/// `PlayerVariables.DELUSION_RETURN`.
const DELUSION_RETURN: &str = "DELUSION_RETURN";

/// `RETURN_LOCATIONS`: 0 is an unknown origin, sent to Rune.
fn return_location(town: i32) -> Option<(i32, i32, i32)> {
    Some(match town {
        0 => (43835, -47749, -792),
        20 => (-14023, 123_677, -3112),  // Gludio
        30 => (18101, 145_936, -3088),   // Dion
        40 => (80905, 56361, -1552),     // Heine
        50 => (108_469, 221_690, -3592), // Oren
        60 => (85991, -142_234, -1336),  // Schuttgart
        70 => (42772, -48062, -792),     // Rune
        _ => return None,
    })
}

pub struct DelusionTeleport;

impl QuestScript for DelusionTeleport {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DelusionTeleport"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/DelusionTeleport"
    }
    fn start_npcs(&self) -> &[i32] {
        &NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        &NPCS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == PATHFINDER_WORKER {
            let level = ctx.npc_param_int(ctx.npc, "Level", -1);
            let town = if return_location(level).is_some() {
                level
            } else {
                0
            };
            ctx.set_player_var_int(DELUSION_RETURN, town);
            let (x, y, z) = HALL_LOCATIONS[ctx.roll(HALL_LOCATIONS.len() as i32) as usize];
            ctx.teleport_to(x, y, z);
        } else {
            let town = ctx.player_var_int(DELUSION_RETURN, 0);
            // Java's `RETURN_LOCATIONS.get(townId)` on a stored id it never
            // wrote would be null; only ids from the map are ever stored.
            let (x, y, z) = return_location(town).unwrap_or((43835, -47749, -792));
            ctx.teleport_scattered(x, y, z);
            ctx.unset_player_var(DELUSION_RETURN);
        }
        None
    }
}
