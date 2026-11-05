//! `instances/ValakasTemple`: the Temple of Valakas (template 230) and its
//! four helper scripts, `DummyIfrit`, `TombStone`, `ValakasHermit` and
//! `ValakasTempleTeleport`.
//!
//! - Parme (34258) sends in a command channel of 15 to 100, every member
//!   level 76, free to enter and in no other instance; a GM with their party.
//! - The temple runs on its status:
//!   1. Save the hermit: the monsters around him, on him from the start.
//!      Killing them all (status 2) brings the center gate and its
//!      observation device.
//!   2. The device's death (3): the gate's monsters, six seconds later. Their
//!      kills (4) bring the center Ifrit.
//!   3. The Ifrit's death (5): the left and right gates and their devices,
//!      each device's death letting its gate's monsters out after six
//!      seconds. A monster's death (6) brings the tomb's gate and device.
//!   4. The tomb device's death (7): the tomb's monsters, six seconds later.
//!      The Sealed Tombstone's chains break at 66% and 33%, and at 50% the
//!      tomb's Ifrit comes. Its death (8) brings the hermit and a still Ifrit.
//!   5. A player within 400 of that Ifrit (9) lights the players' circle;
//!      fifteen seconds later (10) the boss circle lights, every player is
//!      put on a random clone spot and the clones come showing them.
//!      Fifteen seconds after that the Ifrit and circles go, and fifteen
//!      more open the boss door and bring the last Ifrit, its monsters
//!      fifteen seconds behind. Its death (11) brings the hermit and finishes
//!      the temple.
//! - The last Ifrit holds at 1 HP until hit at half health, when there is a
//!   15% chance of a Blazing Dragon.
//!
//! # Java quirks kept
//!
//! - `NPC_CENTER_MONSTERS` is the last line's `count` of the center gate
//!   group plus one (5), so the sixth kill from that group, not the
//!   twentieth, brings the Ifrit; the `_02` group's kills don't count.
//! - At status 5 any monster's death moves on, gate or not.
//! - A device killed outside its status (the center one after 2, the side
//!   ones, the tomb one before 6) lets out the right gate's monsters unless
//!   it is the left one.
//! - The tombstone's chains and the tomb Ifrit go by the exact HP percent a
//!   hit leaves (66, 50, 33), so a hit past one misses it and each hit
//!   landing on 50 brings another Ifrit. Hits before status 7 only root it.
//!   Its death moves on at any status.
//! - The tombstone's device is the last one spawned in the instance; the
//!   tombstone's death with none throws, leaving the status as it was.
//! - A GM's party enters whatever its size; a GM alone, alone. The channel
//!   checks send their message to every member and show the "no channel"
//!   page; a member's failure stops the others.
//! - Every clone spot is drawn at random per player, so players can share
//!   one. Only the first eight players (seven clones) get a clone.
//! - The clones' names are set in Java but their template doesn't send a
//!   server-side name, so the client shows the player only through the clone
//!   id.
//! - The hermit's last page offers `Script Supplies supply_reward`, a script
//!   that doesn't exist.
//! - The hermit's first talk outside the temple shows nothing.
//!
//! Not kept:
//! - The Blazing Dragon's `addAttackerToAttackByList(attacker)` (the
//!   attacked-by list isn't modeled).

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::components::combat::Immobilized;
use crate::world::World;

const SAVE_HERMIT: i32 = 1;
const KILL_OBSERVATION_DEVICE_CENTER: i32 = 2;
const KILL_MONSTERS_CENTER: i32 = 3;
const KILL_IFRIT_CENTER: i32 = 4;
const KILL_LEFT_OR_RIGHT: i32 = 5;
const KILL_OBSERVATION_DEVICE_TOMB: i32 = 6;
const KILL_TOMB: i32 = 7;
const GOTO_DUMMY_IFRIT: i32 = 8;
const OPEN_GATE_TIMER: i32 = 9;
const KILL_LAST_IFRIT: i32 = 10;
const FINISH_INSTANCE: i32 = 11;

const LEFT_SPECTATOR: i32 = 1;
const TOMB_SPECTATOR: i32 = 3;

const TEMPLATE_ID: i32 = 230;
const EVENT_ID_PLAYER_CIRCLE: i32 = 24137770;
const EVENT_ID_BOSS_CIRCLE: i32 = 24138880;
const BOSS_DOOR_ID: i32 = 24130002;
const IS_REMOVED_EVENTS: &str = "IS_REMOVED_EVENTS";
const KILL_COUNT_VAR: &str = "KillCount";
const NPC_CENTER_MONSTERS: &str = "NPC_CENTER_MONSTERS";

const OBSERVATION_DEVICE: i32 = 18730;
const HUGE_IFRIT: i32 = 25964;
const LAST_IFRIT: i32 = 25966;
const MONSTER_IDS: [i32; 5] = [22490, 22491, 22492, 22493, 22494];

/// `NpcStringId.OVER_HERE_PLEASE_HELP_ME`.
const OVER_HERE: i32 = 1804551;
/// `NpcStringId.WHO_YOU_ARE_HOW_DARE_YOU_INVADE_THE_TEMPLE_OF_THE_GREAT_VALAKAS`.
const WHO_YOU_ARE: i32 = 1804552;
/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;

const SEALED_TOMB_STONE: i32 = 18727;
const DUMMY_TOMB_STONE: i32 = 18728;
/// The instance parameter holding the tombstone's device (Java's static
/// `DUMMY_STONE_NPC` map).
const DUMMY_STONE_OID: &str = "DUMMY_STONE_OID";
const DUMMY_TOMB_STATE: &str = "DUMMY_TOMB_STATE";

const HERMIT: i32 = 34337;
const PARME: i32 = 34258;

fn in_temple(world: &World, oid: i32) -> i32 {
    let instance = crate::game_loop::helpers::instance_of(world, oid);
    let temple = world
        .instances
        .get(instance)
        .is_some_and(|i| i.template_id == TEMPLATE_ID);
    if temple { instance } else { 0 }
}

/// `sendMessageOnScreen`.
fn screen(ctx: &QuestCtx, instance: i32, npc_string: i32) {
    ctx.instance_screen_message_npc_string(instance, npc_string, TOP_CENTER, 10_000, true);
}

fn trigger_to_players(ctx: &QuestCtx, instance: i32, id: i32, on: bool) {
    crate::game_loop::space::instances::broadcast_to_instance(
        ctx.world,
        instance,
        &crate::network::enter_world::event_trigger(id, on),
    );
}

/// A delayed step of the instance (Java's `ThreadPool.schedule` lambdas).
fn later(ctx: &mut QuestCtx, step: &str, instance: i32, ms: u64) {
    ctx.add_timer(&format!("{step} {instance}"), ms, 0, 0);
}

/// `spawnGroup(name).get(0)` with its script value set.
fn spawn_first_with_value(ctx: &mut QuestCtx, instance: i32, group: &str, value: i32) {
    if let Some(&npc) = ctx.spawn_instance_group(instance, group).first() {
        ctx.set_npc_script_value_of(npc, value);
    }
}

fn set_immobilized(world: &mut World, npc: i32, on: bool) {
    if on {
        world.objects.add_components(&npc, Immobilized);
    } else {
        world.objects.remove_component::<Immobilized>(&npc);
    }
}

/// `setTenStatusForInstance`: the circles, the players on the clone spots
/// and the clones.
fn put_players_on_clones(ctx: &mut QuestCtx, instance: i32) {
    later(ctx, "REMOVE_EVENTS", instance, 15_000);
    trigger_to_players(ctx, instance, EVENT_ID_BOSS_CIRCLE, true);
    let mut players = ctx.instance_players(instance);
    // `Collections.shuffle`.
    for i in (1..players.len()).rev() {
        let j = ctx.world.roll(i as i32 + 1) as usize;
        players.swap(i, j);
    }
    let spots: Vec<(i32, i32, i32)> = ctx
        .world
        .data
        .instance_templates
        .get(TEMPLATE_ID)
        .map(|t| {
            t.groups
                .iter()
                .filter(|g| g.name.eq_ignore_ascii_case("clones"))
                .flat_map(|g| g.npcs.iter().map(|n| (n.x, n.y, n.z)))
                .collect()
        })
        .unwrap_or_default();
    if !spots.is_empty() {
        for &player in &players {
            let (x, y, z) = spots[ctx.world.roll(spots.len() as i32) as usize];
            crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
        }
    }
    let clones = ctx.spawn_instance_group(instance, "clones");
    for (counter, clone) in clones.into_iter().enumerate() {
        if counter >= players.len() || counter > 7 {
            break;
        }
        if let Some(n) = ctx
            .world
            .objects
            .get_component_mut::<crate::model::npc::Npc>(&clone)
        {
            n.clone_obj_id = players[counter];
        }
        ctx.npc_broadcast_info(clone);
    }
}

/// `instances/ValakasTemple/ValakasTemple`.
pub struct ValakasTemple;

impl QuestScript for ValakasTemple {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ValakasTemple"
    }
    fn html_dir(&self) -> &'static str {
        "instances/ValakasTemple"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            OBSERVATION_DEVICE,
            HUGE_IFRIT,
            LAST_IFRIT,
            MONSTER_IDS[0],
            MONSTER_IDS[1],
            MONSTER_IDS[2],
            MONSTER_IDS[3],
            MONSTER_IDS[4],
        ]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_created(&self, ctx: &mut QuestCtx, instance_id: i32) {
        let template = ctx.world.data.instance_templates.get(TEMPLATE_ID).cloned();
        if let Some(template) = template
            && ctx.instance_param(instance_id, NPC_CENTER_MONSTERS) == 0
        {
            // Each line overwrites the last: the last line's count + 1.
            if let Some(group) = template
                .groups
                .iter()
                .find(|g| g.name.eq_ignore_ascii_case("monsters_from_gate_center"))
            {
                for line in &group.npcs {
                    ctx.set_instance_param(instance_id, NPC_CENTER_MONSTERS, line.count as i64 + 1);
                }
            }
        }
        ctx.set_instance_status(instance_id, SAVE_HERMIT);
        ctx.spawn_instance_group(instance_id, "tomb");
        let attackers = crate::game_loop::space::instances::npcs_of_group(
            ctx.world,
            instance_id,
            "hermit_attackers_01",
        );
        if attackers.is_empty() {
            return;
        }
        let hermit =
            crate::game_loop::space::instances::npcs_of_group(ctx.world, instance_id, "hermit_01")
                .first()
                .copied();
        if let Some(hermit) = hermit {
            for monster in attackers {
                ctx.npc_add_damage_hate(monster, hermit, 0.0, 1.0);
                ctx.npc_attack_desire(monster, hermit);
                crate::game_loop::npc::ai::set_attack_intention(ctx.world, monster);
            }
        }
        later(ctx, "HELP_ME", instance_id, 3000);
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance_id: i32, status: i32) {
        let instance = instance_id;
        match status {
            KILL_OBSERVATION_DEVICE_CENTER => {
                ctx.spawn_instance_group(instance, "gate_of_legion_center");
                ctx.spawn_instance_group(instance, "spectator_center");
            }
            KILL_MONSTERS_CENTER => {
                later(ctx, "SPAWN monsters_from_gate_center", instance, 6000);
                later(ctx, "SPAWN monsters_from_gate_center_02", instance, 6000);
            }
            KILL_IFRIT_CENTER => {
                ctx.spawn_instance_group(instance, "raid_boss_center");
                screen(ctx, instance, WHO_YOU_ARE);
            }
            KILL_LEFT_OR_RIGHT => {
                ctx.spawn_instance_group(instance, "gate_of_legion_left");
                spawn_first_with_value(ctx, instance, "spectator_left", LEFT_SPECTATOR);
                ctx.spawn_instance_group(instance, "gate_of_legion_right");
                spawn_first_with_value(ctx, instance, "spectator_right", 2);
            }
            KILL_OBSERVATION_DEVICE_TOMB => {
                spawn_first_with_value(ctx, instance, "spectator_tomb", TOMB_SPECTATOR);
                ctx.spawn_instance_group(instance, "gate_of_legion_tomb");
            }
            KILL_TOMB => later(ctx, "SPAWN monsters_from_gate_tomb", instance, 6000),
            GOTO_DUMMY_IFRIT => {
                if let Some(&dummy) = ctx.spawn_instance_group(instance, "dummy_ifrit").first() {
                    set_immobilized(ctx.world, dummy, true);
                }
                ctx.spawn_instance_group(instance, "hermit_02");
            }
            OPEN_GATE_TIMER => {
                trigger_to_players(ctx, instance, EVENT_ID_PLAYER_CIRCLE, true);
                later(ctx, "LAST_IFRIT", instance, 15_000);
            }
            KILL_LAST_IFRIT => put_players_on_clones(ctx, instance),
            FINISH_INSTANCE => {
                ctx.spawn_instance_group(instance, "hermit_03");
                let delay = ctx.world.cfg.general.instance_finish_time_min;
                ctx.finish_instance(instance, delay);
            }
            _ => {}
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some((step, instance)) = event.rsplit_once(' ') else {
            return;
        };
        let Ok(instance) = instance.parse::<i32>() else {
            return;
        };
        if ctx.world.instances.get(instance).is_none() {
            return;
        }
        if let Some(group) = step.strip_prefix("SPAWN ") {
            ctx.spawn_instance_group(instance, group);
            return;
        }
        match step {
            "HELP_ME" => screen(ctx, instance, OVER_HERE),
            "LAST_IFRIT" => ctx.set_instance_status(instance, KILL_LAST_IFRIT),
            // `removeEventsFromInstance`.
            "REMOVE_EVENTS" => {
                ctx.despawn_instance_group(instance, "dummy_ifrit");
                ctx.set_instance_param(instance, IS_REMOVED_EVENTS, 1);
                trigger_to_players(ctx, instance, EVENT_ID_PLAYER_CIRCLE, false);
                trigger_to_players(ctx, instance, EVENT_ID_BOSS_CIRCLE, false);
                later(ctx, "SPAWN_BOSS", instance, 15_000);
            }
            // `spawnBoss`.
            "SPAWN_BOSS" => {
                ctx.open_close_instance_door(instance, BOSS_DOOR_ID, true);
                ctx.spawn_instance_group(instance, "raid_boss_last");
                later(ctx, "SPAWN monsters_from_gate_last", instance, 15_000);
            }
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killer = ctx.player;
        if killer == 0 {
            return;
        }
        let instance = in_temple(ctx.world, killer);
        if instance == 0 {
            return;
        }
        let npc = ctx.npc;
        let status = ctx.instance_status(instance);
        match ctx.npc_id {
            OBSERVATION_DEVICE => {
                let value = ctx.npc_script_value_of(npc);
                if status == KILL_OBSERVATION_DEVICE_CENTER {
                    ctx.set_instance_status(instance, KILL_MONSTERS_CENTER);
                } else if status == KILL_OBSERVATION_DEVICE_TOMB && value == TOMB_SPECTATOR {
                    ctx.set_instance_status(instance, KILL_TOMB);
                } else {
                    // `spawnMonsterLeftOrRight`.
                    let group = if value == LEFT_SPECTATOR {
                        "monsters_from_gate_left"
                    } else {
                        "monsters_from_gate_right"
                    };
                    later(ctx, &format!("SPAWN {group}"), instance, 6000);
                }
            }
            HUGE_IFRIT => {
                if status == KILL_IFRIT_CENTER {
                    ctx.set_instance_status(instance, KILL_LEFT_OR_RIGHT);
                }
            }
            LAST_IFRIT => {
                if status == KILL_LAST_IFRIT {
                    ctx.set_instance_status(instance, FINISH_INSTANCE);
                }
            }
            _ => {
                if status == SAVE_HERMIT
                    && MONSTER_IDS
                        .iter()
                        .all(|&id| ctx.instance_alive_npcs(instance, id).is_empty())
                {
                    ctx.set_instance_status(instance, KILL_OBSERVATION_DEVICE_CENTER);
                } else if status == KILL_MONSTERS_CENTER {
                    let from_center =
                        crate::game_loop::space::instances::group_name_of(ctx.world, npc)
                            .is_some_and(|g| g.eq_ignore_ascii_case("monsters_from_gate_center"));
                    if from_center {
                        let count = ctx.instance_param(instance, KILL_COUNT_VAR);
                        if count == ctx.instance_param(instance, NPC_CENTER_MONSTERS) {
                            ctx.set_instance_status(instance, KILL_IFRIT_CENTER);
                        } else {
                            ctx.set_instance_param(instance, KILL_COUNT_VAR, count + 1);
                        }
                    }
                } else if status == KILL_LEFT_OR_RIGHT {
                    ctx.set_instance_status(instance, KILL_OBSERVATION_DEVICE_TOMB);
                }
            }
        }
    }

    /// `onCreatureTeleported`: back in the circles while they are lit.
    fn on_player_teleported(&self, ctx: &mut QuestCtx) {
        let player = ctx.player;
        let instance = in_temple(ctx.world, player);
        if instance == 0 {
            return;
        }
        if ctx.instance_status(instance) == KILL_LAST_IFRIT
            && ctx.instance_param(instance, IS_REMOVED_EVENTS) == 0
        {
            for id in [EVENT_ID_PLAYER_CIRCLE, EVENT_ID_BOSS_CIRCLE] {
                crate::game_loop::helpers::send_to_player(
                    ctx.world,
                    player,
                    crate::network::enter_world::event_trigger(id, true),
                );
            }
        }
    }
}

/// `instances/ValakasTemple/DummyIfrit`: the Ifrit standing still at status
/// 8, and its undying fight later.
pub struct DummyIfrit;

impl QuestScript for DummyIfrit {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DummyIfrit"
    }
    fn html_dir(&self) -> &'static str {
        "instances/ValakasTemple"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[LAST_IFRIT]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[LAST_IFRIT]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let instance = in_temple(ctx.world, npc);
        if instance == 0 {
            return;
        }
        if ctx.instance_status(instance) == GOTO_DUMMY_IFRIT {
            set_immobilized(ctx.world, npc, true);
            ctx.start_quest_timer_for("CHECK_STATUS", 10_000, npc, 0, false);
        } else {
            set_immobilized(ctx.world, npc, false);
            ctx.set_npc_undying(npc, true);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        let npc = ctx.npc;
        let instance = in_temple(ctx.world, npc);
        if instance == 0 || ctx.instance_status(instance) != GOTO_DUMMY_IFRIT {
            return;
        }
        if ctx.visible_players(npc, 400).is_empty() {
            ctx.start_quest_timer_for("CHECK_STATUS", 2000, npc, 0, false);
        } else {
            ctx.set_instance_status(instance, OPEN_GATE_TIMER);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let instance = in_temple(ctx.world, npc);
        if instance == 0 {
            return;
        }
        let undying = ctx
            .world
            .objects
            .get_component::<crate::model::components::player::AdminFlags>(&npc)
            .is_some_and(|f| f.undying);
        if undying && ctx.current_hp_percent(npc) <= 50 {
            ctx.set_npc_undying(npc, false);
            if ctx.world.roll(100) < 15 {
                ctx.spawn_instance_group(instance, "blazzing_dragon");
            }
        }
    }
}

/// `instances/ValakasTemple/TombStone/TombStone`: the Sealed Tombstone and
/// its chained device.
pub struct TombStone;

impl QuestScript for TombStone {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TombStone"
    }
    fn html_dir(&self) -> &'static str {
        "instances/ValakasTemple/TombStone"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[DUMMY_TOMB_STONE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[SEALED_TOMB_STONE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SEALED_TOMB_STONE]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let instance = in_temple(ctx.world, npc);
        if instance == 0 {
            return;
        }
        ctx.npc_set_display_effect(npc, 0);
        ctx.set_npc_undying(npc, true);
        crate::game_loop::helpers::update_admin_flags(ctx.world, npc, |f| f.untargetable = true);
        set_immobilized(ctx.world, npc, true);
        ctx.set_instance_param(instance, DUMMY_STONE_OID, npc as i64);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let instance = in_temple(ctx.world, npc);
        if instance == 0 {
            return;
        }
        if ctx.instance_status(instance) != KILL_TOMB {
            set_immobilized(ctx.world, npc, true);
            return;
        }
        let dummy = ctx.instance_param(instance, DUMMY_STONE_OID) as i32;
        match ctx.current_hp_percent(npc) {
            66 => {
                ctx.npc_set_display_effect(dummy, 1);
                ctx.set_instance_param(instance, DUMMY_TOMB_STATE, 1);
            }
            50 => {
                ctx.spawn_instance_group(instance, "raid_boss_tomb");
            }
            33 => {
                ctx.npc_set_display_effect(dummy, 2);
                ctx.set_instance_param(instance, DUMMY_TOMB_STATE, 2);
            }
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let instance = in_temple(ctx.world, npc);
        if instance == 0 {
            return;
        }
        let dummy = ctx.instance_param(instance, DUMMY_STONE_OID) as i32;
        if dummy == 0 {
            return;
        }
        ctx.set_instance_param(instance, DUMMY_STONE_OID, 0);
        ctx.npc_set_display_effect(dummy, 3);
        ctx.delete_npc_of(dummy);
        ctx.set_instance_param(instance, DUMMY_TOMB_STATE, 3);
        ctx.set_instance_status(instance, GOTO_DUMMY_IFRIT);
    }
}

/// `instances/ValakasTemple/ValakasHermit/ValakasHermit`: the hermit's page
/// by the group he came with.
pub struct ValakasHermit;

impl QuestScript for ValakasHermit {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ValakasHermit"
    }
    fn html_dir(&self) -> &'static str {
        "instances/ValakasTemple/ValakasHermit"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[HERMIT]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[HERMIT]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if in_temple(ctx.world, npc) == 0 {
            return;
        }
        let group_id = crate::game_loop::space::instances::group_name_of(ctx.world, npc)
            .and_then(|g| g.replace("hermit_", "").parse::<i32>().ok());
        if let Some(id) = group_id {
            ctx.set_npc_script_value_of(npc, id);
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let npc = ctx.npc;
        if in_temple(ctx.world, npc) == 0 {
            return None;
        }
        Some(format!("{HERMIT}-0{}.htm", ctx.npc_script_value_of(npc)))
    }
}

/// `checkInstanceStatus`: the first entry check a player fails.
fn instance_status_message(ctx: &mut QuestCtx, player: i32) -> Option<i16> {
    use crate::network::server_packets::sm_ids;
    if crate::game_loop::helpers::level_of(ctx.world, player).unwrap_or(0) < 76 {
        return Some(sm_ids::C1_S_LEVEL_DOES_NOT_CORRESPOND_TO_THE_REQUIREMENTS_FOR_ENTRY);
    }
    let now = commons::util::now_millis();
    if now < crate::game_loop::space::instances::instance_time(ctx.world, player, TEMPLATE_ID) {
        return Some(sm_ids::C1_CANNOT_ENTER_YET);
    }
    if crate::game_loop::helpers::instance_of(ctx.world, player) != 0 {
        return Some(sm_ids::YOU_CANNOT_ENTER_AS_C1_IS_IN_ANOTHER_INSTANCE_ZONE);
    }
    None
}

/// `checkRequirementsForEnter`: who goes in, or `None` (the "no channel"
/// page).
fn who_enters(ctx: &mut QuestCtx) -> Option<Vec<i32>> {
    use crate::network::server_packets::{SmParam, sm_ids};
    let player = ctx.player;
    if crate::game_loop::helpers::is_gm(ctx.world, player) {
        return Some(ctx.party_members().unwrap_or_else(|| vec![player]));
    }
    let Some((_, members)) = ctx.command_channel() else {
        ctx.send_sm(sm_ids::COMMAND_CHANNEL_INQUIRY);
        return None;
    };
    if members.len() < 15 || members.len() > 100 {
        for &m in &members {
            crate::game_loop::helpers::send_sm_bare_to_player(
                ctx.world,
                m,
                sm_ids::YOU_CANNOT_ENTER_DUE_TO_THE_PARTY_HAVING_EXCEEDED_THE_LIMIT,
            );
        }
        return None;
    }
    for &member in &members {
        if let Some(id) = instance_status_message(ctx, member) {
            let name = crate::game_loop::helpers::player_name_or_empty(ctx.world, member);
            for &m in &members {
                crate::game_loop::helpers::send_sm_to_player(
                    ctx.world,
                    m,
                    id,
                    &[SmParam::Text(name.clone())],
                );
            }
            return None;
        }
    }
    Some(members)
}

/// `instances/ValakasTemple/Teleporter/ValakasTempleTeleport`: Parme's
/// temple pages and the entry.
pub struct ValakasTempleTeleport;

impl QuestScript for ValakasTempleTeleport {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ValakasTempleTeleport"
    }
    fn html_dir(&self) -> &'static str {
        "instances/ValakasTemple/Teleporter"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PARME]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc_id != PARME {
            return None;
        }
        match event {
            "VALAKAS_TEMPLE_ENTER_HTML" => Some(format!("{PARME}-01.htm")),
            "VALAKAS_TEMPLE_SHOW_INFO" => Some(format!("{PARME}-02.htm")),
            "VALAKAS_TEMPLE_SHOW_DEFAULT_PAGE" => crate::data::htm_cache::read_htm_for(
                ctx.world,
                ctx.player,
                format!("{}data/html/default/{PARME}.htm", ctx.world.data.root),
            ),
            "VALAKAS_TEMPLE_ENTER_TO_INSTANCE" => {
                let Some(members) = who_enters(ctx) else {
                    return Some(format!("{PARME}-no_cc.htm"));
                };
                for member in members {
                    ctx.enter_instance_of(member, TEMPLATE_ID);
                }
                None
            }
            _ => None,
        }
    }
}
