//! `instances/DreamDungeon/GustavsManor`: Gustav's Manor (221), with
//! `Rascal` (34312) and `WoodHorse` (18673).
//!
//! - Rascal's first talk starts the run (status 1, the re-entry penalty set):
//!   he moves to the gates, where the first monsters wait. Killing them all,
//!   or a Cursed Girl, lets Rascal open the manor (3), whose monsters carry
//!   one Dream Watcher of each kind.
//! - Four Dream Watchers, or every monster, bring the wood horse (4): ten
//!   seconds later the manor's monsters die and the horse comes. Its talk
//!   (5) brings Gustav or his Steward, at random.
//! - The boss's death opens the Cat Guild's Lair one time in four, else
//!   finishes the manor (6): five minutes left and Rascal back, whose talk
//!   then closes it.
//!
//! # Java quirks kept
//!
//! - A Dream Watcher is drawn per monster kind among the manor group's NPCs,
//!   dead or alive.
//! - A kill at status 1 ends the stage on the first Cursed Girl.
//! - Rascal and the horse show no page: their first talk returns nothing.

use super::{instance_in, screen, stop_respawns};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const CREATED: i32 = 0;
const GO_TO_GATES_AND_KILL_GIRL: i32 = 1;
const TALK_WITH_RASCAL: i32 = 2;
const KILL_FOUR_DREAM_WATCHERS_INSIDE: i32 = 3;
const TALK_WITH_HORSIE_IN_MANOR: i32 = 4;
const BOSS_FIGHT: i32 = 5;
const FINISH_INSTANCE: i32 = 6;

const TEMPLATE: [i32; 1] = [super::GUSTAVS_MANOR];
const MONSTERS: [i32; 4] = [22391, 22392, 22393, 22394];
const CURSED_GIRL: i32 = 22394;
const GUSTAV: i32 = 18678;
const GUSTAV_STEWARD: i32 = 18679;
const MAIN_DOOR_IDS: [i32; 6] = [21170001, 21170002, 21170005, 21170006, 21170003, 21170004];

const WHO_ARE_YOU: i32 = 1804403;
const I_WON_T_FORGIVE_YOU: i32 = 1804404;
const LEAVING_ALREADY: i32 = 1804405;
const HERE_IS_MY_HORSIE: i32 = 1804402;
const MASTER_GUSTAV_TOOK_MY_HORSIE: i32 = 1804397;
const THE_HORSIE_IS_IN_THE_MANOR: i32 = 1804398;

const RASCAL: i32 = 34312;
const WOOD_HORSE: i32 = 18673;

/// `instance.spawnGroup(name).forEach(n -> n.getSpawn().stopRespawn())`.
fn spawn_once(ctx: &mut QuestCtx, instance: i32, group: &str) {
    let npcs = ctx.spawn_instance_group(instance, group);
    stop_respawns(ctx.world, &npcs);
}

/// `instances/DreamDungeon/GustavsManor/GustavsManor`.
pub struct GustavsManor;

impl QuestScript for GustavsManor {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "GustavsManor"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/GustavsManor"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            MONSTERS[0],
            MONSTERS[1],
            MONSTERS[2],
            MONSTERS[3],
            GUSTAV,
            GUSTAV_STEWARD,
        ]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &TEMPLATE
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance: i32, status: i32) {
        match status {
            GO_TO_GATES_AND_KILL_GIRL => {
                crate::game_loop::space::instances::set_reenter_time(ctx.world, instance);
                ctx.despawn_instance_group(instance, "GustavNPC_1");
                spawn_once(ctx, instance, "GustavNPC_2");
                spawn_once(ctx, instance, "GustavMonsters_1");
            }
            KILL_FOUR_DREAM_WATCHERS_INSIDE => {
                for door in MAIN_DOOR_IDS {
                    ctx.open_close_instance_door(instance, door, true);
                }
                ctx.despawn_instance_group(instance, "GustavNPC_2");
                spawn_once(ctx, instance, "GustavMonsters_2");
                // `setRandomTitles(instance, true)`.
                let group = crate::game_loop::space::instances::npcs_of_group(
                    ctx.world,
                    instance,
                    "GustavMonsters_2",
                );
                for id in MONSTERS {
                    let of_id: Vec<i32> = group
                        .iter()
                        .copied()
                        .filter(|&n| {
                            crate::game_loop::npc::npc_template(ctx.world, n)
                                .is_some_and(|t| t.id == id)
                        })
                        .collect();
                    let monster = if of_id.is_empty() {
                        ctx.instance_npc(instance, id)
                    } else {
                        Some(of_id[ctx.world.roll(of_id.len() as i32) as usize])
                    };
                    if let Some(monster) = monster {
                        super::make_dream_watcher(ctx, monster);
                    }
                }
            }
            TALK_WITH_HORSIE_IN_MANOR => {
                ctx.set_instance_param(instance, super::DREAM_WATCHER_COUNTER, 0);
                screen(ctx, instance, HERE_IS_MY_HORSIE);
                ctx.add_timer(&format!("HORSIE {instance}"), 10_000, 0, 0);
            }
            BOSS_FIGHT => {
                ctx.despawn_instance_group(instance, "GustavNPC_3");
                // `spawnBoss`.
                let gustav = ctx.world.roll(2) == 1;
                screen(
                    ctx,
                    instance,
                    if gustav {
                        WHO_ARE_YOU
                    } else {
                        I_WON_T_FORGIVE_YOU
                    },
                );
                let group = if gustav {
                    "GustavMonsters_Boss_Gustav"
                } else {
                    "GustavMonsters_Boss_GustavSteward"
                };
                spawn_once(ctx, instance, group);
            }
            FINISH_INSTANCE => {
                crate::game_loop::space::instances::set_duration(ctx.world, instance, 5);
                screen(ctx, instance, LEAVING_ALREADY);
                spawn_once(ctx, instance, "GustavNPC_4");
            }
            _ => {}
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some(instance) = event
            .strip_prefix("HORSIE ")
            .and_then(|i| i.parse::<i32>().ok())
        else {
            return;
        };
        if ctx.world.instances.get(instance).is_none() {
            return;
        }
        for id in MONSTERS {
            for npc in ctx.instance_npcs(instance, id) {
                crate::game_loop::space::instances::stop_respawn(ctx.world, npc);
                ctx.npc_do_die(npc, 0);
            }
        }
        spawn_once(ctx, instance, "GustavNPC_3");
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.player == 0 {
            return;
        }
        let instance = instance_in(ctx.world, ctx.player, &TEMPLATE);
        if instance == 0 {
            return;
        }
        match ctx.instance_status(instance) {
            GO_TO_GATES_AND_KILL_GIRL => {
                let none_left = MONSTERS
                    .iter()
                    .all(|&id| ctx.instance_alive_npcs(instance, id).is_empty());
                if none_left || ctx.npc_id == CURSED_GIRL {
                    ctx.set_instance_status(instance, TALK_WITH_RASCAL);
                }
            }
            KILL_FOUR_DREAM_WATCHERS_INSIDE => {
                super::dream_watcher_killed(ctx, instance, &MONSTERS, TALK_WITH_HORSIE_IN_MANOR);
            }
            BOSS_FIGHT
                if (ctx.npc_id == GUSTAV || ctx.npc_id == GUSTAV_STEWARD)
                    && !super::cat_guilds_lair::calculate_chance_for_cat_lair(ctx, instance) =>
            {
                ctx.set_instance_status(instance, FINISH_INSTANCE);
            }
            _ => {}
        }
    }
}

/// `instances/DreamDungeon/GustavsManor/Rascal`.
pub struct Rascal;

impl QuestScript for Rascal {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Rascal"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/GustavsManor"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[RASCAL]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let instance = instance_in(ctx.world, ctx.player, &TEMPLATE);
        if instance == 0 {
            return None;
        }
        match ctx.instance_status(instance) {
            CREATED => {
                ctx.set_instance_status(instance, GO_TO_GATES_AND_KILL_GIRL);
                screen(ctx, instance, MASTER_GUSTAV_TOOK_MY_HORSIE);
            }
            TALK_WITH_RASCAL => {
                ctx.set_instance_status(instance, KILL_FOUR_DREAM_WATCHERS_INSIDE);
                screen(ctx, instance, THE_HORSIE_IS_IN_THE_MANOR);
            }
            FINISH_INSTANCE => crate::game_loop::space::instances::destroy(ctx.world, instance),
            _ => {}
        }
        None
    }
}

/// `instances/DreamDungeon/GustavsManor/WoodHorse`.
pub struct WoodHorse;

impl QuestScript for WoodHorse {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "WoodHorse"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/GustavsManor"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[WOOD_HORSE]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let instance = instance_in(ctx.world, ctx.player, &TEMPLATE);
        if instance != 0 && ctx.instance_status(instance) == TALK_WITH_HORSIE_IN_MANOR {
            ctx.set_instance_status(instance, BOSS_FIGHT);
        }
        None
    }
}
