//! Monastery of Silence (instance template 151) — port of
//! `dist/game/data/scripts/instances/SSQMonasteryOfSilence/`: the Odd Globe
//! lets the player in with Elcadia, who follows, talks and helps in a fight.
//! Three quests pass through it: [`crate::scripts::quests::q10294_seven_signs_to_the_monastery`]
//! in the watchers' rooms, [`crate::scripts::quests::q10295_seven_signs_solinas_tomb`] in the
//! tomb and [`crate::scripts::quests::q10296_seven_signs_power_of_the_seal`] with Etis.
//!
//! F210: Eris and the four teleport devices answered no click, the script
//! taking over their first talk and saying nothing, so nobody could leave or
//! change rooms. A player who came back while Elcadia was away (after Etis
//! fell) never saw her again and could not finish 10296. And what a player
//! had done in the tomb did not fit a new one: with the four relics in hand
//! its walls stayed shut for good.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::ssq_library_of_sages::{
    FOLLOW, LINE_MS, both_to, bring_elcadia, world_of,
};
use crate::scripts::quests::q10295_seven_signs_solinas_tomb as q10295;

pub const ELCADIA: i32 = 32787;
pub const ERIS: i32 = 32792;
const RELIC_GUARDIAN: i32 = 32803;
const RELIC_WATCHER1: i32 = 32804;
const RELIC_WATCHER2: i32 = 32805;
const RELIC_WATCHER3: i32 = 32806;
const RELIC_WATCHER4: i32 = 32807;
const ODD_GLOBE: i32 = 32815;
const EAST_DEVICE: i32 = 32817;
const WEST_DEVICE: i32 = 32818;
const NORTH_DEVICE: i32 = 32819;
const SOUTH_DEVICE: i32 = 32820;
pub const TEMPLATE_ID: i32 = 151;

/// `AbnormalVisualEffect.INVINCIBILITY`.
const INVINCIBILITY: i16 = 33;
/// Bless the Blood, Recharge and Greater Battle Heal of Elcadia.
const BUFFS: [i32; 3] = [6725, 6728, 6730];

const CENTRAL_ROOM: (i32, i32, i32) = (85794, -249788, -8320);
const SOUTH_ROOM: (i32, i32, i32) = (85798, -246566, -8320);
const WEST_ROOM: (i32, i32, i32) = (82531, -249405, -8320);
const EAST_ROOM: (i32, i32, i32) = (88665, -249784, -8320);
const NORTH_ROOM: (i32, i32, i32) = (85792, -252336, -8320);
const BACK: (i32, i32, i32) = (120710, -86971, -3392);

/// `Movie.SSQ2_HOLY_BURIAL_GROUND_OPENING`.
const BURIAL_GROUND_OPENING: i32 = 24;

/// Lines for a player who has not heard of Solina's tomb yet.
const BOOK_LINES: [i32; 3] = [
    1029452, // It seems that you cannot remember to the room of the watcher who found the book.
    1029450, // We must search high and low in every room for the reading desk that contains the book we seek.
    1029451, // Remember the content of the books that you found. You can't take them out with you.
];
/// To remove the barrier, you must find the relics that fit the barrier and
/// activate the device.
const RELIC_LINE: i32 = 1029552;
/// The guardian of the seal doesn't seem to get injured at all until the
/// barrier is destroyed.
const FIGHT_LINE: i32 = 1029550;

pub struct SsqMonasteryOfSilence;

/// The player's monastery, if they are in one.
pub fn monastery_of(ctx: &QuestCtx) -> Option<i32> {
    world_of(ctx, TEMPLATE_ID)
}

/// The barrier of one of the tomb's guardians.
pub fn set_barrier(ctx: &mut QuestCtx, guardian: i32, on: bool) {
    ctx.npc_set_abnormal_visual(guardian, INVINCIBILITY, on);
    ctx.npc_set_invul(guardian, on);
}

impl QuestScript for SsqMonasteryOfSilence {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "SSQMonasteryOfSilence"
    }
    fn html_dir(&self) -> &'static str {
        "instances/SSQMonasteryOfSilence"
    }
    fn start_npcs(&self) -> &[i32] {
        &[
            ODD_GLOBE,
            EAST_DEVICE,
            WEST_DEVICE,
            NORTH_DEVICE,
            SOUTH_DEVICE,
            ERIS,
        ]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            ODD_GLOBE,
            ERIS,
            RELIC_GUARDIAN,
            RELIC_WATCHER1,
            RELIC_WATCHER2,
            RELIC_WATCHER3,
            RELIC_WATCHER4,
            EAST_DEVICE,
            WEST_DEVICE,
            NORTH_DEVICE,
            SOUTH_DEVICE,
        ]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[EAST_DEVICE, WEST_DEVICE, NORTH_DEVICE, SOUTH_DEVICE, ERIS]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let world = monastery_of(ctx)?;
        let loc = match event {
            "TELE2" => {
                let (npc, player) = (ctx.npc, ctx.player);
                ctx.add_timer("START_MOVIE", 2_000, npc, player);
                CENTRAL_ROOM
            }
            "CENTER" => CENTRAL_ROOM,
            "EAST" => EAST_ROOM,
            "WEST" => WEST_ROOM,
            "NORTH" => NORTH_ROOM,
            "SOUTH" => SOUTH_ROOM,
            "BACK" => BACK,
            "EXIT" => {
                ctx.finish_instance(world, 0);
                return None;
            }
            _ => return None,
        };
        both_to(ctx, world, ELCADIA, loc);
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if monastery_of(ctx) != Some(ctx.npc_instance()) {
            return;
        }
        let player = ctx.player;
        if event == "START_MOVIE" {
            ctx.play_movie(player, BURIAL_GROUND_OPENING);
            return;
        }
        let elcadia = ctx.npc;
        ctx.npc_set_running(elcadia);
        ctx.npc_start_follow(elcadia, player);
        if ctx.has_attack_stance() {
            ctx.npc_say(FIGHT_LINE);
            let buff = ctx.roll(BUFFS.len() as i32) as usize;
            ctx.npc_trigger_cast_on_player(BUFFS[buff], 1);
        } else if !ctx.has_other_quest_state(q10295::QUEST_NAME) {
            let line = ctx.roll(BOOK_LINES.len() as i32) as usize;
            ctx.npc_say(BOOK_LINES[line]);
        } else if ctx.other_quest_cond(q10295::QUEST_NAME) < 2
            && !ctx.other_quest_completed(q10295::QUEST_NAME)
        {
            ctx.npc_say(RELIC_LINE);
        }
        ctx.add_timer(FOLLOW, LINE_MS, elcadia, player);
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == ODD_GLOBE {
            ctx.enter_instance(TEMPLATE_ID);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        bring_elcadia(ctx, instance_id, ELCADIA);
        if !first_enter {
            return;
        }
        for relic in &q10295::RELICS {
            if let Some(guardian) = ctx.instance_npc(instance_id, relic.guardian) {
                set_barrier(ctx, guardian, true);
            }
        }
        ctx.with_other_quest(q10295::QUEST_NAME, q10295::enter_new_tomb);
    }
}
