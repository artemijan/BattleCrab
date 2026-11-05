//! `instances/DreamDungeon/DraconidFortress`: Draconid Fortress (224), with
//! `RedDraconidTraitor` (34315).
//!
//! - The fortress opens with its four doors shut.
//! - The traitor's talk (1) sets the re-entry penalty and brings the first
//!   draconids, four of them Dream Watchers. Four Dream Watchers, or every
//!   draconid, bring the traitor back (2), and the Dream Watchers left alive
//!   die.
//! - His talks open the first door on a second pack (3), then the second
//!   door on a third (4), four of them Dream Watchers again. Those, or every
//!   draconid, bring the Red Draconid Follower (5), whose death brings Tiad
//!   or Baint (6).
//! - The boss's death opens the Cat Guild's Lair one time in four, else
//!   finishes the fortress (7): five minutes left and the traitor back, his
//!   talk closing it.
//!
//! # Java quirks kept
//!
//! - The draconids' spawns respawn by their template, not stopped as in
//!   the other dungeons.
//! - The count of the first Dream Watchers carries on into the second stage
//!   until status 4 resets it.
//! - With no draconids to mark, every player's penalty is lifted and the
//!   fortress destroyed.
//! - The traitor shows no page: his first talk returns nothing.

use super::{DRACONID_FORTRESS, instance_in, screen, spawn_once};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const CREATED: i32 = 0;
const KILL_FOUR_DREAM_WATCHERS_INSIDE_FIRST_TIME: i32 = 1;
const TALK_WITH_TRAITOR_FIRST_TIME: i32 = 2;
const TALK_WITH_TRAITOR_SECOND_TIME: i32 = 3;
const KILL_FOUR_DREAM_WATCHERS_INSIDE_SECOND_TIME: i32 = 4;
const KILL_FOLLOWER: i32 = 5;
const BOSS_FIGHT: i32 = 6;
const FINISH_INSTANCE: i32 = 7;

const TEMPLATE: [i32; 1] = [DRACONID_FORTRESS];
const MONSTERS: [i32; 4] = [22403, 22404, 22405, 22406];
const RED_DRACONID_FOLLOWER: i32 = 18676;
const TIAD: i32 = 18684;
const BAINT: i32 = 18685;
const RED_DRACONID_TRAITOR: i32 = 34315;
const FIRST_DOOR: i32 = 12240030;
const SECOND_DOOR: i32 = 12240031;
const CLOSED_DOOR: [i32; 2] = [12240028, 12240029];

const HE_HE_YOU_WOULDN_T_BE_SCARED: i32 = 1804429;
const WILL_YOU_TURN_BACK: i32 = 1804434;
const WELL_I_WAS_BORED_BEFORE: i32 = 1804435;
const OH_MIGHTY_TIAT: i32 = 1804433;
const OH_THOSE_POWERLESS_ADEN_WARRIORS: i32 = 1804436;
const I_M_GOING_TO_ADEN: i32 = 1804437;
const HE_HE_EXCELLENT: i32 = 1804438;

/// `setRandomTitles`: four of the pack at random.
fn set_random_titles(ctx: &mut QuestCtx, instance: i32, first: bool) {
    let group = if first {
        "DraconidMonsters"
    } else {
        "DraconidMonsters_03"
    };
    let mut monsters =
        crate::game_loop::space::instances::npcs_of_group(ctx.world, instance, group);
    if monsters.is_empty() {
        super::give_up(ctx, instance, DRACONID_FORTRESS);
        return;
    }
    super::shuffle(ctx.world, &mut monsters);
    for monster in monsters.into_iter().take(4) {
        super::make_dream_watcher(ctx, monster);
    }
}

/// `removeRandomTag`: the first pack's Dream Watchers die.
fn remove_random_tag(ctx: &mut QuestCtx, instance: i32) {
    for monster in
        crate::game_loop::space::instances::npcs_of_group(ctx.world, instance, "DraconidMonsters")
    {
        let watcher = ctx
            .world
            .objects
            .get_component::<crate::model::npc::Npc>(&monster)
            .is_some_and(|n| n.title_string == Some(super::DREAM_WATCHER));
        if watcher {
            ctx.npc_do_die(monster, 0);
        }
    }
}

/// `instances/DreamDungeon/DraconidFortress/DraconidFortress`.
pub struct DraconidFortress;

impl QuestScript for DraconidFortress {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DraconidFortress"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/DraconidFortress"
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
            RED_DRACONID_FOLLOWER,
            TIAD,
            BAINT,
        ]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &TEMPLATE
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_created(&self, ctx: &mut QuestCtx, instance: i32) {
        for door in [FIRST_DOOR, SECOND_DOOR, CLOSED_DOOR[0], CLOSED_DOOR[1]] {
            ctx.open_close_instance_door(instance, door, false);
        }
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance: i32, status: i32) {
        match status {
            KILL_FOUR_DREAM_WATCHERS_INSIDE_FIRST_TIME => {
                crate::game_loop::space::instances::set_reenter_time(ctx.world, instance);
                screen(ctx, instance, HE_HE_YOU_WOULDN_T_BE_SCARED);
                ctx.spawn_instance_group(instance, "DraconidMonsters");
                ctx.despawn_instance_group(instance, "DraconidNPC_1");
                set_random_titles(ctx, instance, true);
            }
            TALK_WITH_TRAITOR_FIRST_TIME => {
                ctx.spawn_instance_group(instance, "DraconidNPC_2");
                remove_random_tag(ctx, instance);
            }
            TALK_WITH_TRAITOR_SECOND_TIME => {
                screen(ctx, instance, WILL_YOU_TURN_BACK);
                ctx.open_close_instance_door(instance, FIRST_DOOR, true);
                ctx.spawn_instance_group(instance, "DraconidMonsters_02");
                ctx.spawn_instance_group(instance, "DraconidNPC_3");
                ctx.despawn_instance_group(instance, "DraconidNPC_2");
            }
            KILL_FOUR_DREAM_WATCHERS_INSIDE_SECOND_TIME => {
                screen(ctx, instance, WELL_I_WAS_BORED_BEFORE);
                ctx.set_instance_param(instance, super::DREAM_WATCHER_COUNTER, 0);
                ctx.open_close_instance_door(instance, SECOND_DOOR, true);
                ctx.spawn_instance_group(instance, "DraconidMonsters_03");
                ctx.despawn_instance_group(instance, "DraconidNPC_3");
                set_random_titles(ctx, instance, false);
            }
            KILL_FOLLOWER => {
                screen(ctx, instance, OH_MIGHTY_TIAT);
                ctx.spawn_instance_group(instance, "DraconidMonsters_04");
            }
            BOSS_FIGHT => {
                // `spawnBoss`.
                let tiad = ctx.world.roll(2) == 1;
                screen(
                    ctx,
                    instance,
                    if tiad {
                        OH_THOSE_POWERLESS_ADEN_WARRIORS
                    } else {
                        I_M_GOING_TO_ADEN
                    },
                );
                let group = if tiad {
                    "DraconidMonsters_BossTiad"
                } else {
                    "DraconidMonsters_BossBaint"
                };
                spawn_once(ctx, instance, group);
            }
            FINISH_INSTANCE => {
                crate::game_loop::space::instances::set_duration(ctx.world, instance, 5);
                ctx.spawn_instance_group(instance, "DraconidNPC_4");
                screen(ctx, instance, HE_HE_EXCELLENT);
            }
            _ => {}
        }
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
            status @ (KILL_FOUR_DREAM_WATCHERS_INSIDE_FIRST_TIME
            | KILL_FOUR_DREAM_WATCHERS_INSIDE_SECOND_TIME) => {
                let next = if status == KILL_FOUR_DREAM_WATCHERS_INSIDE_FIRST_TIME {
                    TALK_WITH_TRAITOR_FIRST_TIME
                } else {
                    KILL_FOLLOWER
                };
                super::dream_watcher_killed(
                    ctx,
                    instance,
                    &MONSTERS,
                    &super::DREAM_WATCHER_DEATHS_4,
                    next,
                );
            }
            KILL_FOLLOWER if ctx.npc_id == RED_DRACONID_FOLLOWER => {
                ctx.set_instance_status(instance, BOSS_FIGHT);
            }
            BOSS_FIGHT
                if (ctx.npc_id == TIAD || ctx.npc_id == BAINT)
                    && !super::cat_guilds_lair::calculate_chance_for_cat_lair(ctx, instance) =>
            {
                ctx.set_instance_status(instance, FINISH_INSTANCE);
            }
            _ => {}
        }
    }
}

/// `instances/DreamDungeon/DraconidFortress/RedDraconidTraitor`.
pub struct RedDraconidTraitor;

impl QuestScript for RedDraconidTraitor {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "RedDraconidTraitor"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/DraconidFortress"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[RED_DRACONID_TRAITOR]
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
                ctx.set_instance_status(instance, KILL_FOUR_DREAM_WATCHERS_INSIDE_FIRST_TIME);
            }
            TALK_WITH_TRAITOR_FIRST_TIME => {
                ctx.set_instance_status(instance, TALK_WITH_TRAITOR_SECOND_TIME);
            }
            TALK_WITH_TRAITOR_SECOND_TIME => {
                ctx.set_instance_status(instance, KILL_FOUR_DREAM_WATCHERS_INSIDE_SECOND_TIME);
            }
            FINISH_INSTANCE => crate::game_loop::space::instances::destroy(ctx.world, instance),
            _ => {}
        }
        None
    }
}
