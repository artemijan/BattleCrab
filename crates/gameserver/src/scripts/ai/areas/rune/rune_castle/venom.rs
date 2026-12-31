//! Venom, the prisoner below Rune Castle — port of
//! `ai/areas/Rune/RuneCastle/Venom/Venom.java`. For a day before the siege
//! the gatekeeper lets people in to him; when all but one of the life control
//! towers have fallen he breaks out and takes the throne, and sends whoever
//! strikes him all over the castle.
//!
//! F257: nobody ever put him there, and after his death no siege brought him
//! back, though the castle had him down as alive again. The dungeon opened
//! two hours and a half before the siege, not a day, and only if the server
//! was started in that time. Of the twelve places he sends people to he never
//! chose the last.

use crate::game_loop::combat::death::teleport_to_town;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::{introduce_npc, relocate_npc, spawn::spawn_npc_at};
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::siege::effective_siege_millis;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::upkeep::global_vars;
use crate::game_loop::world::World;
use commons::unsigned::ToUnsigned;
use data::model::components::stats::Vitals;
use data::model::npc::{AggroList, Npc};

const NAME: &str = "Venom";
const RUNE: i32 = 8;
const VENOM: i32 = 29054;
const CUBE: i32 = 29055;
const GATEKEEPER: i32 = 35506;
const STATUS: &str = "VenomStatus";
const ALIVE: i64 = 0;
const DEAD: i64 = 1;
const OPENS_BEFORE_MS: i64 = 24 * 3_600_000;

const THRONE: (i32, i32, i32) = (11_025, -49_152, -537);
const DUNGEON: (i32, i32, i32) = (11_882, -49_216, -3008);
const DUNGEON_ENTRANCE: (i32, i32, i32) = (12_589, -49_044, -3008);
const CUBE_PLACE: (i32, i32, i32, i32) = (12_047, -49_211, -3009, 0);
/// All over the castle, with how far from the spot it may be.
const PLACES: [(i32, i32, i32, i32); 12] = [
    (12_860, -49_158, 976, 650),
    (14_878, -51_339, 1024, 100),
    (15_674, -49_970, 864, 100),
    (15_696, -48_326, 864, 100),
    (14_873, -46_956, 1024, 100),
    (12_157, -49_135, -1088, 650),
    (12_875, -46_392, -288, 200),
    (14_087, -46_706, -288, 200),
    (14_086, -51_593, -288, 200),
    (12_864, -51_898, -288, 200),
    (15_538, -49_153, -1056, 200),
    (17_001, -49_149, -1064, 650),
];

const STRIKE: (i32, i32) = (4993, 1);
const STORM: (i32, i32) = (4994, 1);
const TELEPORT: (i32, i32) = (4995, 1);
const MASS_TELEPORT: (i32, i32) = (4996, 1);
const RAID_RETURN: i32 = 4222;

const NPC_SHOUT: i32 = 23;
const WHO_DARES_TO_COVET: i32 = 1_010_623;
const IT_S_NOT_OVER_YET: i32 = 1_010_626;
const THE_DEFENSES_HAVE_FAILED: i32 = 1_010_632;

/// He is at the throne, not in his prison.
const FREE: &str = "free";
/// How many are marked for the mass teleport (`_targets`); each is the
/// variable `"marked {i}"`.
const MARKED: &str = "marked";
const MAX_MARKED: i32 = 10;
/// The gatekeeper's deletion while Venom is dead.
const KEEPER_GONE: &str = "keeper_gone";

fn siege_goes_on(world: &World) -> bool {
    world.sieges.get(&RUNE).is_some_and(|s| s.in_progress)
}

fn prison_is_open(world: &World, now: i64) -> bool {
    let siege = effective_siege_millis(world, RUNE, now);
    !siege_goes_on(world) && (siege - OPENS_BEFORE_MS..siege).contains(&now)
}

fn venom(world: &World) -> Option<i32> {
    let all = world.npcs_with_id(VENOM);
    all.iter().copied().find(|&oid| !is_dead(world, oid))
}

fn imprison(world: &mut World) {
    let (x, y, z) = DUNGEON;
    if let Some(oid) = spawn_npc_at(world, VENOM, x, y, z, 0) {
        introduce_npc(world, oid);
    }
}

/// `disableSkill(VENOM_TELEPORT / RANGE_TELEPORT, -1)` outside a siege and
/// `enableSkill` in one: his own AI knows both from the template.
fn lock_teleports(world: &mut World, venom: i32, locked: bool) {
    let ids = [TELEPORT.0, MASS_TELEPORT.0];
    if locked {
        crate::game_loop::skills::cast::disable_known_skills(world, venom, &ids);
    } else {
        crate::game_loop::skills::cast::enable_known_skills(world, venom, &ids);
    }
}

/// Once the global variables are known.
pub(crate) fn start(world: &mut World) {
    if global_vars::get_i64(world, STATUS, ALIVE) == ALIVE {
        imprison(world);
    } else {
        // Java places the spawns (`SpawnData.init`) after the global
        // variables load, so the gatekeeper's `onSpawn` sees Venom dead and
        // deletes him. The port's boot spawn runs before the variables
        // arrive, when `on_spawn` read the default (alive): his removal is
        // taken here instead.
        for keeper in world.npcs_with_id(GATEKEEPER).to_vec() {
            timers::add(world, NAME, KEEPER_GONE, 0, keeper, 0, false);
        }
    }
}

pub(crate) fn on_siege_start(world: &mut World, castle_id: i32) {
    if castle_id != RUNE {
        return;
    }
    let Some(venom) = venom(world) else {
        return;
    };
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&venom) {
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
    }
    lock_teleports(world, venom, false);
    timers::add(world, NAME, "tower_check", 30_000, venom, 0, true);
}

pub(crate) fn on_siege_finish(world: &mut World, castle_id: i32) {
    if castle_id != RUNE {
        return;
    }
    global_vars::set(world, STATUS, &ALIVE);
    restore_keepers(world);
    // `changeLocation(PRISON)`: the living one goes back as he is, wounds and
    // all; a fallen one comes back (F257).
    let Some(venom) = venom(world) else {
        imprison(world);
        return;
    };
    let (x, y, z) = DUNGEON;
    relocate_npc(world, venom, x, y, z, 0);
    if let Some(n) = world.objects.get_component_mut::<Npc>(&venom) {
        n.vars.remove(FREE);
    }
    lock_teleports(world, venom, true);
    for task in ["tower_check", "raid_check"] {
        world.script_timers.cancel_of_npc(NAME, task, venom);
    }
}

/// The gatekeeper's spawn lines, placed again when none of him stands: his
/// deletion while Venom was dead stopped their respawn.
fn restore_keepers(world: &mut World) {
    if !world.npcs_with_id(GATEKEEPER).is_empty() {
        return;
    }
    let mut lines = Vec::new();
    for (s, spawn) in world.data.spawn_data.spawns.iter().enumerate() {
        for (g, group) in spawn.groups.iter().enumerate() {
            for (n, def) in group.npcs.iter().enumerate() {
                if def.npc_id == GATEKEEPER {
                    lines.push((s, g, n));
                }
            }
        }
    }
    for (s, g, n) in lines {
        if let Some(oid) = crate::game_loop::npc::spawn::spawn_one(world, s, g, n) {
            introduce_npc(world, oid);
        }
    }
}

/// Everyone he sends away he forgets.
fn send_away(ctx: &mut QuestCtx, player: i32) {
    if ctx.is_oid_dead(player) {
        return;
    }
    let (x, y, z, spread) = *ctx.pick(&PLACES);
    let x = x + ctx.roll(2 * spread + 1) - spread;
    let y = y + ctx.roll(2 * spread + 1) - spread;
    crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
    let hates = ctx.world.objects.get_component_mut::<AggroList>(&ctx.npc);
    if let Some(info) = hates.and_then(|a| a.0.get_mut(&player)) {
        info.hate = 0.0;
    }
}

pub struct Venom;

impl QuestScript for Venom {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/Rune/RuneCastle/Venom"
    }

    fn start_npcs(&self) -> &[i32] {
        &[GATEKEEPER, CUBE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[GATEKEEPER, CUBE]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[GATEKEEPER, CUBE]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[VENOM, GATEKEEPER]
    }

    fn attack_npcs(&self) -> &[i32] {
        &[VENOM]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[VENOM]
    }

    fn spell_finished_npcs(&self) -> &[i32] {
        &[VENOM]
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == CUBE {
            let pick = ctx.roll(i32::MAX).to_usize();
            teleport_to_town(ctx.world, ctx.player, pick);
            return None;
        }
        if !prison_is_open(ctx.world, commons::util::now_millis()) {
            return Some("35506-02.html".to_string());
        }
        let (x, y, z) = DUNGEON_ENTRANCE;
        ctx.teleport_to(x, y, z);
        None
    }

    fn aggro_enter_npcs(&self) -> &[i32] {
        &[VENOM]
    }

    /// `onAggroRangeEnter`: in a siege one in three who come into his sight
    /// is marked for the mass teleport, ten at the most.
    fn on_aggro_range_enter(&self, ctx: &mut QuestCtx) {
        let marked = ctx.npc_var_int(MARKED);
        if !siege_goes_on(ctx.world) || marked >= MAX_MARKED || ctx.roll(3) >= 1 {
            return;
        }
        if ctx.is_oid_dead(ctx.player) {
            return;
        }
        let player = ctx.player;
        ctx.set_npc_var_int(&format!("{MARKED} {marked}"), player);
        ctx.set_npc_var_int(MARKED, marked + 1);
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        // `onSpawn`'s tail: with Venom dead the gatekeeper is deleted. J,
        // fixed: Java's `deleteMe` leaves his spawn line running, so he comes
        // back every 60 s to be deleted again; here the deletion stops the
        // respawn and a siege's end, which has Venom alive, brings him back
        // (`restore_keepers`). On the next tick: the spawn is still
        // registering him while the hook runs.
        if ctx.npc_id == GATEKEEPER {
            if global_vars::get_i64(ctx.world, STATUS, ALIVE) == DEAD {
                ctx.add_timer(KEEPER_GONE, 0, ctx.npc, 0);
            }
            return;
        }
        ctx.npc_stay_put(ctx.npc);
        lock_teleports(ctx.world, ctx.npc, true);
        ctx.npc_say_typed(ctx.npc, NPC_SHOUT, WHO_DARES_TO_COVET);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if ctx.npc_location(npc).is_none() || ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            KEEPER_GONE => {
                // `stopRespawn` before the delete (J, fixed: see `on_spawn`).
                if let Some(n) = ctx.world.objects.get_component_mut::<Npc>(&npc) {
                    n.respawn_secs = 0;
                }
                ctx.delete_npc_of(npc);
            }
            "tower_check" => {
                let towers = ctx.world.sieges.get(&RUNE);
                if towers.is_none_or(|s| s.control_tower_count > 1) {
                    return;
                }
                ctx.set_npc_var_int(FREE, 1);
                go_home(ctx);
                for keeper in ctx.world.npcs_with_id(GATEKEEPER).to_vec() {
                    ctx.npc_say_typed(keeper, NPC_SHOUT, THE_DEFENSES_HAVE_FAILED);
                }
                ctx.cancel_timer("tower_check", npc, 0);
                ctx.add_repeating_timer("raid_check", 10_000, npc, 0);
            }
            "raid_check" => {
                let at = pos_of(ctx.world, npc);
                if at
                    .and_then(|p| ctx.world.data.zone_data.siege_castle_at(p.0, p.1, p.2))
                    .is_none()
                {
                    go_home(ctx);
                }
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, player) = (ctx.npc, ctx.player);
        let siege = siege_goes_on(ctx.world);
        let spell = if siege && ctx.roll(100) < 25 {
            TELEPORT
        } else if siege && ctx.npc_hp_ratio() < 1.0 / 3.0 && ctx.roll(100) < 25 {
            MASS_TELEPORT
        } else if !ctx.in_range_of_npc(player, 300, false) && ctx.roll(100) < 10 {
            STRIKE
        } else if ctx.roll(100) < 10 {
            STORM
        } else {
            return;
        };
        ctx.npc_do_cast(npc, player, spell);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let player = ctx.player;
        if skill_id == RAID_RETURN {
            go_home(ctx);
        }
        if player == 0 || !siege_goes_on(ctx.world) {
            return;
        }
        if skill_id == MASS_TELEPORT.0 {
            // Those marked who stand within 250 of the target go with him.
            // J, fixed: Java measures after the target is gone, from where
            // he lands, so nobody went along.
            let centre = pos_of(ctx.world, player);
            let marked = ctx.npc_var_int(MARKED);
            let mut near = Vec::new();
            for i in 0..marked {
                let key = format!("{MARKED} {i}");
                let other = ctx.npc_var_int(&key);
                ctx.set_npc_var_int(&key, 0);
                let at = pos_of(ctx.world, other);
                if let (Some(a), Some(b)) = (centre, at) {
                    let d = (
                        i64::from(a.0 - b.0),
                        i64::from(a.1 - b.1),
                        i64::from(a.2 - b.2),
                    );
                    if d.0 * d.0 + d.1 * d.1 + d.2 * d.2 <= 250 * 250 {
                        near.push(other);
                    }
                }
            }
            ctx.set_npc_var_int(MARKED, 0);
            send_away(ctx, player);
            for other in near {
                send_away(ctx, other);
            }
        } else if skill_id == TELEPORT.0 {
            send_away(ctx, player);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        global_vars::set(ctx.world, STATUS, &DEAD);
        ctx.npc_say_typed(ctx.npc, NPC_SHOUT, IT_S_NOT_OVER_YET);
        if !siege_goes_on(ctx.world) {
            ctx.add_spawn(CUBE, CUBE_PLACE, false, 120_000, 0);
        }
    }
}

fn go_home(ctx: &mut QuestCtx) {
    let (x, y, z) = if ctx.npc_var_int(FREE) == 1 {
        THRONE
    } else {
        DUNGEON
    };
    relocate_npc(ctx.world, ctx.npc, x, y, z, 0);
}
