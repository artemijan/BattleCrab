//! `instances/MonsterArena`: the clans' Monster Arena (template 192).
//!
//! - Koldrut Jay (34169) sends a clan leader's command channel in when the
//!   clan is level 3 or more and every member of the channel belongs to it.
//!   A clan member whose channel already has an arena with room (under 40)
//!   is taken back to its Arena Machine instead, with the clock if it runs.
//! - The machine greets after 10 seconds. A minute in, the 30-minute clock
//!   starts and the clan's next boss comes (`boss_<progress>`, the progress
//!   held per clan in the global variables, starting at 1 and capped at 17
//!   on entry).
//! - Each boss killed raises the stage and the clan's progress, and lays out
//!   the supplies for a minute. The fifth finishes the arena; before it the
//!   next boss comes a minute later.
//! - A supply box opens once for one player of level 40 or more (one box a
//!   minute per player): a Battle Box by progress, and 1% chances at a Valor
//!   Box or a ticket.
//! - At login, a clan whose progress is past 4 gives its members Clan
//!   Exuberance (1867) at level progress / 5, unstored. Leaving the clan
//!   takes it away.
//!
//! # Java quirks kept
//!
//! - Battle Boxes 1 and 2 are the same item (90913), as are 3 and 4 (90914).
//! - The rare rewards are rolled one after another, each only if the one
//!   before missed.
//! - `remove_supplies` is started with `startQuestTimer`, so a boss killed
//!   while one is pending does not move it: the second set of boxes goes
//!   with the first set's minute.
//! - The pages Koldrut's buttons name are returned for any of the script's
//!   NPCs; `34169.htm` and `34169-02.htm` to `34169-04.htm` do not exist.
//!
//! Not kept: Java keys the opened-a-box minute by the `Player` object, so a
//! relog clears it. Here it is keyed by the character.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::upkeep::global_vars::{self, MONSTER_ARENA_VARIABLE};
use crate::network::server_packets;
use crate::world::World;
use std::collections::HashMap;

const KOLDRUT_JAY: i32 = 34169;
const MACHINE: i32 = 30203;
const SUPPLIES: i32 = 30204;
const BOSSES: [i32; 25] = [
    25794, 25795, 25796, 25797, 25798, 25799, 25800, 25801, 25802, 25803, 25804, 25805, 25806,
    25807, 25808, 25809, 25810, 25811, 25812, 25813, 25834, 25835, 25836, 25837, 25838,
];

const BATTLE_BOX_1: i32 = 90913;
const BATTLE_BOX_2: i32 = 90913;
const BATTLE_BOX_3: i32 = 90914;
const BATTLE_BOX_4: i32 = 90914;
const VALOR_BOX: i32 = 90915;
const TICKET_M: i32 = 90946;
const TICKET_H: i32 = 90947;

const CLAN_EXUBERANCE: i32 = 1867;
const TEMPLATE_ID: i32 = 192;

/// `NpcStringId.TIME_LEFT`.
const TIME_LEFT: i32 = 1811302;
/// `NpcStringId.WELCOME_TO_THE_ARENA_TEST_YOUR_CLAN_S_STRENGTH`.
const WELCOME: i32 = 1803666;
/// `NpcStringId.HMM_NOT_BAD_2`.
const NOT_BAD: i32 = 1803665;

const PAGES: [&str; 11] = [
    "34169.htm",
    "34169-01.htm",
    "34169-02.htm",
    "34169-03.htm",
    "34169-04.htm",
    "30202-01.htm",
    "30202-02.htm",
    "30202-03.htm",
    "30202-04.htm",
    "30202-05.htm",
    "30203-01.htm",
];

/// `REWARDED_PLAYERS`: when each character may open a box again.
#[derive(Debug, Default)]
pub struct MonsterArenaState {
    pub rewarded_until: HashMap<i32, i64>,
}

fn progress_key(clan_id: i32) -> String {
    format!("{MONSTER_ARENA_VARIABLE}{clan_id}")
}

fn progress(world: &World, clan_id: i32, default: i64) -> i64 {
    global_vars::get_i64(world, &progress_key(clan_id), default)
}

fn clan_id_of(world: &World, player: i32) -> i32 {
    crate::game_loop::helpers::player(world, player).map_or(0, |p| p.clan_id)
}

fn message(ctx: &QuestCtx, text: &str) {
    if let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, ctx.player) {
        crate::game_loop::helpers::send_message(ctx.world, client, text);
    }
}

fn time_left(player: i32, seconds: i32) -> Vec<u8> {
    server_packets::ex_send_ui_event(player, false, false, seconds, 0, TIME_LEFT)
}

/// `teleToLocation(machine, true, world)`.
fn teleport_to_machine(ctx: &mut QuestCtx, instance: i32, machine: i32) {
    let Some((x, y, z, _)) = ctx.npc_location(machine) else {
        return;
    };
    let offset = ctx.world.cfg.character.max_offset_on_teleport;
    let mut to = (x, y, z);
    if offset > 0 {
        to.0 += ctx.world.roll(2 * offset + 1) - offset;
        to.1 += ctx.world.roll(2 * offset + 1) - offset;
    }
    let player = ctx.player;
    if crate::game_loop::helpers::instance_of(ctx.world, player) == instance {
        crate::game_loop::combat::death::teleport_player(ctx.world, player, to.0, to.1, to.2);
    } else {
        crate::game_loop::space::instances::enter_at(ctx.world, player, instance, Some(to));
    }
}

/// `enter_monster_arena`.
fn enter(ctx: &mut QuestCtx) -> Option<String> {
    let player = ctx.player;
    let clan_id = clan_id_of(ctx.world, player);
    let channel = ctx.command_channel();
    // A member whose channel holds an arena with room goes back to it.
    if clan_id != 0
        && let Some((_, members)) = &channel
    {
        for &member in members {
            let instance = crate::game_loop::helpers::instance_of(ctx.world, member);
            let Some(world) = ctx.world.instances.get(instance) else {
                continue;
            };
            if world.template_id == TEMPLATE_ID
                && world.members.len() < 40
                && clan_id_of(ctx.world, member) == clan_id
            {
                let machine = ctx.instance_npc(instance, MACHINE)?;
                teleport_to_machine(ctx, instance, machine);
                let status = ctx.instance_status(instance);
                if status > 0 && status < 5 {
                    let remaining =
                        crate::game_loop::space::instances::remaining_ms(ctx.world, instance);
                    crate::game_loop::helpers::send_to_player(
                        ctx.world,
                        player,
                        time_left(player, (remaining / 1000) as i32),
                    );
                }
                return None;
            }
        }
    }
    let clan = ctx
        .world
        .clans
        .get(&clan_id)
        .map(|c| (c.leader_id, c.level));
    let Some((leader_id, level)) = clan else {
        return Some("30202-03.htm".to_string());
    };
    let Some((_, members)) = channel else {
        return Some("30202-03.htm".to_string());
    };
    if leader_id != player {
        return Some("30202-03.htm".to_string());
    }
    if level < 3 {
        message(ctx, "Your clan must be at least level 3.");
        return None;
    }
    if members.iter().any(|&m| clan_id_of(ctx.world, m) != clan_id) {
        message(
            ctx,
            "Your command channel must be consisted only by clan members.",
        );
        return None;
    }
    ctx.enter_instance(TEMPLATE_ID);
    let instance = ctx.player_instance();
    if instance == 0 {
        return None;
    }
    let machine = ctx.instance_npc(instance, MACHINE)?;
    ctx.set_npc_script_value_of(machine, clan_id);
    if progress(ctx.world, clan_id, -1) == -1 {
        global_vars::set(ctx.world, &progress_key(clan_id), 1);
    }
    if progress(ctx.world, clan_id, 0) > 17 {
        global_vars::set(ctx.world, &progress_key(clan_id), 17);
    }
    ctx.start_quest_timer_for("machine_talk", 10_000, machine, 0, false);
    ctx.start_quest_timer_for("start_countdown", 60_000, machine, 0, false);
    ctx.start_quest_timer_for("next_spawn", 60_000, machine, 0, false);
    None
}

/// `supply_reward`.
fn supply_reward(ctx: &mut QuestCtx) {
    let (npc, player) = (ctx.npc, ctx.player);
    let instance = ctx.npc_instance();
    let now = ctx.world.now_millis();
    let rewarded = ctx
        .world
        .monster_arena
        .rewarded_until
        .get(&player)
        .is_some_and(|&until| until > now);
    let level = crate::game_loop::helpers::level_of(ctx.world, player).unwrap_or(0);
    if instance == 0 || level <= 39 || rewarded || ctx.npc_script_value_of(npc) != 0 {
        return;
    }
    ctx.set_npc_script_value_of(npc, 1);
    ctx.npc_do_die(npc, npc);
    ctx.world
        .monster_arena
        .rewarded_until
        .insert(player, now + 60_000);
    let clan_id = ctx
        .instance_npc(instance, MACHINE)
        .map_or(0, |m| ctx.npc_script_value_of(m));
    let box_id = match progress(ctx.world, clan_id, 0) {
        p if p > 16 => BATTLE_BOX_4,
        p if p > 11 => BATTLE_BOX_3,
        p if p > 6 => BATTLE_BOX_2,
        _ => BATTLE_BOX_1,
    };
    ctx.give_items(box_id, 1);
    if ctx.world.roll(100) < 1 {
        ctx.give_items(VALOR_BOX, 1);
    } else if ctx.world.roll(100) < 1 {
        ctx.give_items(TICKET_M, 1);
    } else if ctx.world.roll(100) < 1 {
        ctx.give_items(TICKET_H, 1);
    }
}

/// The login listener.
fn on_login(ctx: &mut QuestCtx) {
    let player = ctx.player;
    let clan_id = clan_id_of(ctx.world, player);
    if !ctx.world.clans.contains_key(&clan_id) {
        crate::game_loop::skills::remove_unstored_or_known_skill(
            ctx.world,
            player,
            CLAN_EXUBERANCE,
        );
        return;
    }
    let stage = progress(ctx.world, clan_id, 0);
    if stage > 4 {
        crate::game_loop::skills::add_unstored_skill(
            ctx.world,
            player,
            CLAN_EXUBERANCE,
            (stage / 5) as i32,
        );
        crate::game_loop::stats::passive_skills::recompute_conditioned_passives(ctx.world, player);
    }
}

/// The `ON_PLAYER_CLAN_LEFT` listener, for a member who is online.
pub(crate) fn on_player_clan_left(world: &mut World, player: i32) {
    crate::game_loop::skills::remove_unstored_or_known_skill(world, player, CLAN_EXUBERANCE);
}

/// `instances/MonsterArena/MonsterArena`.
pub struct MonsterArena;

impl QuestScript for MonsterArena {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "MonsterArena"
    }
    fn html_dir(&self) -> &'static str {
        "instances/MonsterArena"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KOLDRUT_JAY, MACHINE, SUPPLIES]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KOLDRUT_JAY, MACHINE, SUPPLIES]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[KOLDRUT_JAY, MACHINE, SUPPLIES]
    }
    fn kill_npcs(&self) -> &[i32] {
        &BOSSES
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

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if PAGES.contains(&event) {
            return Some(event.to_string());
        }
        match event {
            "enter_monster_arena" if ctx.npc_id == KOLDRUT_JAY => enter(ctx),
            "supply_reward" if ctx.npc_id == SUPPLIES => {
                supply_reward(ctx);
                None
            }
            _ => None,
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        match event {
            "machine_talk" => ctx.npc_say_of(npc, WELCOME),
            "start_countdown" => {
                ctx.set_instance_status(instance, 1);
                for player in ctx.instance_players(instance) {
                    crate::game_loop::helpers::send_to_player(
                        ctx.world,
                        player,
                        time_left(player, 1800),
                    );
                }
            }
            "next_spawn" => {
                let clan_id = ctx.npc_script_value_of(npc);
                let stage = progress(ctx.world, clan_id, 0);
                ctx.spawn_instance_group(instance, &format!("boss_{stage}"));
            }
            "remove_supplies" => {
                for oid in ctx.instance_alive_npcs(instance, SUPPLIES) {
                    ctx.delete_npc_of(oid);
                }
            }
            _ => {}
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}-01.htm", ctx.npc_id))
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        on_login(ctx);
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, _instance_id: i32) {
        let player = ctx.player;
        crate::game_loop::helpers::send_to_player(ctx.world, player, time_left(player, 0));
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        let status = ctx.instance_status(instance) + 1;
        ctx.set_instance_status(instance, status);
        let Some(machine) = ctx.instance_npc(instance, MACHINE) else {
            return;
        };
        ctx.npc_say_of(machine, NOT_BAD);
        let clan_id = ctx.npc_script_value_of(machine);
        let next = progress(ctx.world, clan_id, 0) + 1;
        global_vars::set(ctx.world, &progress_key(clan_id), next);
        ctx.spawn_instance_group(instance, "supplies");
        ctx.start_quest_timer_for("remove_supplies", 60_000, machine, 0, false);
        if status < 5 {
            ctx.start_quest_timer_for("next_spawn", 60_000, machine, 0, false);
        } else {
            for player in ctx.instance_players(instance) {
                crate::game_loop::helpers::send_to_player(ctx.world, player, time_left(player, 0));
            }
            let delay = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(instance, delay);
        }
    }
}
