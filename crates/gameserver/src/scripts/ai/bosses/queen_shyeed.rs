//! Queen Shyeed in the Stakato Nest — port of
//! `dist/game/data/scripts/ai/bosses/QueenShyeed/`. She stays three hours and
//! comes back 12 to 24 hours after she dies or leaves. While she is there her
//! cry is heard all over the nest; killed, she leaves Full Authority to
//! everyone in it until she returns.
//!
//! F244. The blessing she leaves was gone after a server restart, with her
//! still dead. A death that was not by a player's hand was followed by nothing:
//! no return, no blessing.

use crate::game_loop::npc::{death::delete_me, introduce_npc, spawn::spawn_npc_at};
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::upkeep::global_vars;
use crate::game_loop::world::World;
use commons::unsigned::ToUnsigned;

pub const SHYEED: i32 = 25671;
const PLACE: (i32, i32, i32, i32) = (79_634, -55_428, -6104, 0);

/// Her cry, for those who hear it. The one that strengthens the monsters
/// (200103) is commented out in Java.
pub const CRY_ZONE: i32 = 200_104;
pub const BLESSING_ZONE: i32 = 200_105;

/// `NpcStringId.SHYEED_S_CRY_IS_STEADILY_DYING_DOWN`.
const DYING_DOWN: i32 = 1_800_850;

const RESPAWN_MS: i32 = 86_400_000;
const RANDOM_RESPAWN_MS: i32 = 43_200_000;
const STAYS_MS: u64 = 10_800_000;

const COMES: &str = "respawn";
const LEAVES: &str = "despawn";

/// When she returns, and whether she was killed: global variables.
const RETURN: &str = "QueenShyeedRespawn";
const KILLED: &str = "QueenShyeedKilled";

const SCRIPT: &str = "QueenShyeed";

/// `zone.setEnabled(on)`.
fn set_zone(world: &mut World, id: i32, on: bool) {
    let zone = world.data.zone_data.zones.iter_mut().find(|z| z.id == id);
    if let Some(effect) = zone.and_then(|z| z.effect.as_mut()) {
        effect.enabled = on;
    }
}

/// `spawnShyeed`, at the server's start and when her time has come.
pub fn start(world: &mut World) {
    for task in [COMES, LEAVES] {
        world.script_timers.cancel(SCRIPT, task);
    }
    let back = global_vars::get_i64(world, RETURN, 0) - commons::util::now_millis();
    if back > 0 {
        let killed = global_vars::get_bool(world, KILLED, false);
        set_zone(world, BLESSING_ZONE, killed);
        timers::add(world, SCRIPT, COMES, back.to_u64(), 0, 0, false);
        return;
    }
    let (x, y, z, heading) = PLACE;
    let Some(shyeed) = spawn_npc_at(world, SHYEED, x, y, z, heading) else {
        return;
    };
    introduce_npc(world, shyeed);
    timers::add(world, SCRIPT, LEAVES, STAYS_MS, shyeed, 0, false);
    set_zone(world, BLESSING_ZONE, false);
    set_zone(world, CRY_ZONE, true);
}

/// `startRespawn`.
fn gone(world: &mut World, killed: bool) {
    let back = RESPAWN_MS - world.roll(RANDOM_RESPAWN_MS);
    let at = commons::util::now_millis() + i64::from(back);
    global_vars::set(world, RETURN, &at);
    global_vars::set(world, KILLED, &killed);
    world.script_timers.cancel(SCRIPT, LEAVES);
    timers::add(world, SCRIPT, COMES, back.to_u64(), 0, 0, false);
    set_zone(world, CRY_ZONE, false);
    set_zone(world, BLESSING_ZONE, killed);
}

pub struct QueenShyeed;

impl QuestScript for QueenShyeed {
    fn id(&self) -> i32 {
        // A raid, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        SCRIPT
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/QueenShyeed"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[SHYEED]
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        ctx.npc_say(DYING_DOWN);
        gone(ctx.world, true);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            COMES => start(ctx.world),
            LEAVES if !ctx.is_oid_dead(ctx.npc) => {
                gone(ctx.world, false);
                delete_me(ctx.world, ctx.npc);
            }
            _ => {}
        }
    }
}
