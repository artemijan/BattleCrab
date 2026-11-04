//! `ai/areas/TowerOfInsolence/EnergyOfInsolence`: drops and guardians in the
//! Tower of Insolence.
//!
//! - Monsters of the stone list drop an Unidentified Rock (49766) at the
//!   killer's feet when the killer is at most 9 levels above them.
//! - Elmoreden Lady (20977) and Power Angel Amon (21081) shout as they come
//!   and go, drop Powerless Energy of Insolence (49685) on the same level
//!   rule, and move every 30 minutes: their task deletes them and spawns a
//!   fresh one at a random `<location>` of their first spawn line. Elmoreden
//!   comes in invulnerable (with the INVINCIBILITY visual) and turns mortal
//!   when the last of her escort dies.
//!
//! On this dist only 21981 of these monsters has a spawn, so the rock drop
//! is the part that runs. Elmoreden and Amon appear only if a GM spawns them,
//! and then their move finds no spawn line and spawns nothing (Java throws
//! inside a `try` and swallows it).
//!
//! Java quirks kept:
//! - 21981 is Gray Keltir in Essence, a level-1 monster with 85 spawns, so
//!   killers up to level 10 get the rock from it.
//! - Elmoreden's `Privates` list is empty on this dist, so a spawned one has
//!   no escort to kill and stays invulnerable.
//! - `getRandom(100) <= rate` drops at rate + 1 percent: 5% rocks, 71%
//!   energies.
//! - A killed guardian's replacement is a plain spawn with no respawn of its
//!   own, on top of whatever its spawn line respawns.
//!
//! Not kept: Java holds one static task per guardian id, so a second spawn
//! of the same id leaves the first one's task running untracked, and a kill
//! cancels the newest task whatever NPC it belongs to. Here each guardian's
//! move is a timer on itself, cancelled with it.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const LEVEL_MAX_DIFF: i32 = 9;
const TIME_UNTIL_MOVE_MS: u64 = 1_800_000;
const ELMOREDEN_LADY: i32 = 20977;
const POWER_ANGEL_AMON: i32 = 21081;
const GUARDIANS: [i32; 2] = [ELMOREDEN_LADY, POWER_ANGEL_AMON];
const ENERGY_DROP_RATE: i32 = 70;
const ENERGY_OF_INSOLENCE: i32 = 49685;
const STONE_DROP_RATE: i32 = 4;
const UNIDENTIFIED_STONE: i32 = 49766;
const MINIONS: [i32; 5] = [20978, 20979, 21073, 21082, 21083];
const STONE_NPCS: [i32; 13] = [
    20980, 20981, 20982, 20983, 20984, 20985, 21074, 21075, 21076, 21077, 21080, 21980, 21981,
];
const KILL_IDS: [i32; 20] = [
    ELMOREDEN_LADY,
    POWER_ANGEL_AMON,
    20980,
    20981,
    20982,
    20983,
    20984,
    20985,
    21074,
    21075,
    21076,
    21077,
    21080,
    21980,
    21981,
    20978,
    20979,
    21073,
    21082,
    21083,
];

/// `ChatType.NPC_SHOUT`.
const NPC_SHOUT: i32 = 23;
/// `MY_SERVANTS_CAN_KEEP_ME_SAFE_I_HAVE_NOTHING_TO_FEAR`.
const ELMOREDEN_SPAWN_SAY: i32 = 1_803_290;
/// `CAN_T_DIE_IN_A_PLACE_LIKE_THIS`.
const ELMOREDEN_DEATH_SAY: i32 = 17_178_347;
/// `I_WONDER_WHO_IT_IS_THAT_IS_LURKING_ABOUT`.
const AMON_SPAWN_SAY: i32 = 1_000_180;
/// `HOW_DARE_YOU_INVADE_OUR_LAND_I_WON_T_LET_IT_PASS`.
const AMON_DEATH_SAY: i32 = 1_000_189;

fn move_event(npc_id: i32) -> String {
    format!("MOVE {npc_id}")
}

/// `makeTalk`.
fn make_talk(ctx: &mut QuestCtx, npc: i32, npc_id: i32, spawning: bool) {
    let say = match (npc_id, spawning) {
        (ELMOREDEN_LADY, true) => ELMOREDEN_SPAWN_SAY,
        (ELMOREDEN_LADY, false) => ELMOREDEN_DEATH_SAY,
        (_, true) => AMON_SPAWN_SAY,
        (_, false) => AMON_DEATH_SAY,
    };
    ctx.npc_say_typed(npc, NPC_SHOUT, say);
}

/// `makeInvul` / `makeMortal`: the INVINCIBILITY visual and the flag.
fn set_invul(ctx: &mut QuestCtx, npc: i32, invul: bool) {
    use crate::model::components::player::AdminVisuals;
    let Some(ave) = crate::model::skill::abnormal::abnormal_visual_client_id("INVINCIBILITY")
    else {
        return;
    };
    let world = &mut *ctx.world;
    let mut visuals = world
        .objects
        .get_component::<AdminVisuals>(&npc)
        .cloned()
        .unwrap_or_default();
    visuals.0.retain(|&v| v != ave);
    if invul {
        visuals.0.push(ave);
    }
    world.objects.add_components(&npc, visuals);
    crate::game_loop::helpers::update_admin_flags(world, npc, |f| f.invul = invul);
    crate::game_loop::npc::broadcast_npc_info(world, npc);
}

/// `killer.getLevel() - npc.getLevel() <= LEVEL_MAX_DIFF && getRandom(100) <= rate`.
fn drop_roll(ctx: &mut QuestCtx, rate: i32) -> bool {
    let killer = crate::game_loop::helpers::level_of(ctx.world, ctx.player).unwrap_or(0);
    let npc = crate::game_loop::helpers::level_of(ctx.world, ctx.npc).unwrap_or(0);
    killer - npc <= LEVEL_MAX_DIFF && ctx.roll(100) <= rate
}

/// `ScheduleAITask.run`: delete the old guardian, then a fresh one at a
/// random location of the first spawn line for the id. A line without a
/// `<locations>` list throws in Java and spawns nothing.
fn move_guardian(ctx: &mut QuestCtx, npc_id: i32) {
    if ctx.npc != 0 {
        let npc = ctx.npc;
        ctx.delete_npc_of(npc);
    }
    let locations: Vec<(i32, i32, i32, i32)> = ctx
        .world
        .data
        .spawn_data
        .spawns
        .iter()
        .flat_map(|t| t.groups.iter())
        .flat_map(|g| g.npcs.iter())
        .find(|line| line.npc_id == npc_id)
        .map(|line| {
            line.locations
                .iter()
                .map(|c| (c.loc.x, c.loc.y, c.loc.z, c.loc.heading))
                .collect()
        })
        .unwrap_or_default();
    if locations.is_empty() {
        return;
    }
    let at = locations[ctx.roll(locations.len() as i32) as usize];
    ctx.add_spawn(npc_id, at, false, 0, 0);
}

pub struct EnergyOfInsolence;

impl QuestScript for EnergyOfInsolence {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "EnergyOfInsolence"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/TowerOfInsolence"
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
    fn spawn_npcs(&self) -> &[i32] {
        &GUARDIANS
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_IDS
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let (npc, npc_id) = (ctx.npc, ctx.npc_id);
        make_talk(ctx, npc, npc_id, true);
        if npc_id == ELMOREDEN_LADY {
            set_invul(ctx, npc, true);
        }
        ctx.add_timer(&move_event(npc_id), TIME_UNTIL_MOVE_MS, npc, 0);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        for npc_id in GUARDIANS {
            if event == move_event(npc_id) {
                move_guardian(ctx, npc_id);
            }
        }
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, npc_id) = (ctx.npc, ctx.npc_id);
        if STONE_NPCS.contains(&npc_id) && drop_roll(ctx, STONE_DROP_RATE) {
            ctx.drop_item_from_npc(UNIDENTIFIED_STONE, 1);
        }
        if GUARDIANS.contains(&npc_id) {
            make_talk(ctx, npc, npc_id, false);
            let event = move_event(npc_id);
            ctx.cancel_timer(&event, npc, 0);
            ctx.add_timer(&event, TIME_UNTIL_MOVE_MS, 0, 0);
            if drop_roll(ctx, ENERGY_DROP_RATE) {
                ctx.drop_item_from_npc(ENERGY_OF_INSOLENCE, 1);
            }
        }
        if MINIONS.contains(&npc_id) {
            let leader = ctx
                .world
                .objects
                .get_component::<crate::game_loop::npc::minions::MinionOf>(&npc)
                .map(|m| m.0);
            if let Some(leader) = leader
                && crate::game_loop::npc::minions::live_pack(ctx.world, leader).is_empty()
                && !crate::game_loop::helpers::is_dead(ctx.world, leader)
            {
                set_invul(ctx, leader, false);
            }
        }
    }
}
