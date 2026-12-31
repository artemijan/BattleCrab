//! Library of Sages (instance template 156) — port of
//! `dist/game/data/scripts/instances/SSQLibraryOfSages/`: Sophia at Rune
//! lets the player in with Elcadia, who follows and talks
//! ([`crate::scripts::quests::q10293_seven_signs_forbidden_book`]).
//!
//! F210: neither the Sophia inside, nor Elcadia, nor the piles of books
//! answered a click, the script taking over their first talk and saying
//! nothing; and each time the player came back there was one Elcadia more.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;

const SOPHIA1: i32 = 32596;
const SOPHIA2: i32 = 32861;
const SOPHIA3: i32 = 32863;
const PILE_OF_BOOKS1: i32 = 32809;
const PILE_OF_BOOKS2: i32 = 32810;
const PILE_OF_BOOKS3: i32 = 32811;
const PILE_OF_BOOKS4: i32 = 32812;
const PILE_OF_BOOKS5: i32 = 32813;
const ELCADIA: i32 = 32785;
const TEMPLATE_ID: i32 = 156;
const ENTER_LOC: (i32, i32, i32) = (37063, -49813, -1128);
const LIBRARY_LOC: (i32, i32, i32) = (37355, -50065, -1127);
const FIRST_LINE_MS: u64 = 3_000;
pub const LINE_MS: u64 = 10_000;
pub const FOLLOW: &str = "FOLLOW";
const ELCADIA_LINES: [i32; 4] = [
    1_029_351, // I must ask Librarian Sophia about the book.
    1_029_352, // This library... It's huge but there aren't many useful books, right?
    1_029_353, // An underground library... I hate damp and smelly places...
    1_029_354, // The book that we seek is certainly here. Search inch by inch.
];

const FIRST_TALK_NPCS: &[i32] = &[
    SOPHIA2,
    ELCADIA,
    PILE_OF_BOOKS1,
    PILE_OF_BOOKS2,
    PILE_OF_BOOKS3,
    PILE_OF_BOOKS4,
    PILE_OF_BOOKS5,
];

pub struct SsqLibraryOfSages;

/// `player.getInstanceWorld()` when it is of `template_id`.
#[must_use]
pub fn world_of(ctx: &QuestCtx, template_id: i32) -> Option<i32> {
    let world = ctx.player_instance();
    (world != 0 && ctx.instance_template(world) == template_id).then_some(world)
}

/// Elcadia next to the player who has just come in, and after them from now
/// on ([`FOLLOW`]).
pub fn bring_elcadia(ctx: &mut QuestCtx, world: i32, elcadia_id: i32) {
    let player = ctx.player;
    let Some((x, y, z, heading)) = ctx.npc_location(player) else {
        return;
    };
    let elcadia = match ctx.instance_npc(world, elcadia_id) {
        Some(elcadia) => {
            ctx.npc_teleport(elcadia, (x, y, z));
            Some(elcadia)
        }
        None => ctx.add_spawn(elcadia_id, (x, y, z, heading), false, 0, world),
    };
    if let Some(elcadia) = elcadia {
        ctx.add_timer(FOLLOW, FIRST_LINE_MS, elcadia, player);
    }
}

/// The player to `loc`, and Elcadia, if she is there, with them.
pub fn both_to(ctx: &mut QuestCtx, world: i32, elcadia_id: i32, loc: (i32, i32, i32)) {
    ctx.teleport_to(loc.0, loc.1, loc.2);
    if let Some(elcadia) = ctx.instance_npc(world, elcadia_id) {
        ctx.npc_stop_follow(elcadia);
        ctx.npc_teleport(elcadia, loc);
    }
}

impl QuestScript for SsqLibraryOfSages {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "SSQLibraryOfSages"
    }
    fn html_dir(&self) -> &'static str {
        "instances/SSQLibraryOfSages"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SOPHIA1, SOPHIA2, SOPHIA3]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SOPHIA1, SOPHIA2, SOPHIA3]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        FIRST_TALK_NPCS
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let world = world_of(ctx, TEMPLATE_ID)?;
        match event {
            "TELEPORT2" => both_to(ctx, world, ELCADIA, LIBRARY_LOC),
            "ENTER" => both_to(ctx, world, ELCADIA, ENTER_LOC),
            "exit" => {
                if let Some(elcadia) = ctx.instance_npc(world, ELCADIA) {
                    ctx.delete_npc_of(elcadia);
                }
                instances::exit(ctx.world, ctx.player);
            }
            _ => {}
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event != FOLLOW || world_of(ctx, TEMPLATE_ID) != Some(ctx.npc_instance()) {
            return;
        }
        let (elcadia, player) = (ctx.npc, ctx.player);
        ctx.npc_set_running(elcadia);
        ctx.npc_start_follow(elcadia, player);
        let line = ctx.roll(ELCADIA_LINES.len() as i32) as usize;
        ctx.npc_say(ELCADIA_LINES[line]);
        ctx.add_timer(FOLLOW, LINE_MS, elcadia, player);
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.enter_instance(TEMPLATE_ID);
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        bring_elcadia(ctx, instance_id, ELCADIA);
    }
}
