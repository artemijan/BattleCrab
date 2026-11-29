//! `instances/ContinuedRaidBattle`: the Continued Raid event's boss run
//! (template 2000).
//!
//! - Beiron (34195, standing in town during the event) sends a party or
//!   command channel in, a GM alone, or a lone player.
//! - Inside, Zaken, Queen Ant, Orfen and Core wait in their lairs. Each kill
//!   raises the stage and opens the next portal. A portal's zone takes a
//!   player to the next boss, and Core's to the final boss.
//! - One second after Core dies the final boss comes: Glakias (70%) or Baium.
//!   Its death brings Beiron to that spot and finishes the instance.
//! - Beiron inside gives the day's trial item for the final boss fought
//!   (Baium 97784, Glakias 97786) and sends a player back out.
//! - Ten minutes after Zaken appears, a run that hasn't reached the final
//!   boss is finished.
//! - The "Time left" window shows the instance's remaining time minus the ten
//!   minutes kept for the final boss, until the final boss is dead.
//!
//! # Java quirks kept
//!
//! - Every group member is entered wherever they stand. One too far from
//!   Beiron only gets the leader a "Player X must go closer to Parme." line,
//!   and a lone player "You must go closer to Parme.".
//! - The final-boss roll's `< 60`, `< 20`, `< 15` and `< 10` branches sit
//!   behind `< 70`, so Behemoth, Dreadful Glakias, Immortal Baium and
//!   Ultimate Behemoth never come, and the Behemoth trial item (97785) is
//!   never given.
//! - The screen lines on each kill are commented out in Java, so none show.
//! - The kill list misses Ultimate Behemoth.
//! - The ten-minute check rides Zaken's body, so it stops when he dies and
//!   decays.
//! - The portal zones don't check the stage: walking into one before its
//!   boss dies moves the player on anyway. Core's zone before the final boss
//!   is chosen moves no one but still sends the window.
//! - `TELEPORT` sends the player to Java's `TOWN`, which for a player still
//!   in the instance is the instance's exit: back where they entered.
//! - Any `EVENT_PORTALCOLOR` (15987) anywhere gets display effect 1 when it
//!   appears.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const TRIAL_BAMIUM: i32 = 97784;
const TRIAL_BEHEMOTH: i32 = 97785;
const TRIAL_GLAKIAS: i32 = 97786;

const BEIRON: i32 = 34195;
const BAIUM: i32 = 18913;
const IMMORTAL_BAIUM: i32 = 18914;
const BEHEMOTH: i32 = 18916;
const GLAKIAS: i32 = 18827;
const GLAKIAS_DREADFUL: i32 = 18838;
const ZAKEN: i32 = 18909;
const QEEN_ANT: i32 = 18910;
const ORFEN: i32 = 18911;
const CORE: i32 = 18912;
const EVENT_PORTALCOLOR: i32 = 15987;

const TO_QUEEN_ANT_LOCATION: (i32, i32, i32) = (-21612, 183106, -5724);
const TO_ORFEN_LOCATION: (i32, i32, i32) = (45217, 17127, -4398);
const TO_CORE_LOCATION: (i32, i32, i32) = (17721, 110395, -6657);
const TO_BAIUM_LOCATION: (i32, i32, i32) = (115432, 16396, 10077);
const TO_BEHEMOTH_LOCATION: (i32, i32, i32) = (153698, 121570, -3809);
const TO_GLAKIAS_LOCATION: (i32, i32, i32) = (114715, -114123, -11207);

const ZAKEN_PORTAL_ENTER: &str = "zaken_portal_enter";
const QEEN_ANT_PORTAL_ENTER: &str = "queen_ant_portal_enter";
const ORFEN_PORTAL_ENTER: &str = "orfen_portal_enter";
const CORE_PORTAL_ENTER: &str = "core_portal_enter";

const BOSS_COMBAT_LIMIT: u64 = 600_000;
const TEMPLATE_ID: i32 = 2000;

/// `NpcStringId.TIME_LEFT`.
const TIME_LEFT: i32 = 1811302;

const STAGE: &str = "continued_raid_stage";
const FINAL_LOC: &str = "finalLoc";
const RUNNING: &str = "Continued_Raid_Running";
/// The delayed window's timer, followed by the instance id.
const UI_EVENT: &str = "UI_EVENT ";

/// `ENTER`.
fn enter(ctx: &mut QuestCtx) {
    let (player, npc) = (ctx.player, ctx.npc);
    if let Some(party_members) = ctx.party_members() {
        let members = ctx.command_channel().map_or(party_members, |(_, cc)| cc);
        for member in members {
            if !crate::geo::distance::inside_radius_3d(ctx.world, member, npc, 1000.0) {
                let name =
                    crate::game_loop::helpers::player_name(ctx.world, member).unwrap_or_default();
                crate::game_loop::helpers::send_message_to_player(
                    ctx.world,
                    player,
                    &format!("Player {name} must go closer to Parme."),
                );
            }
            ctx.enter_instance_of(member, TEMPLATE_ID);
        }
    } else if crate::game_loop::helpers::is_gm(ctx.world, player) {
        ctx.enter_instance_of(player, TEMPLATE_ID);
        crate::game_loop::helpers::send_message_to_player(
            ctx.world,
            player,
            "SYS: You have entered as GM/Admin to Continued Raid.",
        );
    } else {
        if !crate::geo::distance::inside_radius_3d(ctx.world, player, npc, 1000.0) {
            crate::game_loop::helpers::send_message_to_player(
                ctx.world,
                player,
                "You must go closer to Parme.",
            );
        }
        ctx.enter_instance_of(player, TEMPLATE_ID);
    }
}

/// `REWARD`.
fn reward(ctx: &mut QuestCtx) {
    let player = ctx.player;
    let claimed = crate::game_loop::helpers::player_var(
        ctx.world,
        player,
        crate::scripts::long_time_events::DAILY_CONTINUED_RAID_GET_REWARD,
    )
    .is_some_and(|v| v.eq_ignore_ascii_case("true"));
    if claimed {
        crate::game_loop::helpers::send_message_to_player(
            ctx.world,
            player,
            "You claimed the item.",
        );
        return;
    }
    let instance = ctx.player_instance();
    if instance == 0 {
        return;
    }
    let item = match ctx.instance_param(instance, FINAL_LOC) {
        1 => TRIAL_BAMIUM,
        2 => TRIAL_GLAKIAS,
        _ => TRIAL_BEHEMOTH,
    };
    if let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player) {
        crate::game_loop::character::inventory::give_item_with_earned_message(
            ctx.world, client, player, item, 1,
        );
    }
    crate::game_loop::helpers::set_player_var(
        ctx.world,
        player,
        crate::scripts::long_time_events::DAILY_CONTINUED_RAID_GET_REWARD,
        "true",
    );
}

/// `getRemainingTime`: in seconds, less the final boss's ten minutes until
/// it is dead.
fn remaining_time(ctx: &QuestCtx, instance: i32) -> i32 {
    let seconds =
        (crate::game_loop::space::instances::remaining_ms(ctx.world, instance) / 1000) as i32;
    if ctx.instance_param(instance, STAGE) <= 4 {
        seconds - 600
    } else {
        seconds
    }
}

fn send_time_left(ctx: &QuestCtx, player: i32, seconds: i32) {
    crate::game_loop::helpers::send_to_player(
        ctx.world,
        player,
        crate::network::server_packets::ex_send_ui_event(
            player, false, false, seconds, 0, TIME_LEFT,
        ),
    );
}

/// `instances/ContinuedRaidBattle/ContinuedRaidBattle`.
pub struct ContinuedRaidBattle;

impl QuestScript for ContinuedRaidBattle {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ContinuedRaidBattle"
    }
    fn html_dir(&self) -> &'static str {
        "instances/ContinuedRaidBattle"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[BEIRON]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[BEIRON]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[EVENT_PORTALCOLOR, ZAKEN]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[EVENT_PORTALCOLOR]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            ZAKEN,
            QEEN_ANT,
            ORFEN,
            CORE,
            BAIUM,
            IMMORTAL_BAIUM,
            BEHEMOTH,
            GLAKIAS,
            GLAKIAS_DREADFUL,
        ]
    }
    fn enter_zone_names(&self) -> &[&'static str] {
        &[
            ZAKEN_PORTAL_ENTER,
            QEEN_ANT_PORTAL_ENTER,
            ORFEN_PORTAL_ENTER,
            CORE_PORTAL_ENTER,
        ]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_instance() != 0 {
            return Some("34195-1.htm".to_string());
        }
        Some(format!("{}.htm", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc_id != BEIRON {
            return None;
        }
        match event {
            "ENTER" => enter(ctx),
            "TELEPORT" => {
                if ctx.player_instance() != 0 {
                    crate::game_loop::space::instances::exit(ctx.world, ctx.player);
                }
            }
            "REWARD" => reward(ctx),
            _ => {}
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some(instance) = event.strip_prefix(UI_EVENT) {
            // `sendUIEventWithDelay`: only while still in that instance.
            let instance: i32 = instance.parse().unwrap_or(0);
            let player = ctx.player;
            if player != 0 && instance != 0 && ctx.player_instance() == instance {
                let seconds = remaining_time(ctx, instance);
                send_time_left(ctx, player, seconds);
            }
            return;
        }
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        match event {
            "FINAL_BOSS" => {
                if ctx.world.roll(100) < 70 {
                    ctx.add_spawn(
                        GLAKIAS,
                        (114713, -114799, -11209, 16145),
                        false,
                        0,
                        instance,
                    );
                    ctx.set_instance_param(instance, FINAL_LOC, 2);
                } else {
                    ctx.add_spawn(BAIUM, (115740, 17146, 10075, 37604), false, 0, instance);
                    ctx.set_instance_param(instance, FINAL_LOC, 1);
                }
                ctx.spawn_instance_group(instance, "Stage4_Core_portal");
            }
            "CHECK_TIME" => {
                let stage = ctx.instance_param(instance, STAGE);
                if remaining_time(ctx, instance) <= 600 && stage <= 3 {
                    let delay = ctx.world.cfg.general.instance_finish_time_min;
                    ctx.finish_instance(instance, delay);
                }
            }
            _ => {}
        }
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, zone_id: i32) {
        let player = ctx.player;
        if player == 0 {
            return;
        }
        let instance = ctx.player_instance();
        if instance == 0 {
            return;
        }
        let Some(name) = ctx
            .world
            .data
            .zone_data
            .by_id(zone_id)
            .map(|z| z.name.clone())
        else {
            return;
        };
        let destination = match name.as_str() {
            ZAKEN_PORTAL_ENTER => Some(TO_QUEEN_ANT_LOCATION),
            QEEN_ANT_PORTAL_ENTER => Some(TO_ORFEN_LOCATION),
            ORFEN_PORTAL_ENTER => Some(TO_CORE_LOCATION),
            CORE_PORTAL_ENTER => match ctx.instance_param(instance, FINAL_LOC) {
                1 => Some(TO_BAIUM_LOCATION),
                2 => Some(TO_GLAKIAS_LOCATION),
                3 => Some(TO_BEHEMOTH_LOCATION),
                _ => None,
            },
            _ => None,
        };
        if let Some((x, y, z)) = destination {
            crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
        }
        ctx.add_timer(&format!("{UI_EVENT}{instance}"), 1000, 0, player);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        let (npc, killer) = (ctx.npc, ctx.player);
        let stage = ctx.instance_param(instance, STAGE);
        ctx.set_instance_param(instance, STAGE, stage + 1);
        match ctx.npc_id {
            ZAKEN => {
                ctx.spawn_instance_group(instance, "Stage1_zaken_portal");
            }
            QEEN_ANT => {
                ctx.spawn_instance_group(instance, "Stage2_QueenAnt_portal");
            }
            ORFEN => {
                ctx.spawn_instance_group(instance, "Stage3_Orfen_portal");
            }
            CORE => ctx.start_quest_timer_for("FINAL_BOSS", 1000, npc, killer, false),
            BAIUM | IMMORTAL_BAIUM => {
                ctx.spawn_instance_group(instance, "beiron_baium_reward");
            }
            BEHEMOTH => {
                ctx.spawn_instance_group(instance, "beiron_behemoth_reward");
            }
            GLAKIAS | GLAKIAS_DREADFUL => {
                ctx.spawn_instance_group(instance, "beiron_glakias_reward");
            }
            _ => {}
        }
        if stage == 4 {
            let delay = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(instance, delay);
        }
        if killer != 0 {
            send_time_left(ctx, killer, 0);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == ZAKEN {
            ctx.start_quest_timer_for("CHECK_TIME", BOSS_COMBAT_LIMIT, npc, 0, false);
        }
        if ctx.npc_id == EVENT_PORTALCOLOR {
            ctx.npc_set_display_effect(npc, 1);
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player == 0 {
            return;
        }
        let instance = ctx.player_instance();
        if instance == 0 {
            return;
        }
        if ctx.instance_param(instance, STAGE) >= 1 {
            let npc = ctx.npc;
            ctx.npc_set_display_effect(npc, 1);
        }
    }

    fn on_instance_created(&self, ctx: &mut QuestCtx, instance_id: i32) {
        ctx.set_instance_param(instance_id, FINAL_LOC, 0);
        ctx.set_instance_param(instance_id, STAGE, 0);
        ctx.set_instance_param(instance_id, RUNNING, 1);
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32) {
        if crate::game_loop::space::instances::remaining_ms(ctx.world, instance_id) > 0
            && ctx.instance_param(instance_id, RUNNING) != 0
        {
            let seconds = remaining_time(ctx, instance_id);
            let player = ctx.player;
            send_time_left(ctx, player, seconds);
        }
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, _instance_id: i32) {
        ctx.send_ui_event(false, false, 0, 0, TIME_LEFT);
    }
}
