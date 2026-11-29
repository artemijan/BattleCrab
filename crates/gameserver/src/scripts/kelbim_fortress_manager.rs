//! Port of `instances/KelbimFortress/KelbimFortressManager.java` — the
//! shared Kelbim's Fortress (template 1020, hunting zone 27): a permanent
//! instance numbered 1020 built at load, open from Monday 00:00 to
//! Saturday 00:00, with Friday's elite hour at 18:00 and Kelbim at 22:00.
//!
//! The weekly tasks are script timers keyed by their Java task names and
//! the instance; replacing a timer is `createTask`'s stop-then-set.
//!
//! Java quirks kept:
//! - `onLoad` runs `onInstanceCreated` itself on top of the created event,
//!   so it runs twice; and since it opens the entrance doors (going
//!   `NORMAL`) before closing all six, the fortress starts with them shut.
//! - Closing respawns `hottime_mobs` (`actionForEliteMonsters(false)`).
//! - Closing does not stop `SPAWN_KELBIM`; the next opening replaces it.
//! - `isAvailableToEnter` is always true, and the enter check that would
//!   eject from a closed fortress is commented out.

use super::shared_zone::{self, Weekly};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const INSTANCE_TEMPLATE_ID: i32 = 1020;

pub const NORMAL: i32 = 1;
pub const CLOSED: i32 = 2;
pub const KELBIM_FIRST: i32 = 3;
pub const KELBIM_SECOND: i32 = 4;
pub const KELBIM_DEAD: i32 = 5;

pub const TASK_KELBIM_CHECK_STATUS: &str = "KELBIM_CHECK_STATUS";
pub const VARIABLE_KELBIM_GUARD_STATUS: &str = "KELBIM_GUARD_STATUS";
const VARIABLE_ELITE_MONSTER_SPAWNED: &str = "ELITE_MONSTER_SPAWNED";

const TASK_START_ZONE: &str = "ACTIVE_ZONE";
const TASK_END_ZONE: &str = "DE_ACTIVE_ZONE";
const TASK_SPAWN_ELITE: &str = "SPAWN_ELITE";
const TASK_SPAWN_KELBIM: &str = "SPAWN_KELBIM";

const ENTRANCE_DOORS: [i32; 2] = [18190002, 18190004];
const DOORS: [i32; 6] = [18190002, 18190004, 18190006, 18190008, 18190010, 18190012];

pub struct KelbimFortressManager;

impl KelbimFortressManager {
    /// `actionForEliteMonsters`: the elite hour swaps `hottime_mobs` out;
    /// its end brings them back.
    fn action_for_elite_monsters(ctx: &mut QuestCtx, instance_id: i32, spawn: bool) {
        if ctx.world.instances.get(instance_id).is_none() {
            return;
        }
        ctx.set_instance_param(
            instance_id,
            VARIABLE_ELITE_MONSTER_SPAWNED,
            i64::from(spawn),
        );
        if spawn {
            ctx.despawn_instance_group(instance_id, "hottime_mobs");
        } else {
            ctx.spawn_npcs_group(instance_id, "hottime_mobs", false, false);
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

impl QuestScript for KelbimFortressManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "KelbimFortressManager"
    }
    fn html_dir(&self) -> &'static str {
        "instances/KelbimFortress"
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
        for door in DOORS {
            ctx.open_close_instance_door(instance_id, door, false);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some((name, instance_id)) = shared_zone::task_of(event) else {
            return;
        };
        match name {
            TASK_START_ZONE => self.change_status(ctx, instance_id, NORMAL),
            TASK_END_ZONE => self.change_status(ctx, instance_id, CLOSED),
            TASK_SPAWN_KELBIM => self.change_status(ctx, instance_id, KELBIM_FIRST),
            TASK_SPAWN_ELITE => Self::action_for_elite_monsters(ctx, instance_id, true),
            _ => {}
        }
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance_id: i32, _status: i32) {
        match ctx.instance_status(instance_id) {
            NORMAL => {
                for door in ENTRANCE_DOORS {
                    ctx.open_close_instance_door(instance_id, door, true);
                }
                for group in [
                    "PortSpot_01",
                    "PortSpot_02",
                    "2_Floor",
                    "2_Floor_elite",
                    "3_Floor_elite",
                ] {
                    ctx.spawn_npcs_group(instance_id, group, false, false);
                }
                let now = shared_zone::now();
                if shared_zone::is_friday_from(now, 22) {
                    self.change_status(ctx, instance_id, KELBIM_FIRST);
                } else {
                    shared_zone::create_task(
                        ctx,
                        TASK_SPAWN_KELBIM,
                        instance_id,
                        Weekly::Friday22,
                        now,
                    );
                }
                if shared_zone::is_friday_from(now, 18) {
                    Self::action_for_elite_monsters(ctx, instance_id, true);
                } else {
                    shared_zone::create_task(
                        ctx,
                        TASK_SPAWN_ELITE,
                        instance_id,
                        Weekly::Friday18,
                        now,
                    );
                }
                shared_zone::create_task(ctx, TASK_END_ZONE, instance_id, Weekly::Saturday, now);
            }
            CLOSED => {
                for player in ctx.instance_players(instance_id) {
                    ctx.eject_player(instance_id, player);
                }
                Self::action_for_elite_monsters(ctx, instance_id, false);
                for group in [
                    "PortSpot_01",
                    "PortSpot_02",
                    "2_Floor",
                    "2_Floor_elite",
                    "3_Floor_elite",
                    "KELBIM_01",
                    "KELBIM_02",
                ] {
                    ctx.despawn_instance_group(instance_id, group);
                }
                for index in 1..=7 {
                    ctx.despawn_instance_group(instance_id, &format!("KELBIM_01_GUARD_0{index}"));
                    ctx.despawn_instance_group(instance_id, &format!("KELBIM_02_GUARD_0{index}"));
                }
                ctx.world
                    .instances
                    .remove_var(instance_id, VARIABLE_KELBIM_GUARD_STATUS);
                shared_zone::stop_task(ctx, TASK_END_ZONE, instance_id);
                shared_zone::stop_task(ctx, TASK_KELBIM_CHECK_STATUS, instance_id);
                shared_zone::stop_task(ctx, TASK_SPAWN_ELITE, instance_id);
                shared_zone::create_task(
                    ctx,
                    TASK_START_ZONE,
                    instance_id,
                    Weekly::Monday,
                    shared_zone::now(),
                );
            }
            KELBIM_FIRST | KELBIM_SECOND => {
                shared_zone::stop_task(ctx, TASK_KELBIM_CHECK_STATUS, instance_id);
                for door in ENTRANCE_DOORS {
                    ctx.open_close_instance_door(instance_id, door, true);
                }
            }
            KELBIM_DEAD => {
                shared_zone::stop_task(ctx, TASK_KELBIM_CHECK_STATUS, instance_id);
                for door in DOORS {
                    ctx.open_close_instance_door(instance_id, door, false);
                }
            }
            _ => {}
        }
    }
}
