//! Seven Signs, One Who Seeks the Power of the Seal (10296) — port of
//! `dist/game/data/scripts/quests/Q10296_SevenSignsOneWhoSeeksThePowerOfTheSeal/`:
//! after 10295, from 81, Eris sends the player to Etis van Etina
//! ([`crate::scripts::instances::ssq_monastery_of_silence`]); with Etis dead, Elcadia, Hardin
//! and Franz close the story.
//!
//! F176 on the start button. F210: the fight's timers were buttons too, so
//! the player could go to Etis without the movie; the way out worked with
//! Etis alive; the quest went back to cond 2 whenever the fight began; and a
//! player refused by Eris was shown nothing. Round 9: Elcadia's, Hardin's and
//! Franz's step buttons (Franz's pays) work only at their own NPC.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::ssq_library_of_sages::both_to;
use crate::scripts::instances::ssq_monastery_of_silence::{
    ELCADIA as ELCADIA_INSTANCE, ERIS, monastery_of,
};

pub const QUEST_NAME: &str = "Q10296_SevenSignsOneWhoSeeksThePowerOfTheSeal";

const ETIS_VAN_ETINA: i32 = 18949;
const ELCADIA: i32 = 32784;
const HARDIN: i32 = 30832;
const WOOD: i32 = 32593;
const FRANZ: i32 = 32597;
const UNKNOWN_LOC: (i32, i32, i32) = (76707, -241022, -10832);
const CERTIFICATE_OF_DAWN: i32 = 17265;
const MIN_LEVEL: i32 = 81;
/// `Movie.SSQ2_BOSS_OPENING` and `SSQ2_BOSS_CLOSING`.
const BOSS_OPENING: i32 = 29;
const BOSS_CLOSING: i32 = 30;
/// Java's name: it is Etis who has been killed.
const ETIS_KILLED: &str = "erisKilled";

const TO_UNKNOWN: &str = "teleport_to_unknown";
const SPAWN_ETIS: &str = "spawn_etis";
const RESPAWN_ELCADIA: &str = "respawn_elcadia";

pub struct Q10296SevenSignsPowerOfTheSeal;

impl QuestScript for Q10296SevenSignsPowerOfTheSeal {
    fn id(&self) -> i32 {
        10296
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10296_SevenSignsOneWhoSeeksThePowerOfTheSeal"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ERIS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ERIS, ELCADIA_INSTANCE, ELCADIA, HARDIN, WOOD, FRANZ]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ETIS_VAN_ETINA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10295_seven_signs_solinas_tomb::QUEST_NAME,
            ))
        .then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = ctx.cond();
        match event {
            "32792-02.htm" | "32784-02.html" | "30832-02.html" | "32597-02.html" => {}
            "32792-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "start_video_1" => {
                if matches!(cond, 1 | 2) && ctx.npc_id == ERIS && monastery_of(ctx).is_some() {
                    let player = ctx.player;
                    ctx.play_movie(player, BOSS_OPENING);
                    ctx.start_quest_timer_on(TO_UNKNOWN, 60_000, 0);
                }
                return None;
            }
            "exit_instance" => {
                let world = monastery_of(ctx)?;
                if ctx.get_int(ETIS_KILLED) == 1 && ctx.npc_id == ELCADIA_INSTANCE {
                    if cond == 2 {
                        ctx.set_cond(3, true);
                    }
                    ctx.destroy_instance(world);
                }
                return None;
            }
            "32784-03.html" if cond == 3 && ctx.npc_id == ELCADIA => ctx.set_cond(4, true),
            "30832-03.html" if cond == 4 && ctx.npc_id == HARDIN => ctx.set_cond(5, true),
            "32597-03.html" if cond == 5 && ctx.npc_id == FRANZ => {
                ctx.unset(ETIS_KILLED);
                ctx.reward_items(CERTIFICATE_OF_DAWN, 1);
                ctx.add_exp_and_sp(70_000_000, 16_800);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        let Some(world) = monastery_of(ctx) else {
            return;
        };
        let (x, y, z) = UNKNOWN_LOC;
        match name {
            TO_UNKNOWN => {
                if let Some(etis) = ctx.instance_npc(world, ETIS_VAN_ETINA) {
                    ctx.delete_npc_of(etis);
                }
                both_to(ctx, world, ELCADIA_INSTANCE, UNKNOWN_LOC);
                if ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                }
                ctx.start_quest_timer_on(SPAWN_ETIS, 10_000, 0);
            }
            SPAWN_ETIS if ctx.instance_npc(world, ETIS_VAN_ETINA).is_none() => {
                ctx.add_spawn(ETIS_VAN_ETINA, (x, y, z, 0), false, 0, world);
            }
            RESPAWN_ELCADIA if ctx.instance_npc(world, ELCADIA_INSTANCE).is_none() => {
                ctx.add_spawn(ELCADIA_INSTANCE, (x, y, z, 0), false, 0, world);
            }
            _ => {}
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (ERIS, _) if ctx.is_created() => "32792-01.htm",
            (ERIS, 1 | 2) => "32792-04.html",
            (ELCADIA_INSTANCE, 1..) if ctx.get_int(ETIS_KILLED) == 1 => "32787-01.html",
            (ELCADIA, 3) => "32784-01.html",
            (ELCADIA, 4) => "32784-04.html",
            (HARDIN, 4) => "30832-01.html",
            (HARDIN, 5) => "30832-04.html",
            (WOOD, 5) => "32593-01.html",
            (FRANZ, 5) => "32597-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_cond(2) {
            return;
        }
        let (player, world) = (ctx.player, ctx.npc_instance());
        ctx.set_var(ETIS_KILLED, "1");
        ctx.delete_npc();
        if let Some(elcadia) = ctx.instance_npc(world, ELCADIA_INSTANCE) {
            ctx.delete_npc_of(elcadia);
        }
        ctx.start_quest_timer_on(RESPAWN_ELCADIA, 60_000, 0);
        ctx.play_movie(player, BOSS_CLOSING);
    }
}
