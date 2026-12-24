//! Nornil's Garden (instance 231) — port of
//! `dist/game/data/scripts/instances/NornilsGarden/NornilsGarden.java`: three
//! halls of Boz generators and the clones they make, then Spicula Zero.
//!
//! F220: the garden could not be finished. The checks that open the second
//! and third doors hung on the generator that had just been destroyed, and
//! went with its remains after seven seconds, before their first run at
//! fifteen and ten; here they hang on Spicula Zero. And the first generator
//! could be destroyed from afar, before it had seen anybody and made a clone.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;
use crate::model::components::space::InstanceDoorOpen;
use crate::network::server_packets::{SmParam, sm_ids, system_message_with};

const TEMPLATE: i32 = 231;

const BOZ_CORE: i32 = 33781;
const SPICULA_ZERO: i32 = 25901;
const BOZ_1: i32 = 19298;
/// Four in the second hall, and two beside Spicula Zero.
const BOZ_2: i32 = 19305;
const BOZ_3: i32 = 19403;
const CLONES: [i32; 6] = [19299, 19300, 19301, 19302, 19303, 19304];

const DOOR_1: i32 = 16200015;
const DOOR_2: i32 = 16200016;
const DOOR_3: i32 = 16200201;

/// Dark Spheres, Wind, Thrust, Buster and Breath: the chance in a hundred,
/// and the part of his HP at which Spicula Zero starts to use it.
const ZERO_SKILLS: [((i32, i32), i32, f64); 5] = [
    ((15234, 1), 15, 0.95),
    ((15235, 1), 30, 0.75),
    ((15236, 1), 15, 0.50),
    ((15237, 1), 15, 0.25),
    ((15238, 1), 30, 0.10),
];

const STAGE_1: &str = "stage1";
const STAGE_1_AGAIN: &str = "stage1_1";
const STAGE_2: &str = "stage2";
const STAGE_3: &str = "stage3";
const CHECK_AGGRO: &str = "check_agrro";

pub struct NornilsGarden;

fn clones_alive(ctx: &QuestCtx, world: i32) -> bool {
    CLONES
        .iter()
        .any(|&id| !ctx.instance_alive_npcs(world, id).is_empty())
}

/// `world.getDoor(doorId).isOpen()`.
fn door_open(ctx: &QuestCtx, world: i32, door_id: i32) -> bool {
    let Some(door) = ctx.instance_door(world, door_id) else {
        return false;
    };
    let state = ctx.world.objects.get_component::<InstanceDoorOpen>(&door);
    state.is_some_and(|open| open.0)
}

impl QuestScript for NornilsGarden {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "NornilsGarden"
    }
    fn html_dir(&self) -> &'static str {
        "instances/NornilsGarden"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[BOZ_CORE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BOZ_CORE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[BOZ_CORE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[SPICULA_ZERO]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[BOZ_1, 19299, 19300, 19301, 19302, 19303, 19304]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SPICULA_ZERO, BOZ_1, BOZ_2, BOZ_3]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[BOZ_1]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("33781.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" && ctx.npc_id == BOZ_CORE {
            ctx.enter_instance(TEMPLATE);
        }
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == BOZ_1 {
            ctx.npc_set_targetable(npc, false);
            return;
        }
        ctx.npc_stay_put(npc);
        ctx.add_timer(CHECK_AGGRO, 1000, npc, 0);
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if ctx.npc_script_value() == 0
            && crate::game_loop::helpers::is_playable(ctx.world, creature)
        {
            ctx.set_npc_script_value(1);
            ctx.add_timer(STAGE_1, 3000, ctx.npc, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        match event {
            STAGE_1 => {
                ctx.spawn_instance_group(world, "wave_1");
                ctx.add_repeating_timer(STAGE_1_AGAIN, 20_000, npc, 0);
            }
            STAGE_1_AGAIN if !ctx.is_oid_dead(npc) && !clones_alive(ctx, world) => {
                ctx.spawn_instance_group(world, "wave_1");
                ctx.npc_set_targetable(npc, true);
            }
            STAGE_2 if !clones_alive(ctx, world) => {
                ctx.cancel_timer(STAGE_2, npc, 0);
                ctx.open_close_instance_door(world, DOOR_2, true);
                ctx.spawn_instance_group(world, "wave_3");
            }
            STAGE_3 if !clones_alive(ctx, world) => {
                ctx.cancel_timer(STAGE_3, npc, 0);
                ctx.open_close_instance_door(world, DOOR_3, true);
            }
            // Java stops the chase once the third door is open.
            CHECK_AGGRO
                if !ctx.is_oid_dead(npc)
                    && !crate::game_loop::client::user_commands::in_combat(ctx.world, npc)
                    && !door_open(ctx, world, DOOR_3) =>
            {
                for player in ctx.visible_players(npc, 1500) {
                    ctx.npc_set_running(npc);
                    ctx.npc_add_damage_hate(npc, player, 0.0, 99_999.0);
                    ctx.npc_attack_desire(npc, player);
                }
                ctx.add_timer(CHECK_AGGRO, 1000, npc, 0);
            }
            _ => {}
        }
    }

    /// The door shuts behind whoever attacks Spicula Zero.
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) == TEMPLATE {
            ctx.open_close_instance_door(world, DOOR_3, false);
        }
        let casting = ctx
            .world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&npc);
        if casting || ctx.player == 0 || ctx.is_oid_dead(ctx.player) {
            return;
        }
        let hp = ctx.hp_fraction_of(npc);
        for (skill, chance, below) in ZERO_SKILLS {
            if ctx.roll(100) < chance && hp <= below {
                ctx.npc_do_cast(npc, ctx.player, skill);
                return;
            }
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        let zero = ctx.instance_npc(world, SPICULA_ZERO).unwrap_or(0);
        match (ctx.instance_status(world), ctx.npc_id) {
            (0, BOZ_1) => {
                ctx.cancel_timer(STAGE_1_AGAIN, ctx.npc, 0);
                ctx.open_close_instance_door(world, DOOR_1, true);
                ctx.set_instance_status(world, 1);
            }
            (status @ 1..=4, BOZ_2) => {
                if ctx.instance_alive_npcs(world, BOZ_2).len() as i32 >= 7 - status {
                    return;
                }
                ctx.spawn_instance_group(world, &format!("wave_2_{status}"));
                ctx.set_instance_status(world, status + 1);
                if status == 4 {
                    ctx.add_repeating_timer(STAGE_2, 15_000, zero, 0);
                }
            }
            (5, BOZ_3) => {
                ctx.add_repeating_timer(STAGE_3, 10_000, zero, 0);
                ctx.set_instance_status(world, 6);
            }
            (6, SPICULA_ZERO) => {
                for boz in ctx.instance_alive_npcs(world, BOZ_2) {
                    ctx.npc_do_die(boz, 0);
                }
                ctx.spawn_instance_group(world, "wave_4");
                let minutes = ctx.world.cfg.general.instance_finish_time_min;
                ctx.finish_instance(world, minutes);
                let sm = system_message_with(
                    sm_ids::THIS_DUNGEON_WILL_EXPIRE_IN_S1_MIN_YOU_WILL_BE_FORCED_OUT_OF_THE_DUNGEON_WHEN_THE_TIME_EXPIRES,
                    &[SmParam::Int(minutes)],
                );
                instances::broadcast_to_instance(ctx.world, world, &sm);
            }
            _ => {}
        }
    }
}
