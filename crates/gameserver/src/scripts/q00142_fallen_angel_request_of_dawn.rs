//! Fallen Angel - Request of Dawn (142) — port of
//! `dist/game/data/scripts/quests/Q00142_FallenAngelRequestOfDawn/`: a
//! cryptogram carried from Natools to Raymond, his order to Casian, and the
//! fallen angel called up at the weathered rock. F237: Natools sent the player
//! to a script that is not in the datapack (`Q00998_FallenAngelSelect`), so
//! neither request could ever be taken: both are offered by him now once
//! "Shadow Fox - 3" is done, and one closes the other. The angel is remembered
//! by the rock, not by the server.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const RAYMOND: i32 = 30289;
const CASIAN: i32 = 30612;
const NATOOLS: i32 = 30894;
const ROCK: i32 = 32368;
const FALLEN_ANGEL: i32 = 27338;
const CRYPTOGRAM_OF_THE_ANGEL_SEARCH: i32 = 10351;
const PROPHECY_FRAGMENT: i32 = 10352;
const FALLEN_ANGEL_BLOOD: i32 = 10353;
const MAX_REWARD_LEVEL: i32 = 43;

/// The chance in a thousand of a fragment, by monster.
const MOBS: [(i32, i32); 10] = [
    (20079, 338),
    (20080, 363),
    (20081, 611),
    (20082, 371),
    (20084, 421),
    (20086, 371),
    (20087, 900),
    (20088, 1000),
    (20089, 431),
    (20090, 917),
];
pub struct Q00142FallenAngelRequestOfDawn;

impl QuestScript for Q00142FallenAngelRequestOfDawn {
    fn id(&self) -> i32 {
        142
    }

    fn name(&self) -> &'static str {
        "Q00142_FallenAngelRequestOfDawn"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00142_FallenAngelRequestOfDawn"
    }

    fn start_npcs(&self) -> &[i32] {
        &[NATOOLS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[NATOOLS, RAYMOND, CASIAN, ROCK]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            20079,
            20080,
            20081,
            20082,
            20084,
            20086,
            20087,
            20088,
            20089,
            20090,
            FALLEN_ANGEL,
        ]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            CRYPTOGRAM_OF_THE_ANGEL_SEARCH,
            PROPHECY_FRAGMENT,
            FALLEN_ANGEL_BLOOD,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!ctx.other_quest_completed("Q00141_ShadowFoxPart3")
            || ctx.has_other_quest_state("Q00143_FallenAngelRequestOfDusk"))
        .then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30289-03.html" | "30289-04.html" | "30612-03.html" | "30612-04.html"
            | "30612-06.html" | "30612-07.html" => {}
            "30894-02.html" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30894-03.html" if ctx.is_cond(1) => {
                ctx.give_items(CRYPTOGRAM_OF_THE_ANGEL_SEARCH, 1);
                ctx.set_cond(2, true);
            }
            "30289-05.html" if ctx.is_cond(2) => {
                ctx.unset("talk");
                ctx.set_cond(3, true);
            }
            "30612-05.html" if ctx.is_cond(3) => {
                ctx.set_var("talk", "2");
            }
            "30612-08.html" if ctx.is_cond(3) => {
                ctx.unset("talk");
                ctx.set_cond(4, true);
            }
            "32368-04.html" if ctx.is_cond(5) => {
                if ctx.summoned_npc_count() > 0 {
                    return Some("32368-03.html".to_string());
                }
                let (x, y, z, _) = ctx.npc_location(ctx.npc)?;
                if let Some(angel) =
                    ctx.add_spawn(FALLEN_ANGEL, (x + 100, y + 100, z, 0), false, 120_000, 0)
                {
                    let rock = ctx.npc;
                    ctx.set_npc_summoner(angel, rock);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == NATOOLS {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (NATOOLS, _) if ctx.is_created() => "30894-01.html",
            (NATOOLS, 1) if ctx.is_started() => "30894-01.html",
            (NATOOLS, _) if ctx.is_started() => "30894-04.html",
            (RAYMOND, 1) if ctx.is_started() => "30289-01.html",
            (RAYMOND, 2) if ctx.is_started() && ctx.get_int("talk") > 0 => "30289-03.html",
            (RAYMOND, 2) if ctx.is_started() => {
                ctx.take_items(CRYPTOGRAM_OF_THE_ANGEL_SEARCH, -1);
                ctx.set_var("talk", "1");
                "30289-02.html"
            }
            (RAYMOND, 6) if ctx.is_started() => {
                ctx.give_adena(92_676, true);
                if ctx.player_level() <= MAX_REWARD_LEVEL {
                    ctx.add_exp_and_sp(223_036, 13_091);
                }
                ctx.exit_quest(false, true);
                "30289-07.html"
            }
            (RAYMOND, _) if ctx.is_started() => "30289-06.html",
            (CASIAN, 1) if ctx.is_started() => "30612-01.html",
            (CASIAN, 2) if ctx.is_started() => "30612-01.html",
            (CASIAN, 3) if ctx.is_started() => match ctx.get_int("talk") {
                1 => "30612-03.html",
                2 => "30612-06.html",
                _ => {
                    ctx.set_var("talk", "1");
                    "30612-02.html"
                }
            },
            (CASIAN, _) if ctx.is_started() => "30612-09.html",
            (ROCK, 5) if ctx.is_started() => "32368-02.html",
            (ROCK, 6) if ctx.is_started() => "32368-05.html",
            (ROCK, _) if ctx.is_started() => "32368-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.npc_id == FALLEN_ANGEL {
            if ctx.has_qs() && ctx.is_cond(5) {
                ctx.give_items(FALLEN_ANGEL_BLOOD, 1);
                ctx.set_cond(6, true);
            }
            return;
        }
        let id = ctx.npc_id;
        let Some(&(_, chance)) = MOBS.iter().find(|(mob, _)| *mob == id) else {
            return;
        };
        if !ctx.retarget_random_party_member_on_cond(4) || ctx.roll(1000) >= chance {
            return;
        }
        ctx.give_items(PROPHECY_FRAGMENT, 1);
        if ctx.quest_items_count(PROPHECY_FRAGMENT) >= 30 {
            ctx.take_items(PROPHECY_FRAGMENT, -1);
            ctx.set_cond(5, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
