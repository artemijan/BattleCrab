//! `instances/ClanDungeon`: the clans' Bandit Stronghold (template 235).
//!
//! - Koldrut Jay (34169, offering it on the Monster Arena's page) sends a
//!   level-3 clan's leader in with a command channel of that clan's members.
//! - The first talk to Langdre (34219) inside starts the run: a line a
//!   second later, then the "Time left" window at 20 minutes, the dungeon's
//!   bandits four seconds after that, all coming for the player who talked,
//!   and the ranking's 60 points a minute to the group's leader. The
//!   dungeon is the second one when that player stands in
//!   `fg_authority_thz`, else the first.
//! - Every 30 bandits killed bring the dungeon back, with a 70% chance of
//!   its treasure, all coming for the killer.
//! - Ten minutes in, the bandits leave and the dungeon's boss comes.
//! - The boss's death, when the group's leader holds a Clan Dungeon Ranking
//!   Reward (99886), brings Andish (34423), who for 5 rewards brings Queen
//!   Ant or Orfen and for 10 their chaotic forms. A bonus boss's death
//!   finishes the dungeon. Without the reward the boss's death finishes it.
//! - Langdre or Andish send a player back out.
//!
//! # Java quirks kept
//!
//! - A clan leader whose channel already holds a dungeon of their clan with
//!   room only gets the window, and only while the dungeon's status is past
//!   0, which nothing sets; they are not sent in.
//! - Only the first dungeon has a treasure group, so the second never gets
//!   one, and only the first's boss comes with a screen line.
//! - The boss's death despawns the first dungeon's Langdre whichever dungeon
//!   it is, so the second keeps its Langdre beside Andish.
//! - Talking to Langdre while the run is starting (before the countdown's
//!   two seconds are up) starts it again for each new talker, with another
//!   ranking task (here a second talker's countdown re-arms the one ranking
//!   timer instead of adding one).
//! - `SPAWN` and `FINALBOSS` read the talker's instance, so they do nothing
//!   once that player has left it.
//! - A clanless player's `TELEPORT` throws in Java, so they stay inside.
//! - A bonus-boss request checks whether either boss of the pair is
//!   missing, and once one has come every later request says it has, of
//!   either kind.

use crate::game_loop::events::clan_dungeon::CLAN_DUNGEON_RANKING_REWARD;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::world::World;

const LANGDRE: i32 = 34219;
const ANDISH: i32 = 34423;
const BANDIT: i32 = 26078;
/// `MonsterArena`'s Koldrut Jay, whose page offers the entry.
const KOLDRUT_JAY: i32 = 34169;

/// Niurka and Radin.
const BOSSES: [i32; 2] = [18558, 26001];
const BONUS_BOSSES: [i32; 4] = [29230, 29231, 29235, 29172];
/// Queen Ant and Orfen.
const REGULAR_BOSSES: [i32; 2] = [29230, 29231];
/// Chaotic Orfen and Chaotic Queen Ant.
const SPECIAL_BOSSES: [i32; 2] = [29235, 29172];

const SELECTED_ZONE: &str = "SELECTED_ZONE_VAR";
const BANDIT_KILL_COUNT: &str = "BANDIT_KILL_COUNT";
const STAGE: &str = "clan_dungeon_stage";
const BONUS_BOSS_SPAWNED: &str = "bonus_boss_spawned";
/// The ranking task's timer, followed by the instance id.
const RANKING_POINTS: &str = "RANKING_POINTS ";

const BOSS_SPAWN_DELAY: u64 = 600_000;
const TEMPLATE_ID: i32 = 235;

/// `NpcStringId.TIME_LEFT`.
const TIME_LEFT: i32 = 1811302;
/// `NpcStringId.GET_READY_THE_MONSTERS_WILL_APPEAR_SHORTLY`.
const GET_READY: i32 = 1805474;
/// `NpcStringId.ONLY_THE_BRAVEST_CAN_GET_INTO_THE_BANDIT_STRONGHOLD`.
const ONLY_THE_BRAVEST: i32 = 1804205;
/// `NpcStringId.I_WON_T_FORGET_I_LL_BE_BACK`.
const I_LL_BE_BACK: i32 = 1804206;
/// `NpcStringId.OH_NOT_BAD`.
const OH_NOT_BAD: i32 = 1900007;
/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;

fn clan_id_of(world: &World, player: i32) -> i32 {
    crate::game_loop::helpers::player(world, player).map_or(0, |p| p.clan_id)
}

fn time_left(ctx: &QuestCtx, player: i32, seconds: i32) {
    crate::game_loop::helpers::send_to_player(
        ctx.world,
        player,
        crate::network::server_packets::ex_send_ui_event(
            player, false, false, seconds, 0, TIME_LEFT,
        ),
    );
}

/// `player.getCommandChannel()`'s leader, else the party's, else the player
/// when a GM.
fn group_leader(ctx: &QuestCtx, player: i32) -> Option<i32> {
    ctx.group_leader_of(player)
        .or_else(|| crate::game_loop::helpers::is_gm(ctx.world, player).then_some(player))
}

/// `setRunning`, `addDamageHate(player, 1, 999)` and the attack intention
/// for every living attackable of the instance.
fn all_attack(ctx: &mut QuestCtx, instance: i32, player: i32) {
    for mob in ctx.instance_all_alive_npcs(instance) {
        if !ctx.npc_is_attackable_class(mob) {
            continue;
        }
        ctx.npc_set_running(mob);
        ctx.npc_add_damage_hate(mob, player, 1.0, 999.0);
        crate::game_loop::npc::ai::set_attack_intention(ctx.world, mob);
    }
}

/// `ENTER`.
fn enter(ctx: &mut QuestCtx) -> Option<String> {
    let player = ctx.player;
    let clan_id = clan_id_of(ctx.world, player);
    let clan = ctx
        .world
        .clans
        .get(&clan_id)
        .map(|c| (c.leader_id, c.level));
    let channel = ctx.command_channel();
    if let (Some((leader_id, _)), Some((_, members))) = (clan, &channel)
        && leader_id == player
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
                if ctx.instance_status(instance) > 0 {
                    let remaining =
                        crate::game_loop::space::instances::remaining_ms(ctx.world, instance);
                    time_left(ctx, player, (remaining / 1000) as i32);
                }
                return None;
            }
        }
    }
    if !crate::game_loop::helpers::is_gm(ctx.world, player) {
        let Some((leader_id, level)) = clan else {
            return Some("no-cc.htm".to_string());
        };
        let Some((_, members)) = channel else {
            return Some("no-cc.htm".to_string());
        };
        if leader_id != player {
            return Some("no-cc.htm".to_string());
        }
        if level < 3 {
            crate::game_loop::helpers::send_message_to_player(
                ctx.world,
                player,
                "Your clan must be at least level 3.",
            );
            return Some("no-cc.htm".to_string());
        }
        if members.iter().any(|&m| clan_id_of(ctx.world, m) != clan_id) {
            crate::game_loop::helpers::send_message_to_player(
                ctx.world,
                player,
                "Your command channel must be consisted only by clan members.",
            );
            return Some("no-cc.htm".to_string());
        }
    }
    ctx.enter_instance_of(player, TEMPLATE_ID);
    None
}

/// `BONUS_FINALBOSS_REGULAR` and `BONUS_FINALBOSS_SPECIAL`.
fn bonus_boss(
    ctx: &mut QuestCtx,
    pair: [i32; 2],
    fee: i64,
    spawned_line: &str,
    page: &str,
) -> Option<String> {
    let instance = ctx.player_instance();
    if instance == 0 {
        return None;
    }
    let player = ctx.player;
    if ctx.instance_param(instance, BONUS_BOSS_SPAWNED) != 0 {
        crate::game_loop::helpers::send_message_to_player(ctx.world, player, spawned_line);
        return Some(page.to_string());
    }
    if pair
        .iter()
        .any(|&id| ctx.instance_alive_npcs(instance, id).is_empty())
    {
        let paid = ctx.client_id != 0
            && crate::game_loop::character::inventory::destroy_item_by_item_id(
                ctx.world,
                ctx.client_id,
                player,
                CLAN_DUNGEON_RANKING_REWARD,
                fee,
                true,
            );
        if paid {
            let boss = pair[ctx.world.roll(2) as usize];
            let at = if ctx.instance_param(instance, SELECTED_ZONE) == 1 {
                (82925, -15859, -1897, 32767)
            } else {
                (-50599, 83216, -5133, 25443)
            };
            ctx.add_spawn(boss, at, false, 0, instance);
            ctx.set_instance_param(instance, BONUS_BOSS_SPAWNED, 1);
        } else {
            crate::game_loop::helpers::send_message_to_player(
                ctx.world,
                player,
                "Insufficient Items",
            );
        }
    }
    Some(page.to_string())
}

/// `HandleRankingPoints`' task: 60 points to the leader of the first player
/// in a group (or a GM).
fn ranking_points(ctx: &mut QuestCtx, instance: i32) {
    let leader = ctx
        .instance_players(instance)
        .into_iter()
        .find_map(|p| group_leader(ctx, p));
    if let Some(leader) = leader {
        crate::game_loop::events::clan_dungeon::add_points_for_player(ctx.world, leader, 60);
    }
}

/// `instances/ClanDungeon/ClanDungeon`.
pub struct ClanDungeon;

impl QuestScript for ClanDungeon {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ClanDungeon"
    }
    fn html_dir(&self) -> &'static str {
        "instances/ClanDungeon"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LANGDRE, ANDISH]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LANGDRE, ANDISH]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[LANGDRE, ANDISH]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            BOSSES[0],
            BOSSES[1],
            BANDIT,
            BONUS_BOSSES[0],
            BONUS_BOSSES[1],
            BONUS_BOSSES[2],
            BONUS_BOSSES[3],
        ]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let instance = ctx.player_instance();
        if instance == 0 {
            return None;
        }
        let stage = ctx.instance_param(instance, STAGE);
        if stage == 1 {
            return Some("34219.htm".to_string());
        }
        if stage == 3 || crate::game_loop::space::instances::remaining_ms(ctx.world, instance) <= 0
        {
            return Some("34219-1.htm".to_string());
        }
        if stage == 4 {
            return Some("34423-1.htm".to_string());
        }
        let (npc, player) = (ctx.npc, ctx.player);
        ctx.start_quest_timer_for("LANGDRE_TALK", 1000, npc, 0, false);
        ctx.start_quest_timer_for("START_COUNTDOWN", 2000, npc, player, false);
        let in_authority =
            crate::game_loop::space::zones::players_in_zone_named(ctx.world, "fg_authority_thz")
                .contains(&player);
        ctx.set_instance_param(instance, SELECTED_ZONE, if in_authority { 2 } else { 1 });
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "ENTER" if ctx.npc_id == KOLDRUT_JAY => enter(ctx),
            "BONUS" if ctx.npc_id == ANDISH => Some("34423-2.htm".to_string()),
            "BONUS_FINALBOSS_REGULAR" if ctx.npc_id == ANDISH => bonus_boss(
                ctx,
                REGULAR_BOSSES,
                5,
                "Boss has already been spawned.",
                "normal.htm",
            ),
            "BONUS_FINALBOSS_SPECIAL" if ctx.npc_id == ANDISH => bonus_boss(
                ctx,
                SPECIAL_BOSSES,
                10,
                "Special boss has already been spawned.",
                "hard.htm",
            ),
            "TELEPORT" if ctx.npc_id == LANGDRE || ctx.npc_id == ANDISH => {
                if ctx.player_instance() != 0 && clan_id_of(ctx.world, ctx.player) != 0 {
                    crate::game_loop::space::instances::exit(ctx.world, ctx.player);
                }
                None
            }
            _ => None,
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some(instance) = event.strip_prefix(RANKING_POINTS) {
            let instance: i32 = instance.parse().unwrap_or(0);
            ranking_points(ctx, instance);
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        match event {
            "LANGDRE_TALK" => {
                if ctx.npc_instance() != 0 {
                    ctx.npc_say_of(npc, GET_READY);
                }
            }
            "START_COUNTDOWN" => {
                let instance = ctx.npc_instance();
                if instance == 0 {
                    return;
                }
                ctx.set_instance_param(instance, STAGE, 1);
                for p in ctx.instance_players(instance) {
                    time_left(ctx, p, 1200);
                }
                ctx.start_quest_timer_for("SPAWN", 4000, npc, player, false);
                ctx.start_quest_timer_for("FINALBOSS", BOSS_SPAWN_DELAY, npc, player, false);
                ctx.add_repeating_timer(&format!("{RANKING_POINTS}{instance}"), 60_000, 0, 0);
            }
            "SPAWN" => {
                let instance = ctx.player_instance();
                if player == 0 || instance == 0 {
                    return;
                }
                let zone = ctx.instance_param(instance, SELECTED_ZONE);
                ctx.spawn_instance_group(instance, &format!("DUNGEON_{zone}"));
                all_attack(ctx, instance, player);
            }
            "FINALBOSS" => {
                let instance = ctx.player_instance();
                if player == 0 || instance == 0 {
                    return;
                }
                let zone = ctx.instance_param(instance, SELECTED_ZONE);
                ctx.despawn_instance_group(instance, &format!("DUNGEON_{zone}"));
                ctx.spawn_instance_group(instance, &format!("DUNGEON_{zone}_BOSS"));
                if zone == 1 {
                    ctx.send_screen_message_npc_string(ONLY_THE_BRAVEST, TOP_CENTER, 8000);
                }
            }
            _ => {}
        }
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, _instance_id: i32) {
        ctx.send_ui_event(false, false, 0, 0, TIME_LEFT);
    }

    fn on_instance_destroy(&self, ctx: &mut QuestCtx, instance_id: i32) {
        ctx.cancel_timer(&format!("{RANKING_POINTS}{instance_id}"), 0, 0);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        let killer = ctx.player;
        if instance == 0 || killer == 0 {
            return;
        }
        let npc_id = ctx.npc_id;
        if npc_id == BANDIT {
            let count = ctx.instance_param(instance, BANDIT_KILL_COUNT) + 1;
            if count >= 30 {
                let zone = match ctx.instance_param(instance, SELECTED_ZONE) {
                    0 => 1,
                    z => z,
                };
                ctx.spawn_instance_group(instance, &format!("DUNGEON_{zone}"));
                if ctx.world.roll(100) < 70 {
                    ctx.spawn_instance_group(instance, &format!("TREASURE_{zone}"));
                }
                ctx.set_instance_param(instance, BANDIT_KILL_COUNT, 0);
                all_attack(ctx, instance, killer);
            } else {
                ctx.set_instance_param(instance, BANDIT_KILL_COUNT, count);
            }
        } else if BONUS_BOSSES.contains(&npc_id) {
            let delay = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(instance, delay);
        } else if BOSSES.contains(&npc_id) {
            ctx.send_screen_message_npc_string(I_LL_BE_BACK, TOP_CENTER, 8000);
            let holds_reward = group_leader(ctx, killer).is_some_and(|leader| {
                crate::game_loop::character::inventory::count_of(
                    ctx.world,
                    leader,
                    CLAN_DUNGEON_RANKING_REWARD,
                ) > 0
            });
            if holds_reward {
                ctx.set_instance_param(instance, STAGE, 4);
                ctx.despawn_instance_group(instance, "LANGDRE");
                let zone = match ctx.instance_param(instance, SELECTED_ZONE) {
                    0 => 1,
                    z => z,
                };
                let group = if zone == 1 {
                    "ANDISH".to_string()
                } else {
                    format!("ANDISH_{zone}")
                };
                ctx.spawn_instance_group(instance, &group);
            } else {
                ctx.set_instance_param(instance, STAGE, 3);
                if let Some(langdre) = ctx.instance_npc(instance, LANGDRE) {
                    ctx.npc_say_of(langdre, OH_NOT_BAD);
                }
                time_left(ctx, killer, 0);
                let delay = ctx.world.cfg.general.instance_finish_time_min;
                ctx.finish_instance(instance, delay);
            }
        }
    }
}
