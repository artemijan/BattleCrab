//! `instances/WaterTemple`: the Legend of the Water Temple event's temple
//! (template 2008).
//!
//! - Adella (34456, the event's NPC) sends a party or command channel in,
//!   every member within 1000 of her, a GM alone, or a lone player within
//!   1000.
//! - On creation the temple is at stage 1 and Aos (34464) walks in asking
//!   for help. Ten seconds later the "remaining time" window opens, the first
//!   floor's monsters come and Aos leaves.
//! - Each kill on a floor has a 5% chance to flood it: the flood's event
//!   trigger, a line on screen (none on the third floor), an earthquake, the
//!   floor's monsters gone and the next floor's in. The third floor's flood
//!   brings, four seconds later, Elle (20%) or Aber on the top floor.
//! - The final boss's death gives everyone who hit it its reward (Aber
//!   101259, Elle 101260), finishes the temple and brings Anida (34463).
//! - Erosion Priests, whenever they come, go for every player inside.
//!
//! # Java quirks kept
//!
//! - Every kill on the first two floors switches that floor's water zone on,
//!   flood or not, and the third floor's switches on with its flood.
//! - The kill roll is made before the stage is checked, so kills on a floor
//!   already flooded still roll.
//! - The priests' timer rides the killed guardian's body, so it stops when
//!   the corpse decays. The priests come again only while none stands, dead
//!   or alive.
//! - Aos and Anida show no page (their first-talk handler returns nothing),
//!   so `RESUME_POSITION` is never offered; as written, it moves a player to
//!   the second or third floor, or out of the temple.
//! - Entering sets `isOutside` false before reading it, so the "resume"
//!   window, its Aos and its recursion never happen.
//! - A lone player too far is told to go closer to Jio.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets;

const WATER_SLIME: i32 = 19109;
const TROOP_CHIEFT: i32 = 19108;
const BREATH_WATER: i32 = 19111;
const UNDINE: i32 = 19110;
const EROSION_PRIEST: i32 = 19114;
const TEMPLE_GUARDIAN_WARRIOR: i32 = 19112;
const TEMPLE_GUARDIAN_WIZARD: i32 = 19113;
const ABER: i32 = 19115;
const ELLE: i32 = 19116;
const AOS: i32 = 34464;
const ANIDA: i32 = 34463;
/// `events/LegendOfTheWaterTemple`'s Adella, whose page offers the entry.
const ADELLA: i32 = 34456;

const FLOOD_CHANCE: i32 = 5;
const PLUS_BOSS_CHANCE: i32 = 20;

const FLOOD_STAGE_1: i32 = 22250130;
const FLOOD_STAGE_2: i32 = 22250132;
const FLOOD_STAGE_3: i32 = 22250134;
const FLOOD_STAGE_FINAL_FLOOR_1: i32 = 22250144;
const FLOOD_STAGE_FINAL_FLOOR_2: i32 = 22250146;

const TELEPORT_STAGE_2: (i32, i32, i32) = (71101, 242498, -8425);
const TELEPORT_STAGE_3: (i32, i32, i32) = (72944, 242782, -7651);
const TELEPORT_OUTSIDE: (i32, i32, i32) = (83763, 147184, -3404);

const WATER_ZONE_1: &str = "Water Temple 1";
const WATER_ZONE_2: &str = "Water Temple 2";
const WATER_ZONE_3: &str = "Water Temple 3";

const TEMPLATE_ID: i32 = 2008;

/// `NpcStringId.WATER_TEMPLE_S_REMAINING_TIME`.
const REMAINING_TIME: i32 = 1805350;
/// `NpcStringId.PLEASE_KILL_THE_MONSTERS_THAT_THREATEN_OUR_MOTHER_TREE`.
const THREATEN_OUR_MOTHER_TREE: i32 = 1805339;
/// `NpcStringId.GODDESS_OF_WATER_ELLE_APPEARS`.
const ELLE_APPEARS: i32 = 1805349;
/// `NpcStringId.EVA_S_ADEPT_ABER_APPEARS`.
const ABER_APPEARS: i32 = 1805348;
/// `NpcStringId.PLEASE_KILL_THE_MONSTERS_THAT_ARE_TRYING_TO_STEAL_THE_WATER_ENERGY_AND_HELP_ME_CLEAR_THIS_PLACE`.
const STEAL_THE_WATER_ENERGY: i32 = 1805346;
/// `NpcStringId.TO_THE_UPPER_LEVEL_WHERE_MONSTERS_SEEKING_THE_WATER_SPIRIT_S_POWER_DWELL`.
const TO_THE_UPPER_LEVEL: i32 = 1805427;
/// `NpcStringId.WHERE_MONSTERS_REVEAL_THEIR_TRUE_FACES`.
const TRUE_FACES: i32 = 1805428;
/// `ExShowScreenMessage.TOP_CENTER` and `BOTTOM_RIGHT`.
const TOP_CENTER: i32 = 2;
const BOTTOM_RIGHT: i32 = 8;

fn message(ctx: &QuestCtx, player: i32, text: &str) {
    if let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player) {
        crate::game_loop::helpers::send_message(ctx.world, client, text);
    }
}

fn within_1000(ctx: &QuestCtx, player: i32, npc: i32) -> bool {
    crate::geo::distance::distance_3d(ctx.world, player, npc).is_some_and(|d| d < 1000.0)
}

fn enter_instance(ctx: &mut QuestCtx, member: i32) {
    if member == ctx.player {
        ctx.enter_instance(TEMPLATE_ID);
    } else {
        crate::game_loop::space::instances::enter_instance(ctx.world, member, TEMPLATE_ID);
    }
}

/// `ENTER`.
fn enter(ctx: &mut QuestCtx) {
    let (player, npc) = (ctx.player, ctx.npc);
    if let Some(party_members) = ctx.party_members() {
        let members = ctx.command_channel().map_or(party_members, |(_, cc)| cc);
        for member in members {
            if !within_1000(ctx, member, npc) {
                let name =
                    crate::game_loop::helpers::player_name(ctx.world, member).unwrap_or_default();
                message(
                    ctx,
                    player,
                    &format!("Player {name} must go closer to Adella."),
                );
                break;
            }
            enter_instance(ctx, member);
        }
    } else if crate::game_loop::helpers::is_gm(ctx.world, player) {
        enter_instance(ctx, player);
        message(
            ctx,
            player,
            "SYS: You have entered as GM/Admin to Water Temple.",
        );
    } else {
        if !within_1000(ctx, player, npc) {
            message(ctx, player, "You must go closer to Jio.");
            return;
        }
        enter_instance(ctx, player);
    }
}

fn broadcast(ctx: &QuestCtx, instance: i32, packet: &[u8]) {
    crate::game_loop::space::instances::broadcast_to_instance(ctx.world, instance, packet);
}

fn trigger(ctx: &QuestCtx, instance: i32, id: i32) {
    broadcast(
        ctx,
        instance,
        &crate::network::enter_world::event_trigger(id, true),
    );
}

fn screen(ctx: &QuestCtx, instance: i32, id: i32, position: i32, effect: bool) {
    ctx.instance_screen_message_npc_string(instance, id, position, 10_000, effect);
}

/// `sendEarthquake`: each player's own, where they stand.
fn earthquake(ctx: &QuestCtx, instance: i32) {
    for player in ctx.instance_players(instance) {
        if let Some((x, y, z)) = crate::game_loop::space::position::pos_of(ctx.world, player) {
            crate::game_loop::helpers::send_to_player(
                ctx.world,
                player,
                server_packets::earthquake(x, y, z, 15, 5),
            );
        }
    }
}

/// `handleStage`.
#[allow(clippy::too_many_arguments)]
fn handle_stage(
    ctx: &mut QuestCtx,
    instance: i32,
    stage: i64,
    required: i64,
    flood: i32,
    despawn: &str,
    spawn: &str,
    line: i32,
) {
    if ctx.world.roll(100) < FLOOD_CHANCE && stage == required {
        trigger(ctx, instance, flood);
        screen(ctx, instance, line, BOTTOM_RIGHT, false);
        ctx.set_instance_param(instance, "stage", stage + 1);
        ctx.despawn_instance_group(instance, despawn);
        ctx.spawn_instance_group(instance, spawn);
        earthquake(ctx, instance);
    }
}

fn remaining_seconds(ctx: &QuestCtx, instance: i32) -> i32 {
    (crate::game_loop::space::instances::remaining_ms(ctx.world, instance) / 1000) as i32
}

/// `positionCheck`.
fn position_check(ctx: &mut QuestCtx, instance: i32) {
    let player = ctx.player;
    match ctx.instance_param(instance, "stage") {
        1 | 2 => {
            let (x, y, z) = TELEPORT_STAGE_2;
            crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
        }
        3 => {
            let (x, y, z) = TELEPORT_STAGE_3;
            crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
        }
        _ => crate::game_loop::space::instances::exit_to(ctx.world, player, TELEPORT_OUTSIDE),
    }
}

/// `rewardPlayersForBossKill`.
fn reward_attackers(ctx: &mut QuestCtx, instance: i32) {
    let reward = if ctx.npc_id == ABER { 101259 } else { 101260 };
    for player in ctx.instance_players(instance) {
        let key = format!("attackers_{player}");
        let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player) else {
            continue;
        };
        if ctx.instance_param(instance, &key) != 0 {
            crate::game_loop::character::inventory::give_item_with_earned_message(
                ctx.world, client, player, reward, 1,
            );
            ctx.set_instance_param(instance, &key, 0);
        }
    }
}

/// `instances/WaterTemple/WaterTemple`.
pub struct WaterTemple;

impl QuestScript for WaterTemple {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "WaterTemple"
    }
    fn html_dir(&self) -> &'static str {
        "instances/WaterTemple"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[AOS, ANIDA]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[EROSION_PRIEST]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[ABER, ELLE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            WATER_SLIME,
            TROOP_CHIEFT,
            BREATH_WATER,
            UNDINE,
            TEMPLE_GUARDIAN_WARRIOR,
            TEMPLE_GUARDIAN_WIZARD,
            ABER,
            ELLE,
        ]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "ENTER" if ctx.npc_id == ADELLA => enter(ctx),
            "RESUME_POSITION" if ctx.npc_id == AOS || ctx.npc_id == ANIDA => {
                let instance = ctx.npc_instance();
                if instance != 0 {
                    position_check(ctx, instance);
                }
            }
            _ => {}
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        match event {
            "EROSION_SPAWN" => {
                if ctx.instance_npc(instance, EROSION_PRIEST).is_none() {
                    ctx.spawn_instance_group(instance, "ErosionPriest");
                    ctx.start_quest_timer_for("EROSION_SPAWN", 80_000, npc, 0, false);
                }
            }
            "START_SPAWN" => {
                let seconds = remaining_seconds(ctx, instance);
                for player in ctx.instance_players(instance) {
                    crate::game_loop::helpers::send_to_player(
                        ctx.world,
                        player,
                        server_packets::ex_send_ui_event(
                            player,
                            false,
                            false,
                            seconds,
                            0,
                            REMAINING_TIME,
                        ),
                    );
                }
                screen(ctx, instance, THREATEN_OUR_MOTHER_TREE, TOP_CENTER, true);
                ctx.spawn_instance_group(instance, "Stage1");
                if ctx.instance_npc(instance, AOS).is_some() {
                    ctx.delete_npc_of(npc);
                }
            }
            "FINAL_BOSS" => {
                let (boss, line) = if ctx.world.roll(100) < PLUS_BOSS_CHANCE {
                    (ELLE, ELLE_APPEARS)
                } else {
                    (ABER, ABER_APPEARS)
                };
                screen(ctx, instance, line, TOP_CENTER, true);
                ctx.add_spawn(boss, (71796, 242611, -6918, 16145), false, 0, instance);
                trigger(ctx, instance, FLOOD_STAGE_FINAL_FLOOR_1);
                trigger(ctx, instance, FLOOD_STAGE_FINAL_FLOOR_2);
                ctx.start_quest_timer_for("EROSION_SPAWN", 50_000, npc, 0, false);
            }
            _ => {}
        }
    }

    fn on_instance_created(&self, ctx: &mut QuestCtx, instance_id: i32) {
        ctx.set_instance_param(instance_id, "stage", 1);
        let Some(aos) = ctx.add_spawn(AOS, (69000, 243368, -8734, 0), false, 0, instance_id) else {
            return;
        };
        ctx.npc_say_of(aos, STEAL_THE_WATER_ENERGY);
        ctx.npc_move_to(aos, (70441, 243470, -9179));
        ctx.start_quest_timer_for("START_SPAWN", 10_000, aos, 0, false);
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32) {
        let stage = ctx.instance_param(instance_id, "stage");
        ctx.set_instance_param(instance_id, "isOutside", 0);
        let triggers: &[i32] = match stage {
            2 => &[FLOOD_STAGE_1],
            3 => &[FLOOD_STAGE_2],
            4 => &[
                FLOOD_STAGE_3,
                FLOOD_STAGE_FINAL_FLOOR_1,
                FLOOD_STAGE_FINAL_FLOOR_2,
            ],
            _ => &[],
        };
        let player = ctx.player;
        for &id in triggers {
            crate::game_loop::helpers::send_to_player(
                ctx.world,
                player,
                crate::network::enter_world::event_trigger(id, true),
            );
        }
        // `sendResumeUi`: `isOutside` was just cleared, so nothing.
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, instance_id: i32) {
        ctx.send_ui_event(false, false, 0, 0, REMAINING_TIME);
        ctx.set_instance_param(instance_id, "isOutside", 1);
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        for player in ctx.instance_players(instance) {
            ctx.seed_npc_attack(npc, player);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        let attacker = ctx.player;
        if attacker != 0 && instance != 0 {
            ctx.set_instance_param(instance, &format!("attackers_{attacker}"), 1);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        let (npc, killer) = (ctx.npc, ctx.player);
        let stage = ctx.instance_param(instance, "stage");
        match ctx.npc_id {
            TROOP_CHIEFT | WATER_SLIME => {
                handle_stage(
                    ctx,
                    instance,
                    stage,
                    1,
                    FLOOD_STAGE_1,
                    "Stage1",
                    "Stage2",
                    TO_THE_UPPER_LEVEL,
                );
                crate::game_loop::space::zones::set_zone_enabled_in_instance_by_name(
                    ctx.world,
                    WATER_ZONE_1,
                    true,
                    instance,
                );
            }
            BREATH_WATER | UNDINE => {
                handle_stage(
                    ctx,
                    instance,
                    stage,
                    2,
                    FLOOD_STAGE_2,
                    "Stage2",
                    "Stage3",
                    TRUE_FACES,
                );
                crate::game_loop::space::zones::set_zone_enabled_in_instance_by_name(
                    ctx.world,
                    WATER_ZONE_2,
                    true,
                    instance,
                );
            }
            TEMPLE_GUARDIAN_WARRIOR | TEMPLE_GUARDIAN_WIZARD => {
                if ctx.world.roll(100) < FLOOD_CHANCE && stage == 3 {
                    trigger(ctx, instance, FLOOD_STAGE_3);
                    crate::game_loop::space::zones::set_zone_enabled_in_instance_by_name(
                        ctx.world,
                        WATER_ZONE_3,
                        true,
                        instance,
                    );
                    ctx.set_instance_param(instance, "stage", stage + 1);
                    ctx.despawn_instance_group(instance, "Stage3");
                    earthquake(ctx, instance);
                    ctx.start_quest_timer_for("FINAL_BOSS", 4000, npc, killer, false);
                }
            }
            _ => {
                reward_attackers(ctx, instance);
                let delay = ctx.world.cfg.general.instance_finish_time_min;
                ctx.finish_instance(instance, delay);
                ctx.add_spawn(ANIDA, (71242, 242569, -6922, 5826), false, 0, instance);
            }
        }
    }
}
