//! The Seed of Destruction's fortress (instance 110) — port of
//! `dist/game/data/scripts/ai/bosses/Tiat/Stage1.java`: a command channel
//! takes the square, the obelisk, the three devices and the throne's two, and
//! then Tiat. Who stands where is in `SeedOfDestruction.xml` beside it.
//!
//! F235. The four traps that call the garrison never went off, having no skill
//! to reach anyone with. A spawn device went on sending monsters after it was
//! destroyed, until its wreck was gone; and those it sent turned back when
//! they had come to the door.

use crate::game_loop::npc::minions::{self, MinionOf};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::ai::others::energy_seeds;
use data::seed_of_destruction::SodPlace;

pub(crate) const ALLENOS: i32 = 32526;
const TELEPORT: i32 = 32601;
const OBELISK: i32 = 18776;
const POWERFUL_DEVICE: i32 = 18777;
const THRONE_POWERFUL_DEVICE: i32 = 18778;
const SPAWN_DEVICE: i32 = 18696;
pub(crate) const TIAT: i32 = 29163;
const TIAT_GUARD: i32 = 29162;
const GUARDS: usize = 5;
const TIAT_VIDEO_NPC: i32 = 29169;

const TEMPLATE: i32 = 110;
/// The seed once it is open to all, and the fortress's middle.
const OPEN_SEED: (i32, i32, i32) = (-245_800, 220_488, -12_112);
const CENTER: (i32, i32, i32) = (-245_802, 220_528, -12_104);
const TO_TIAT: (i32, i32, i32) = (-250_403, 207_273, -11_952);
const TO_DOOR: (i32, i32, i32) = (-251_432, 214_905, -12_088);

const DOORS: std::ops::RangeInclusive<i32> = 12_240_001..=12_240_031;
const ATTACKABLE_DOORS: [i32; 21] = [
    12_240_005, 12_240_006, 12_240_007, 12_240_008, 12_240_009, 12_240_010, 12_240_013, 12_240_014,
    12_240_015, 12_240_016, 12_240_017, 12_240_018, 12_240_021, 12_240_022, 12_240_023, 12_240_024,
    12_240_025, 12_240_026, 12_240_028, 12_240_029, 12_240_030,
];
const ENTRANCE_DOORS: [i32; 2] = [12_240_001, 12_240_002];
const SQUARE_DOORS: [i32; 6] = [
    12_240_003, 12_240_004, 12_240_011, 12_240_012, 12_240_019, 12_240_020,
];
const SCOUTPASS_DOOR: i32 = 12_240_027;
const FORTRESS_DOOR: i32 = 12_240_030;
const THRONE_DOOR: i32 = 12_240_031;
const VIDEO_ZONE: i32 = 60010;

const TRAPS: std::ops::RangeInclusive<i32> = 18720..=18774;
const FIRST_CALLING_TRAP: i32 = 18771;
const FIRST_TRAP_CALLS: [i32; 4] = [22541, 22544, 22541, 22544];
const OTHER_TRAPS_CALL: [i32; 4] = [22546, 22546, 22538, 22537];

const DEVICE_SENDS: [i32; 14] = [
    22536, 22537, 22538, 22539, 22540, 22541, 22542, 22543, 22544, 22547, 22550, 22551, 22552,
    22596,
];
const MOST_SENT: i64 = 100;
const SENT: &str = "deviceCount";

const READY: &str = "ready";
const SPAWN: &str = "Spawn";
const DOOR_CHECK: &str = "DoorCheck";
const TIAT_FULL_HP: &str = "TiatFullHp";
const TEN_SECONDS: u64 = 10_000;

const SC_BOSS_TIAT_OPENING: i32 = 5;
const SC_BOSS_TIAT_ENDING_SUCCES: i32 = 6;

const MIDDLE_CENTER: i32 = 5;
const EVERYONE_COME_OUT_AND_FIGHT: i32 = 1_800_273;
const OBELISK_HAS_COLLAPSED: i32 = 1_800_295;
const EVERYONE_DEFEND_THE_FORTRESS: i32 = 1_800_296;
const PROTECT_SEED_OF_DESTRUCTION: i32 = 1_800_297;

pub struct SeedOfDestruction;

fn shout(ctx: &mut QuestCtx, world: i32, line: i32) {
    ctx.instance_screen_message_npc_string(world, line, MIDDLE_CENTER, 1000, false, &[]);
}

/// `spawnState`: the next status, and what comes with leaving the last one.
fn next_stage(ctx: &mut QuestCtx, world: i32) {
    let left = ctx.instance_status(world);
    ctx.set_instance_status(world, left + 1);
    for npc in ctx.instance_all_alive_npcs(world) {
        ctx.set_npc_script_value_of(npc, 0);
    }
    match left {
        0 => call(ctx, world, 0),
        1 => {
            shout(ctx, world, EVERYONE_COME_OUT_AND_FIGHT);
            for door in ENTRANCE_DOORS {
                ctx.open_close_instance_door(world, door, true);
            }
            call(ctx, world, 1);
        }
        4 => {
            shout(ctx, world, OBELISK_HAS_COLLAPSED);
            for door in SQUARE_DOORS {
                ctx.open_close_instance_door(world, door, true);
            }
            call(ctx, world, 4);
        }
        5 => {
            ctx.open_close_instance_door(world, SCOUTPASS_DOOR, true);
            call(ctx, world, 3);
            call(ctx, world, 5);
        }
        6 => ctx.open_close_instance_door(world, THRONE_DOOR, true),
        7 => call(ctx, world, 7),
        8 => {
            shout(ctx, world, PROTECT_SEED_OF_DESTRUCTION);
            ctx.set_instance_param(world, SENT, 0);
            call(ctx, world, 8);
        }
        _ => {}
    }
}

/// `spawnFlaggedNPCs`.
fn call(ctx: &mut QuestCtx, world: i32, flag: i32) {
    let data = ctx.world.data.clone();
    let data = &data.seed_of_destruction;
    for spawn in data.spawns.get(&flag).into_iter().flatten() {
        match spawn.place {
            SodPlace::At(x, y, z, heading) => {
                place(
                    ctx,
                    world,
                    spawn.npc_id,
                    (x, y, z, heading),
                    spawn.must_kill,
                );
            }
            SodPlace::InZone { zone, count } => {
                let Some(zone) = data.zones.get(&zone) else {
                    continue;
                };
                // `PolygonTerritory` (every Stage1 zone is a polygon of
                // points), then `GeoEngine.getHeight` at the rolled height.
                let data::spawn_data::ZoneForm::NPoly { xs, ys } = &zone.form else {
                    continue;
                };
                for _ in 0..count {
                    let at = crate::game_loop::npc::spawn::polygon_territory_point(
                        &mut ctx.world.rng.borrow_mut(),
                        xs,
                        ys,
                        zone.min_z,
                        zone.max_z,
                    )
                    .map(|(x, y, z)| (x, y, ctx.world.geo.get_height(x, y, z)));
                    if let Some((x, y, z)) = at {
                        let heading = ctx.roll(65535);
                        place(
                            ctx,
                            world,
                            spawn.npc_id,
                            (x, y, z, heading),
                            spawn.must_kill,
                        );
                    }
                }
            }
        }
    }
}

fn place(ctx: &mut QuestCtx, world: i32, npc_id: i32, at: (i32, i32, i32, i32), must_kill: bool) {
    if TRAPS.contains(&npc_id) {
        crate::game_loop::skills::trap::lay(ctx.world, npc_id, at, world);
        return;
    }
    let Some(npc) = ctx.add_spawn(npc_id, at, false, 0, world) else {
        return;
    };
    if must_kill {
        ctx.set_npc_script_value_of(npc, 1);
    }
    if ctx.npc_is_attackable_class(npc) {
        ctx.npc_sees_silent_move(npc);
    }
    match npc_id {
        OBELISK | POWERFUL_DEVICE | THRONE_POWERFUL_DEVICE => ctx.npc_disable_core_ai(npc),
        TIAT_VIDEO_NPC => ctx.add_timer(DOOR_CHECK, TEN_SECONDS, npc, 0),
        SPAWN_DEVICE => {
            ctx.npc_disable_core_ai(npc);
            ctx.add_timer(SPAWN, TEN_SECONDS, npc, 0);
        }
        TIAT => {
            for _ in 0..GUARDS {
                minions::add_minion(ctx.world, npc, TIAT_GUARD);
            }
        }
        _ => {}
    }
}

/// `checkKillProgress`.
fn all_killed(ctx: &QuestCtx, world: i32) -> bool {
    let living = ctx.instance_all_alive_npcs(world);
    !living.iter().any(|&n| ctx.npc_script_value_of(n) == 1)
}

fn show_movie(ctx: &mut QuestCtx, npc: i32, movie: i32) {
    let players = ctx.visible_players(npc, 8000);
    ctx.play_movie_group(&players, movie);
}

impl SeedOfDestruction {
    /// The world the NPC is in, if it is this one.
    fn fortress(ctx: &QuestCtx) -> Option<i32> {
        let world = ctx.npc_instance();
        (ctx.instance_template(world) == TEMPLATE).then_some(world)
    }
}

impl QuestScript for SeedOfDestruction {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "Stage1"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Tiat"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[ALLENOS, TELEPORT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ALLENOS, TELEPORT]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[OBELISK, TIAT]
    }
    /// With those the data marks `mustKill`.
    fn kill_npcs(&self) -> &[i32] {
        &[
            OBELISK,
            TIAT,
            TIAT_GUARD,
            POWERFUL_DEVICE,
            THRONE_POWERFUL_DEVICE,
            22540,
            22541,
            22542,
            22543,
            22544,
            22547,
            22550,
            22551,
            22552,
            22596,
        ]
    }
    fn trap_npcs(&self) -> &[i32] {
        &[FIRST_CALLING_TRAP, 18772, 18773, 18774]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[VIDEO_ZONE]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == TELEPORT {
            ctx.teleport_to(CENTER.0, CENTER.1, CENTER.2);
        } else if energy_seeds::sod_state(ctx.world) == energy_seeds::OPEN {
            ctx.teleport_to(OPEN_SEED.0, OPEN_SEED.1, OPEN_SEED.2);
        } else {
            ctx.enter_instance(TEMPLATE);
        }
        None
    }

    /// `onInstanceCreated`, with the first player in.
    fn on_instance_enter(&self, ctx: &mut QuestCtx, world: i32, _first_enter: bool) {
        if ctx.instance_param(world, READY) != 0 {
            return;
        }
        ctx.set_instance_param(world, READY, 1);
        next_stage(ctx, world);
        // They stand open in the world.
        for door in DOORS {
            ctx.open_close_instance_door(world, door, false);
        }
        for door in ATTACKABLE_DOORS {
            ctx.instance_door_attackable(world, door);
        }
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone: i32) {
        let world = crate::game_loop::helpers::instance_of(ctx.world, creature);
        let is_player = ctx
            .world
            .objects
            .has_component::<data::model::Player>(&creature);
        if !is_player || ctx.instance_template(world) != TEMPLATE || ctx.instance_status(world) != 7
        {
            return;
        }
        next_stage(ctx, world);
        if let Some(npc) = ctx.instance_npc(world, TIAT_VIDEO_NPC) {
            show_movie(ctx, npc, SC_BOSS_TIAT_OPENING);
            ctx.delete_npc_of(npc);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let Some(world) = Self::fortress(ctx) else {
            return;
        };
        let (npc, status) = (ctx.npc, ctx.instance_status(world));
        if ctx.npc_id == OBELISK {
            // The sooner it is struck, the stronger those who come.
            if matches!(status, 2 | 3) {
                ctx.set_instance_status(world, 4);
                call(ctx, world, if status == 2 { 3 } else { 2 });
            }
        } else if status <= 8 && ctx.hp_fraction_of(npc) < 0.5 && !ctx.is_oid_dead(npc) {
            next_stage(ctx, world);
            ctx.add_timer(TIAT_FULL_HP, 3000, npc, 0);
            ctx.instance_set_reenter_time(world);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        let Some(world) = Self::fortress(ctx).filter(|_| !ctx.is_oid_dead(npc)) else {
            return;
        };
        match event {
            SPAWN => {
                ctx.add_timer(SPAWN, TEN_SECONDS, npc, 0);
                let players = ctx.instance_players(world);
                let sent = ctx.instance_param(world, SENT);
                if sent >= MOST_SENT || players.is_empty() {
                    return;
                }
                let one = players[ctx.roll(players.len() as i32) as usize];
                if ctx.is_oid_dead(one) {
                    return;
                }
                ctx.set_instance_param(world, SENT, sent + 1);
                let mob = DEVICE_SENDS[ctx.roll(DEVICE_SENDS.len() as i32) as usize];
                let Some(at) = ctx.npc_location(npc) else {
                    return;
                };
                if let Some(mob) = ctx.add_spawn(mob, at, false, 0, world) {
                    ctx.npc_sees_silent_move(mob);
                    ctx.npc_stay_put(mob);
                    ctx.npc_set_running(mob);
                    let to = if ctx.instance_status(world) >= 7 {
                        TO_TIAT
                    } else {
                        TO_DOOR
                    };
                    ctx.npc_move_to(mob, to);
                }
            }
            DOOR_CHECK => {
                let hurt = ctx.instance_door(world, FORTRESS_DOOR).is_some_and(|door| {
                    crate::game_loop::siege::doors::is_damaged(ctx.world, door)
                });
                if hurt {
                    ctx.set_instance_param(world, SENT, 0);
                    call(ctx, world, 6);
                    shout(ctx, world, EVERYONE_DEFEND_THE_FORTRESS);
                } else {
                    ctx.add_timer(DOOR_CHECK, TEN_SECONDS, npc, 0);
                }
            }
            TIAT_FULL_HP => {
                use crate::game_loop::skills::abnormal;
                if !abnormal::is_blocked_from_actions(ctx.world, npc)
                    && !abnormal::is_hp_blocked(ctx.world, npc)
                {
                    ctx.restore_hp_fraction(npc, 1.0);
                }
            }
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some(world) = Self::fortress(ctx) else {
            return;
        };
        let (npc, npc_id) = (ctx.npc, ctx.npc_id);
        match ctx.instance_status(world) {
            1 if all_killed(ctx, world) => next_stage(ctx, world),
            2 if all_killed(ctx, world) => ctx.set_instance_status(world, 3),
            4 if npc_id == OBELISK => next_stage(ctx, world),
            5 if npc_id == POWERFUL_DEVICE && all_killed(ctx, world) => next_stage(ctx, world),
            6 if npc_id == THRONE_POWERFUL_DEVICE && all_killed(ctx, world) => {
                next_stage(ctx, world);
            }
            status if status >= 7 && npc_id == TIAT => {
                ctx.set_instance_status(world, status + 1);
                show_movie(ctx, npc, SC_BOSS_TIAT_ENDING_SUCCES);
                ctx.remove_instance_npcs(world);
                let minutes = ctx.world.cfg.general.instance_finish_time_min;
                ctx.finish_instance(world, minutes);
                energy_seeds::tiat_killed(ctx.world);
            }
            status if status >= 7 && npc_id == TIAT_GUARD => {
                let leader = ctx.world.objects.get_component::<MinionOf>(&npc);
                if let Some(MinionOf(leader)) = leader.copied() {
                    minions::add_minion(ctx.world, leader, TIAT_GUARD);
                }
            }
            _ => {}
        }
    }

    fn on_trap_triggered(&self, ctx: &mut QuestCtx) {
        let Some(world) = Self::fortress(ctx) else {
            return;
        };
        let Some(at) = ctx.npc_location(ctx.npc) else {
            return;
        };
        let called = if ctx.npc_id == FIRST_CALLING_TRAP {
            FIRST_TRAP_CALLS
        } else {
            OTHER_TRAPS_CALL
        };
        for npc_id in called {
            ctx.add_spawn(npc_id, at, true, 0, world);
        }
    }
}
