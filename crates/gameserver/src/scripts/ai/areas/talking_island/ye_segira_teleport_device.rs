//! Ye Sagira teleport devices — port of
//! `dist/game/data/scripts/ai/areas/TalkingIsland/YeSegiraTeleportDevice/`:
//! the devices between the village, the observatory, the ruins' exits and
//! the five exploration areas. A new non-Ertheia character is flagged
//! (`TI_YESEGIRA_MOVIE`) at creation; their first trip to the observatory
//! plays the ruins' movie.
//!
//! The trip to area 5 also sends [`crate::scripts::quests::q10365_for_the_searchdog_king`] a
//! `TELEPORT_TO_NEXT_STAGE` event in Java, which that quest does not handle;
//! it is left out.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const TELEPORT_DEVICES: [i32; 14] = [
    33180, 33181, 33182, 33183, 33185, 33186, 33187, 33188, 33189, 33190, 33191, 33205, 33192,
    33197,
];

const LOCATIONS: [(&str, (i32, i32, i32)); 10] = [
    ("village", (-114_413, 252_159, -1592)),
    ("village2", (-112_529, 256_741, -1456)),
    ("observatory", (-114_675, 230_171, -1648)),
    ("easten_exit", (-109_294, 237_397, -2928)),
    ("western_exit", (-122_189, 241_009, -2328)),
    ("1_exploration_zone", (-115_005, 237_383, -3088)),
    ("2_exploration_zone", (-118_350, 233_992, -2904)),
    ("3_exploration_zone", (-116_303, 239_062, -2736)),
    ("4_exploration_zone", (-112_382, 238_710, -2904)),
    ("5_exploration_zone", (-110_980, 233_774, -3200)),
];

const MOVIE_VAR: &str = "TI_YESEGIRA_MOVIE";
/// `Movie.SI_ILLUSION_03_QUE`.
const SI_ILLUSION_03_QUE: i32 = 103;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;

/// `onPlayerCreate` (`ON_PLAYER_CREATE`, global): the variables a new
/// character of `race` starts with.
#[must_use]
pub fn on_player_create(race: i32) -> Vec<(String, String)> {
    if race == ERTHEIA {
        Vec::new()
    } else {
        vec![(MOVIE_VAR.to_string(), "true".to_string())]
    }
}

pub struct YeSegiraTeleportDevice;

impl QuestScript for YeSegiraTeleportDevice {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "YeSegiraTeleportDevice"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland/YeSegiraTeleportDevice"
    }
    fn start_npcs(&self) -> &[i32] {
        &TELEPORT_DEVICES
    }
    fn talk_npcs(&self) -> &[i32] {
        &TELEPORT_DEVICES
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &TELEPORT_DEVICES
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let &(_, (x, y, z)) = LOCATIONS.iter().find(|(name, _)| *name == event)?;
        ctx.teleport_scattered(x, y, z);
        if event == "observatory" && ctx.player_var(MOVIE_VAR).as_deref() == Some("true") {
            let player = ctx.player;
            ctx.play_movie(player, SI_ILLUSION_03_QUE);
            ctx.unset_player_var(MOVIE_VAR);
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }
}
