//! Port of `instances/PaganTemple/PaganTempleManager.java` — the shared
//! Pagan Temple (template 1021, hunting zone 28): a permanent instance
//! numbered 1021 built at load, open from Monday 00:00 to Saturday 00:00,
//! with Friday's first-hall elites at 18:00, and the second hall's and
//! Andreas at 22:00.
//!
//! The weekly tasks are script timers keyed by their Java task names and
//! the instance (see [`super::shared_zone`]).
//!
//! Java quirks kept:
//! - `onLoad` runs `onInstanceCreated` itself on top of the created event,
//!   so it runs twice (the second finds the status already set).
//! - Closing does not stop `SPAWN_ANDREAS`; the next opening replaces it.
//! - A player sent in while the temple is closed has paid the zone's fee
//!   and is ejected at once.

use super::shared_zone::{self, Weekly};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const INSTANCE_TEMPLATE_ID: i32 = 1021;

pub const NORMAL: i32 = 1;
pub const CLOSED: i32 = 2;
pub const ANDREAS_BOSS: i32 = 3;
pub const ANDREAS_DEAD: i32 = 4;

pub const VARIABLE_TRIOLS_REVALATION_USES: &str = "TRIOLS_REVALATION";
pub const VARIABLE_PLAYERS_FIGHT_LIST: &str = "PLAYERS_FIGHT_LIST";
pub const VARIABLE_ANDREAS_BOSS_THINK_TASK: &str = "ANDREAS_BOSS_THINK_TASK";
pub const VARIABLE_ANDREAS_BOSS_GUARD_SPAWN_PERCENT: &str = "ANDREAS_BOSS_GUARD_SPAWN_PERCENT";
const VARIABLE_ELITE_MONSTER_SPAWNED_01: &str = "ELITE_MONSTER_SPAWNED_01";
const VARIABLE_ELITE_MONSTER_SPAWNED_02: &str = "ELITE_MONSTER_SPAWNED_02";

const TASK_SPAWN_ANDREAS: &str = "SPAWN_ANDREAS";
const TASK_SPAWN_ELITE_01: &str = "TASK_ELITE_MONSTER_SPAWN_01";
const TASK_SPAWN_ELITE_02: &str = "TASK_ELITE_MONSTER_SPAWN_02";
const TASK_START_ZONE: &str = "ACTIVE_ZONE";
const TASK_END_ZONE: &str = "DE_ACTIVE_ZONE";

const DOORS: [i32; 2] = [19160010, 19160011];

/// The first hall's elites and the ordinary groups they replace.
const FIRST_PRIME: [&str; 5] = [
    "hall_prime_01",
    "left_01_hall_01_prime",
    "left_02_hall_01_prime",
    "right_01_hall_01_prime",
    "right_02_hall_01_prime",
];
const FIRST_NO_PRIME: [&str; 3] = [
    "hall_no_prime_01",
    "Left_first_rooms_in_the_first_hall",
    "Right_first_rooms_in_the_first_hall",
];
/// The second hall's.
const SECOND_PRIME: [&str; 3] = [
    "hall_prime_02",
    "left_02_room_02_prime_02",
    "right_02_room_02_prime_02",
];
const SECOND_NO_PRIME: [&str; 5] = [
    "hall_no_prime_02",
    "Left_side_of_the_second_room",
    "Right_side_of_the_second_room",
    "Left_second_rooms_in_the_first_hall",
    "Right_second_rooms_in_the_first_hall",
];

/// What closing despawns, in Java's order.
const CLOSING_DESPAWNS: [&str; 24] = [
    "ESCORT",
    "BLOODY_ADREAS",
    "NORMAL_ADREAS",
    "AKOLYTH_GUARD_01",
    "AKOLYTH_GUARD_CENTER_LEFT",
    "AKOLYTH_GUARD_CENTER_RIGHT",
    "AKOLYTH_GUARD_FAR_LEFT",
    "AKOLYTH_GUARD_FAR_RIGHT",
    "hall_prime_02",
    "left_02_room_02_prime_02",
    "right_02_room_02_prime_02",
    "hall_no_prime_01",
    "Left_first_rooms_in_the_first_hall",
    "Right_first_rooms_in_the_first_hall",
    "hall_no_prime_02",
    "Left_side_of_the_second_room",
    "Right_side_of_the_second_room",
    "Left_second_rooms_in_the_first_hall",
    "Right_second_rooms_in_the_first_hall",
    "hall_prime_01",
    "left_01_hall_01_prime",
    "left_02_hall_01_prime",
    "right_01_hall_01_prime",
    "right_02_hall_01_prime",
];

pub struct PaganTempleManager;

impl PaganTempleManager {
    /// `actionForEliteMonsters(instance, isFirst, spawn)`: a hall's elites
    /// in place of its ordinary groups, or back.
    fn action_for_elite_monsters(ctx: &mut QuestCtx, instance_id: i32, first: bool, spawn: bool) {
        if ctx.world.instances.get(instance_id).is_none() {
            return;
        }
        let (var, prime, no_prime): (&str, &[&str], &[&str]) = if first {
            (
                VARIABLE_ELITE_MONSTER_SPAWNED_01,
                &FIRST_PRIME,
                &FIRST_NO_PRIME,
            )
        } else {
            (
                VARIABLE_ELITE_MONSTER_SPAWNED_02,
                &SECOND_PRIME,
                &SECOND_NO_PRIME,
            )
        };
        ctx.set_instance_param(instance_id, var, i64::from(spawn));
        if spawn {
            for group in prime {
                ctx.spawn_npcs_group(instance_id, group, false, false);
            }
            for group in no_prime {
                ctx.despawn_instance_group(instance_id, group);
            }
        } else {
            for group in prime {
                ctx.despawn_instance_group(instance_id, group);
            }
            for group in no_prime {
                ctx.spawn_npcs_group(instance_id, group, false, false);
            }
        }
    }

    /// `changeStatusOfInstance`: the parameter, then this script's own
    /// handler (not the status listeners).
    fn change_status(&self, ctx: &mut QuestCtx, instance_id: i32, status: i32) {
        if ctx.world.instances.get(instance_id).is_none()
            || ctx.instance_status(instance_id) == status
        {
            return;
        }
        ctx.world.instances.set_status(instance_id, status);
        self.on_instance_status_change(ctx, instance_id, status);
    }
}

impl QuestScript for PaganTempleManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PaganTempleManager"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PaganTemple"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[INSTANCE_TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_load(&self, ctx: &mut QuestCtx) {
        if let Some(instance_id) =
            crate::game_loop::space::instances::create_permanent(ctx.world, INSTANCE_TEMPLATE_ID)
        {
            self.on_instance_created(ctx, instance_id);
        }
    }

    fn on_instance_created(&self, ctx: &mut QuestCtx, instance_id: i32) {
        self.change_status(ctx, instance_id, NORMAL);
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32) {
        if ctx.instance_status(instance_id) == CLOSED {
            let player = ctx.player;
            ctx.eject_player(instance_id, player);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some((name, instance_id)) = shared_zone::task_of(event) else {
            return;
        };
        match name {
            TASK_START_ZONE => self.change_status(ctx, instance_id, NORMAL),
            TASK_END_ZONE => self.change_status(ctx, instance_id, CLOSED),
            TASK_SPAWN_ANDREAS => self.change_status(ctx, instance_id, ANDREAS_BOSS),
            TASK_SPAWN_ELITE_01 => Self::action_for_elite_monsters(ctx, instance_id, true, true),
            TASK_SPAWN_ELITE_02 => Self::action_for_elite_monsters(ctx, instance_id, false, true),
            _ => {}
        }
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance_id: i32, _status: i32) {
        match ctx.instance_status(instance_id) {
            NORMAL => {
                for door in DOORS {
                    ctx.open_close_instance_door(instance_id, door, true);
                }
                for group in [
                    "hall_no_prime_01",
                    "Left_second_rooms_in_the_first_hall",
                    "Right_second_rooms_in_the_first_hall",
                    "hall_no_prime_02",
                    "Left_first_rooms_in_the_first_hall",
                    "Right_first_rooms_in_the_first_hall",
                ] {
                    ctx.spawn_npcs_group(instance_id, group, false, false);
                }
                let now = shared_zone::now();
                if shared_zone::is_friday_from(now, 22) {
                    self.change_status(ctx, instance_id, ANDREAS_BOSS);
                } else {
                    shared_zone::create_task(
                        ctx,
                        TASK_SPAWN_ANDREAS,
                        instance_id,
                        Weekly::Friday22,
                        now,
                    );
                }
                if shared_zone::is_friday_from(now, 18) {
                    Self::action_for_elite_monsters(ctx, instance_id, true, true);
                } else {
                    Self::action_for_elite_monsters(ctx, instance_id, true, false);
                    shared_zone::create_task(
                        ctx,
                        TASK_SPAWN_ELITE_01,
                        instance_id,
                        Weekly::Friday18,
                        now,
                    );
                }
                if shared_zone::is_friday_from(now, 22) {
                    Self::action_for_elite_monsters(ctx, instance_id, false, true);
                } else {
                    Self::action_for_elite_monsters(ctx, instance_id, false, false);
                    shared_zone::create_task(
                        ctx,
                        TASK_SPAWN_ELITE_02,
                        instance_id,
                        Weekly::Friday22,
                        now,
                    );
                }
                shared_zone::create_task(ctx, TASK_END_ZONE, instance_id, Weekly::Saturday, now);
            }
            CLOSED => {
                for player in ctx.instance_players(instance_id) {
                    ctx.eject_player(instance_id, player);
                }
                for door in DOORS {
                    ctx.open_close_instance_door(instance_id, door, false);
                }
                for group in CLOSING_DESPAWNS {
                    ctx.despawn_instance_group(instance_id, group);
                }
                ctx.set_instance_param(instance_id, VARIABLE_ELITE_MONSTER_SPAWNED_01, 0);
                ctx.set_instance_param(instance_id, VARIABLE_ELITE_MONSTER_SPAWNED_02, 0);
                ctx.set_instance_param(instance_id, VARIABLE_TRIOLS_REVALATION_USES, 0);
                ctx.world
                    .instances
                    .remove_var(instance_id, VARIABLE_PLAYERS_FIGHT_LIST);
                shared_zone::stop_task(ctx, TASK_END_ZONE, instance_id);
                shared_zone::stop_task(ctx, VARIABLE_ANDREAS_BOSS_THINK_TASK, instance_id);
                shared_zone::stop_task(ctx, TASK_SPAWN_ELITE_01, instance_id);
                shared_zone::stop_task(ctx, TASK_SPAWN_ELITE_02, instance_id);
                shared_zone::create_task(
                    ctx,
                    TASK_START_ZONE,
                    instance_id,
                    Weekly::Monday,
                    shared_zone::now(),
                );
            }
            ANDREAS_BOSS => {
                ctx.spawn_npcs_group(instance_id, "ESCORT", false, false);
                let group = if ctx.world.roll(2) == 0 {
                    "BLOODY_ADREAS"
                } else {
                    "NORMAL_ADREAS"
                };
                ctx.spawn_npcs_group(instance_id, group, false, true);
            }
            _ => {}
        }
    }
}
