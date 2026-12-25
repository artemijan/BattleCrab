//! Fallen Angel - Request of Dusk (143) — port of
//! `dist/game/data/scripts/quests/Q00143_FallenAngelRequestOfDusk/`: a sealed
//! prophecy carried from Natools to Tobias and Casian, and the angel met at
//! the weathered rock. F237: see 142, the other request, for how Natools
//! offers them. The angel is remembered by the rock, not by the server.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const TOBIAS: i32 = 30297;
const CASIAN: i32 = 30612;
const NATOOLS: i32 = 30894;
const ROCK: i32 = 32368;
const ANGEL: i32 = 32369;
const SEALED_PROPHECY_PATH_OF_THE_GOD: i32 = 10354;
const PROPHECY_PATH_OF_THE_GOD: i32 = 10355;
const EMPTY_SOUND_CRYSTAL: i32 = 10356;
const ANGEL_MEDICINE: i32 = 10357;
const ANGELS_MESSAGE: i32 = 10358;
const MAX_REWARD_LEVEL: i32 = 43;

pub struct Q00143FallenAngelRequestOfDusk;

impl QuestScript for Q00143FallenAngelRequestOfDusk {
    fn id(&self) -> i32 {
        143
    }

    fn name(&self) -> &'static str {
        "Q00143_FallenAngelRequestOfDusk"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00143_FallenAngelRequestOfDusk"
    }

    fn start_npcs(&self) -> &[i32] {
        &[NATOOLS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[NATOOLS, TOBIAS, CASIAN, ROCK, ANGEL]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            SEALED_PROPHECY_PATH_OF_THE_GOD,
            PROPHECY_PATH_OF_THE_GOD,
            EMPTY_SOUND_CRYSTAL,
            ANGEL_MEDICINE,
            ANGELS_MESSAGE,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!ctx.other_quest_completed("Q00141_ShadowFoxPart3")
            || ctx.has_other_quest_state("Q00142_FallenAngelRequestOfDawn"))
        .then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30297-04.html" | "30612-05.html" | "30612-06.html" | "30612-07.html"
            | "30612-08.html" | "32369-04.html" | "32369-05.html" | "32369-07.html"
            | "32369-08.html" | "32369-09.html" | "32369-10.html" => {}
            "30894-02.html" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30894-03.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.give_items(SEALED_PROPHECY_PATH_OF_THE_GOD, 1);
            }
            "30297-03.html" if ctx.is_cond(2) => {
                ctx.take_items(SEALED_PROPHECY_PATH_OF_THE_GOD, -1);
                ctx.set_var("talk", "1");
            }
            "30297-05.html" if ctx.is_cond(2) => {
                ctx.unset("talk");
                ctx.set_cond(3, true);
                ctx.give_items(PROPHECY_PATH_OF_THE_GOD, 1);
                ctx.give_items(EMPTY_SOUND_CRYSTAL, 1);
            }
            "30612-03.html" if ctx.is_cond(3) => {
                ctx.take_items(PROPHECY_PATH_OF_THE_GOD, -1);
                ctx.set_var("talk", "1");
            }
            "30612-09.html" if ctx.is_cond(3) => {
                ctx.unset("talk");
                ctx.set_cond(4, true);
                ctx.give_items(ANGEL_MEDICINE, 1);
            }
            "32368-04.html" if ctx.is_cond(4) => {
                if ctx.summoned_npc_count() > 0 {
                    return Some("32368-03.html".to_string());
                }
                let (x, y, z, _) = ctx.npc_location(ctx.npc)?;
                if let Some(angel) =
                    ctx.add_spawn(ANGEL, (x + 100, y + 100, z, 0), false, 120_000, 0)
                {
                    let rock = ctx.npc;
                    ctx.set_npc_summoner(angel, rock);
                }
            }
            "32369-03.html" if ctx.is_cond(4) => {
                ctx.take_items(ANGEL_MEDICINE, -1);
                ctx.set_var("talk", "1");
            }
            "32369-06.html" if ctx.is_cond(4) => {
                ctx.set_var("talk", "2");
            }
            "32369-11.html" if ctx.is_cond(4) && ctx.get_int("talk") == 2 => {
                ctx.unset("talk");
                ctx.take_items(EMPTY_SOUND_CRYSTAL, -1);
                ctx.give_items(ANGELS_MESSAGE, 1);
                ctx.set_cond(5, true);
                ctx.delete_npc();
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
            (TOBIAS, 1) if ctx.is_started() => "30297-01.html",
            (TOBIAS, 2) if ctx.is_started() => {
                if ctx.get_int("talk") > 0 {
                    "30297-04.html"
                } else {
                    "30297-02.html"
                }
            }
            (TOBIAS, 5) if ctx.is_started() => {
                ctx.give_adena(89_046, true);
                if ctx.player_level() <= MAX_REWARD_LEVEL {
                    ctx.add_exp_and_sp(223_036, 13_901);
                }
                ctx.exit_quest(false, true);
                "30297-07.html"
            }
            (TOBIAS, _) if ctx.is_started() => "30297-06.html",
            (CASIAN, 1) if ctx.is_started() => "30612-01.html",
            (CASIAN, 2) if ctx.is_started() => "30612-01.html",
            (CASIAN, 3) if ctx.is_started() => {
                if ctx.get_int("talk") > 0 {
                    "30612-04.html"
                } else {
                    "30612-02.html"
                }
            }
            (CASIAN, _) if ctx.is_started() => "30612-10.html",
            (ROCK, 4) if ctx.is_started() => "32368-02.html",
            (ROCK, 5) if ctx.is_started() => "32368-05.html",
            (ROCK, _) if ctx.is_started() => "32368-01.html",
            (ANGEL, 4) if ctx.is_started() => match ctx.get_int("talk") {
                1 => "32369-04.html",
                2 => "32369-07.html",
                _ => "32369-02.html",
            },
            (ANGEL, 1..=3) if ctx.is_started() => "32369-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
