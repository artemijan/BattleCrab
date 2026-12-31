use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::util::lookup;

const RACE_MANAGER: i32 = 30995;
const RACE_TRACK_TELEPORT: (i32, i32, i32) = (12661, 181_687, -3540);
const MONSTER_RETURN: &str = "MONSTER_RETURN";
const DEFAULT_RETURN: i32 = 30059;

const TELEPORTER_LOCATIONS: &[(i32, (i32, i32, i32))] = &[
    (30320, (-80826, 149_775, -3043)),
    (30256, (-12672, 122_776, -3116)),
    (30059, (15670, 142_983, -2705)),
    (30080, (83400, 147_943, -3404)),
    (30899, (111_409, 219_364, -3545)),
    (30177, (82956, 53162, -1495)),
    (30848, (146_331, 25762, -2018)),
    (30233, (116_819, 76994, -2714)),
    (31320, (43835, -47749, -792)),
    (31275, (147_930, -55281, -2728)),
    (31964, (87386, -143_246, -1293)),
    (31210, (12882, 181_053, -3560)),
];

const TALK_NPCS: &[i32] = &[
    RACE_MANAGER,
    30320,
    30256,
    30059,
    30080,
    30899,
    30177,
    30848,
    30233,
    31320,
    31275,
    31964,
    31210,
];

pub struct TeleportToRaceTrack;

impl QuestScript for TeleportToRaceTrack {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TeleportToRaceTrack"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/TeleportToRaceTrack"
    }
    fn start_npcs(&self) -> &[i32] {
        TALK_NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        TALK_NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !event.eq_ignore_ascii_case("TELEPORT") {
            return None;
        }
        if ctx.npc_id == RACE_MANAGER {
            let return_id = ctx.player_var_int(MONSTER_RETURN, -1);
            if return_id > 30000 {
                let loc = lookup(TELEPORTER_LOCATIONS, return_id).unwrap_or_else(|| {
                    lookup(TELEPORTER_LOCATIONS, DEFAULT_RETURN)
                        .expect("Trisha is in TELEPORTER_LOCATIONS")
                });
                ctx.teleport_to(loc.0, loc.1, loc.2);
                ctx.unset_player_var(MONSTER_RETURN);
            } else if let Some(loc) = lookup(TELEPORTER_LOCATIONS, DEFAULT_RETURN) {
                ctx.teleport_to(loc.0, loc.1, loc.2);
            }
        } else {
            ctx.teleport_to(
                RACE_TRACK_TELEPORT.0,
                RACE_TRACK_TELEPORT.1,
                RACE_TRACK_TELEPORT.2,
            );
            ctx.set_player_var_int(MONSTER_RETURN, ctx.npc_id);
        }
        None
    }
}
