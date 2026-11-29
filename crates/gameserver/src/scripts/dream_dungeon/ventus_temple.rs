//! `instances/DreamDungeon/VentusTemple`: Ventus' Temple (223), with
//! `VentusMaid` (34314) and `BrokenBallista` (18675).
//!
//! - The created status moves on to 1 at once and shows the opening line ten
//!   seconds later.
//! - The maid's talk (2) sets the re-entry penalty and brings the temple's
//!   monsters and the first dream pack of captains, some marked Dream
//!   Watchers half a second later.
//! - Four Dream Watchers, or every monster, bring the maid to Ventus' room
//!   (3) among eight monsters. The first player she sees there makes her
//!   undying and sets them on her (4); their deaths bring her talk (5), which
//!   brings the ballista (6). Its talk (7) brings Ventus or Rekario two and a
//!   half seconds later.
//! - The boss's death opens the Cat Guild's Lair one time in four, else
//!   finishes the temple (8): five minutes left and the maid back, her talk
//!   closing it.
//! - A player hitting one of the room's monsters while it isn't on a player
//!   sets the whole room on that player.
//!
//! # Java quirks kept
//!
//! - The line shown at status 2 is the second one, and only when the
//!   opening line's ten seconds haven't passed.
//! - The XML comments out the headers of `VentusDreamMonsters` and of dream
//!   packs 02 to 05, folding their captains into the group above: seven
//!   come with the temple's monsters and 22 with the first dream pack.
//! - The Dream Watchers are drawn among every captain in the instance: with
//!   six or fewer left all of them; past that each has a 35% chance, and
//!   one passed over is deleted if it came with the first pack. Fewer than
//!   four drawn tops up at random to seven, and running out of captains
//!   then marks none. So four to seven are marked.
//! - The kills and hits count in any instance, not only the temple.
//! - The maid and the ballista show no page: their first talk returns
//!   nothing.

use super::{VENTUS_TEMPLE, instance_in, screen, spawn_once};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const CREATED: i32 = 0;
const TALK_WITH_VANTUS_MAID_ON_CREATE: i32 = 1;
const KILL_FOUR_DREAM_WATCHERS_INSIDE: i32 = 2;
const GO_TO_VENTUS_ROOM: i32 = 3;
const SAVE_VENTUS_MAID_IN_VENTUS_ROOM: i32 = 4;
const TALK_WITH_VENTUS_MAID_FOR_RESPAWN_BALLISTA: i32 = 5;
const SHOOT_FROM_BALLISTA: i32 = 6;
const BOSS_FIGHT: i32 = 7;
const FINISH_INSTANCE: i32 = 8;

const TEMPLATE: [i32; 1] = [VENTUS_TEMPLE];
const MONSTERS: [i32; 4] = [22399, 22400, 22401, 22402];
const CAPTAIN: i32 = 22402;
const VENTUS: i32 = 18682;
const REKARIO: i32 = 18683;
const VENTUS_MAID: i32 = 34314;
const BROKEN_BALLISTA: i32 = 18675;
const MONSTERS_ATTACK_MAID_COUNTER: &str = "MONSTERS_ATTACK_MAID_COUNTER";
const MAID_ATTACKERS: &str = "VentusMonsters_2";

const I_HATE_THAT_CURSED_ARROGANT_VENTUS: i32 = 1804415;
const FIRST_DEAL_WITH_THOSE_ENSLAVED: i32 = 1804419;
const THIS_SCOUNDREL: i32 = 1804420;
const USE_THE_BALLISTA: i32 = 1804421;
const I_VE_BEEN_HAVING_SUCH_A_NICE_DREAM: i32 = 1804422;
const MASTER_VENTUS_DON_T_YOU_WORRY: i32 = 1804423;
const OH_VENTUS_HAUGHTY_VENTUS: i32 = 1804424;

/// The temple's timer events, `<step> <instance>`.
fn later(ctx: &mut QuestCtx, step: &str, instance: i32, ms: u64) {
    ctx.add_timer(&format!("{step} {instance}"), ms, 0, 0);
}

/// `setRandomTitles`.
fn set_random_titles(ctx: &mut QuestCtx, instance: i32) {
    const MAX_DREAMER_MONSTERS: usize = 6;
    let mut monsters = ctx.instance_npcs(instance, CAPTAIN);
    if monsters.is_empty() {
        super::give_up(ctx, instance, VENTUS_TEMPLE);
        return;
    }
    super::shuffle(ctx.world, &mut monsters);
    let mut chosen: Vec<i32> = Vec::new();
    for monster in monsters.clone() {
        if chosen.len() >= MAX_DREAMER_MONSTERS {
            break;
        }
        if monsters.len() <= MAX_DREAMER_MONSTERS {
            if chosen.is_empty() {
                chosen.extend(monsters.iter().copied());
            }
            if chosen.len() < 4 {
                while chosen.len() <= MAX_DREAMER_MONSTERS {
                    // `Rnd.get(1, 0)` throws: the task ends unmarked.
                    if monsters.is_empty() {
                        return;
                    }
                    let pick = monsters.remove(ctx.world.roll(monsters.len() as i32) as usize);
                    if !chosen.contains(&pick) {
                        chosen.push(pick);
                    }
                }
            }
            break;
        }
        if ctx.world.roll(100) < 35 {
            chosen.push(monster);
        } else if super::is_of_group(ctx.world, monster, "VentusDreamMonsters_01") {
            ctx.delete_npc_of(monster);
        }
        monsters.retain(|&m| m != monster);
    }
    for monster in chosen {
        super::make_dream_watcher(ctx, monster);
    }
}

/// `addDesireToAttack`: the room's monsters on `target`.
fn set_room_on(ctx: &mut QuestCtx, instance: i32, target: i32) {
    let hate = if ctx
        .world
        .objects
        .has_component::<crate::model::npc::Npc>(&target)
    {
        1.0
    } else {
        2.0
    };
    for monster in
        crate::game_loop::space::instances::npcs_of_group(ctx.world, instance, MAID_ATTACKERS)
    {
        ctx.npc_add_damage_hate(monster, target, 0.0, hate);
        ctx.npc_attack_desire(monster, target);
        crate::game_loop::npc::ai::set_attack_intention(ctx.world, monster);
    }
}

/// `instances/DreamDungeon/VentusTemple/VentusTemple`.
pub struct VentusTemple;

impl QuestScript for VentusTemple {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "VentusTemple"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/VentusTemple"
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
            VENTUS,
            REKARIO,
        ]
    }
    fn attack_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn instance_template_ids(&self) -> &[i32] {
        &TEMPLATE
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance: i32, status: i32) {
        match status {
            CREATED => {
                ctx.set_instance_status(instance, TALK_WITH_VANTUS_MAID_ON_CREATE);
                super::schedule_first_string(ctx, instance, 10_000);
            }
            KILL_FOUR_DREAM_WATCHERS_INSIDE => {
                super::first_string_or_now(ctx, instance, FIRST_DEAL_WITH_THOSE_ENSLAVED);
                crate::game_loop::space::instances::set_reenter_time(ctx.world, instance);
                ctx.despawn_instance_group(instance, "VentusNPC_1");
                spawn_once(ctx, instance, "VentusMonsters");
                spawn_once(ctx, instance, "VentusDreamMonsters_01");
                later(ctx, "TITLES", instance, 500);
            }
            GO_TO_VENTUS_ROOM => {
                spawn_once(ctx, instance, "VentusNPC_2");
                spawn_once(ctx, instance, MAID_ATTACKERS);
                screen(ctx, instance, THIS_SCOUNDREL);
            }
            SAVE_VENTUS_MAID_IN_VENTUS_ROOM => {
                let attackers = crate::game_loop::space::instances::npcs_of_group(
                    ctx.world,
                    instance,
                    MAID_ATTACKERS,
                );
                super::stop_respawns(ctx.world, &attackers);
                if let Some(maid) = ctx.instance_npc(instance, VENTUS_MAID) {
                    set_room_on(ctx, instance, maid);
                }
                ctx.set_instance_param(
                    instance,
                    MONSTERS_ATTACK_MAID_COUNTER,
                    -(attackers.len() as i64),
                );
            }
            SHOOT_FROM_BALLISTA => {
                ctx.despawn_instance_group(instance, "VentusNPC_2");
                spawn_once(ctx, instance, "VentusNPC_3");
                screen(ctx, instance, USE_THE_BALLISTA);
            }
            BOSS_FIGHT => later(ctx, "BOSS", instance, 2500),
            FINISH_INSTANCE => {
                crate::game_loop::space::instances::set_duration(ctx.world, instance, 5);
                ctx.spawn_instance_group(instance, "VentusNPC_4");
                screen(ctx, instance, OH_VENTUS_HAUGHTY_VENTUS);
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
        match step {
            "FIRST_STRING" => screen(ctx, instance, I_HATE_THAT_CURSED_ARROGANT_VENTUS),
            "TITLES" => set_random_titles(ctx, instance),
            "BOSS" => {
                ctx.despawn_instance_group(instance, "VentusNPC_3");
                // `spawnBoss`.
                let ventus = ctx.world.roll(2) == 1;
                screen(
                    ctx,
                    instance,
                    if ventus {
                        I_VE_BEEN_HAVING_SUCH_A_NICE_DREAM
                    } else {
                        MASTER_VENTUS_DON_T_YOU_WORRY
                    },
                );
                let group = if ventus {
                    "VentusBoss_Ventus"
                } else {
                    "VentusBoss_Rekario"
                };
                spawn_once(ctx, instance, group);
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.player == 0 {
            return;
        }
        let instance = crate::game_loop::helpers::instance_of(ctx.world, ctx.player);
        if instance == 0 || !super::is_of_group(ctx.world, ctx.npc, MAID_ATTACKERS) {
            return;
        }
        let on_player = ctx
            .target_of(ctx.npc)
            .is_some_and(|t| ctx.world.objects.has_component::<crate::model::Player>(&t));
        if !on_player {
            set_room_on(ctx, instance, ctx.player);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.player == 0 {
            return;
        }
        let instance = crate::game_loop::helpers::instance_of(ctx.world, ctx.player);
        if ctx.world.instances.get(instance).is_none() {
            return;
        }
        match ctx.instance_status(instance) {
            KILL_FOUR_DREAM_WATCHERS_INSIDE => super::dream_watcher_killed(
                ctx,
                instance,
                &MONSTERS,
                &super::DREAM_WATCHER_DEATHS_2,
                GO_TO_VENTUS_ROOM,
            ),
            SAVE_VENTUS_MAID_IN_VENTUS_ROOM
                if super::is_of_group(ctx.world, ctx.npc, MAID_ATTACKERS) =>
            {
                let count = ctx.instance_param(instance, MONSTERS_ATTACK_MAID_COUNTER) + 1;
                ctx.set_instance_param(instance, MONSTERS_ATTACK_MAID_COUNTER, count);
                if count >= 0 {
                    ctx.set_instance_status(instance, TALK_WITH_VENTUS_MAID_FOR_RESPAWN_BALLISTA);
                }
            }
            BOSS_FIGHT
                if (ctx.npc_id == VENTUS || ctx.npc_id == REKARIO)
                    && !super::cat_guilds_lair::calculate_chance_for_cat_lair(ctx, instance) =>
            {
                ctx.set_instance_status(instance, FINISH_INSTANCE);
            }
            _ => {}
        }
    }
}

/// `instances/DreamDungeon/VentusTemple/VentusMaid`.
pub struct VentusMaid;

impl QuestScript for VentusMaid {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "VentusMaid"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/VentusTemple"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[VENTUS_MAID]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[VENTUS_MAID]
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
            TALK_WITH_VANTUS_MAID_ON_CREATE => {
                ctx.set_instance_status(instance, KILL_FOUR_DREAM_WATCHERS_INSIDE);
            }
            TALK_WITH_VENTUS_MAID_FOR_RESPAWN_BALLISTA => {
                ctx.set_instance_status(instance, SHOOT_FROM_BALLISTA);
            }
            FINISH_INSTANCE => crate::game_loop::space::instances::destroy(ctx.world, instance),
            _ => {}
        }
        None
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if !ctx
            .world
            .objects
            .has_component::<crate::model::Player>(&creature)
        {
            return;
        }
        let instance = instance_in(ctx.world, creature, &TEMPLATE);
        if instance != 0 && ctx.instance_status(instance) == GO_TO_VENTUS_ROOM {
            ctx.set_npc_undying(ctx.npc, true);
            ctx.set_instance_status(instance, SAVE_VENTUS_MAID_IN_VENTUS_ROOM);
        }
    }
}

/// `instances/DreamDungeon/VentusTemple/BrokenBallista`.
pub struct BrokenBallista;

impl QuestScript for BrokenBallista {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BrokenBallista"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/VentusTemple"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[BROKEN_BALLISTA]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[BROKEN_BALLISTA]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let instance = instance_in(ctx.world, npc, &TEMPLATE);
        if instance == 0 || ctx.instance_status(instance) != SHOOT_FROM_BALLISTA {
            return;
        }
        // `npc.setRandomAnimation(true)`.
        let random_walk =
            crate::game_loop::npc::npc_template(ctx.world, npc).is_some_and(|t| t.random_walk);
        ctx.world.objects.add_components(
            &npc,
            crate::game_loop::npc::spawn_scripts::SpawnActivity {
                random_walk,
                random_animation: true,
            },
        );
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let instance = instance_in(ctx.world, ctx.player, &TEMPLATE);
        if instance != 0 && ctx.instance_status(instance) == SHOOT_FROM_BALLISTA {
            ctx.set_instance_status(instance, BOSS_FIGHT);
            crate::game_loop::helpers::update_admin_flags(ctx.world, ctx.npc, |f| {
                f.untargetable = true;
            });
            ctx.clear_player_target(ctx.player);
        }
        None
    }
}
