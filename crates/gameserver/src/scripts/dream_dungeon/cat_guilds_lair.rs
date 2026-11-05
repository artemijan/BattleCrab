//! `instances/DreamDungeon/CatGuildsLair`: the Cat Guild's Lair, a second
//! run inside any dream dungeon on template 999999's spawns, with
//! `TeleporterCat` (34316) and `ElvenElderCat` (18677).
//!
//! - A dungeon boss's death opens it one time in four (status 1000): an hour
//!   on the clock and the dungeon's Teleporter Cat. Its talk (1001) takes
//!   every player to the lair, by its own Teleporter Cat; that one's talk
//!   (1002) brings three packs of cats, two Dream Watchers in each.
//! - Four Dream Watchers, or every cat, bring the Elven Elder Cat (1003), and
//!   ten seconds later four more cats, all Dream Watchers. The elder's talk
//!   (1004) brings the Feline King or Queen, at random.
//! - The boss's death finishes the lair (1005): five minutes left and a
//!   Teleporter Cat, whose talk closes the instance.
//!
//! # Java quirks kept
//!
//! - The Elven Elder Cat stays at the boss fight: the dungeon's
//!   `despawnGroup` looks for the lair's group in the dungeon's own template.
//! - The extra wave's timer runs on whichever Teleporter Cat the instance
//!   finds first, and its four cats are Dream Watchers whose kills count on
//!   top of the first four.
//! - The pack's Dream Watchers are the first two of each pack in a shuffle
//!   of the instance's cats, dead or alive.
//! - A player entering a dungeon in the lair is first sent to the lair's
//!   start, then put at the dungeon's entrance by the entry's own teleport.
//! - The cats show no page: their first talk returns nothing.

use super::{DREAM_IDS, DREAM_WATCHER_COUNTER, instance_in, screen};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const CREATED: i32 = 1000;
const TALK_WITH_TELEPORTER_CAT: i32 = 1001;
const KILL_FOUR_DREAM_WATCHERS_INSIDE: i32 = 1002;
const TALK_WITH_ELVEN_ELDER_CAT: i32 = 1003;
const BOSS_FIGHT: i32 = 1004;
const FINISH_INSTANCE: i32 = 1005;

/// The lair's own template, never created: its spawns go into the dungeons.
const CAT_LAIR_TEMPLATE: i32 = 999999;
const MONSTERS: [i32; 4] = [22407, 22408, 22409, 22410];
const FELINE_KING: i32 = 18686;
const FELINE_QUEEN: i32 = 18687;
const TELEPORTER_CAT: i32 = 34316;
const ELVEN_ELDER_CAT: i32 = 18677;

const THE_CAT_GUILD_S_KING_IS_IN_TROUBLE: i32 = 1804439;
const HELP_OUR_GUILD_PLEASE: i32 = 1804451;
const WHAT_S_THE_FUSS: i32 = 1804443;
const WHAT_YOU_ARE_GOING_TO_GIVE_ADVICES: i32 = 1804444;
const IS_SOMETHING_WRONG_WITH_ME: i32 = 1804445;
const WHEW_AS_I_THOUGHT: i32 = 1804447;

/// `CAT_LAIR_SPAWN_GROUPS.get(group).forEach(g -> g.spawnAll(instance))`.
fn spawn_lair_group(ctx: &mut QuestCtx, instance: i32, group: &str) -> Vec<i32> {
    crate::game_loop::space::instances::spawn_group_of(
        ctx.world,
        instance,
        CAT_LAIR_TEMPLATE,
        group,
    )
}

/// `CAT_LAIR_INSTANCE.getEnterLocation()`.
fn start_location(ctx: &QuestCtx) -> Option<(i32, i32, i32)> {
    ctx.world
        .data
        .instance_templates
        .get(CAT_LAIR_TEMPLATE)?
        .enter_location(|n| ctx.world.roll(n))
}

fn to_start(ctx: &mut QuestCtx, player: i32) {
    if let Some((x, y, z)) = start_location(ctx) {
        crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
    }
}

fn is_of_group(ctx: &QuestCtx, npc: i32, group: &str) -> bool {
    crate::game_loop::space::instances::group_name_of(ctx.world, npc)
        .is_some_and(|g| g.eq_ignore_ascii_case(group))
}

/// `setRandomTitles`.
fn set_random_titles(ctx: &mut QuestCtx, instance: i32, additional_wave: bool) {
    let mut cats: Vec<i32> = MONSTERS
        .iter()
        .flat_map(|&id| ctx.instance_npcs(instance, id))
        .collect();
    let selected: Vec<i32> = if additional_wave {
        cats.into_iter()
            .filter(|&n| is_of_group(ctx, n, "CatLair_Monsters_03"))
            .collect()
    } else {
        // `Collections.shuffle`.
        for i in (1..cats.len()).rev() {
            let j = ctx.world.roll(i as i32 + 1) as usize;
            cats.swap(i, j);
        }
        [
            "CatLair_Monsters_01",
            "CatLair_Monsters_02",
            "CatLair_Monsters_04",
        ]
        .iter()
        .flat_map(|group| {
            cats.iter()
                .copied()
                .filter(|&n| is_of_group(ctx, n, group))
                .take(2)
                .collect::<Vec<_>>()
        })
        .collect()
    };
    for monster in selected {
        super::make_dream_watcher(ctx, monster);
    }
}

/// `CatGuildsLair.calculateChanceForCatLair`: one time in four, open the
/// lair instead of finishing the dungeon.
pub(crate) fn calculate_chance_for_cat_lair(ctx: &mut QuestCtx, instance: i32) -> bool {
    if ctx.world.roll(100) >= 25 {
        return false;
    }
    ctx.set_instance_status(instance, CREATED);
    ctx.spawn_instance_group(instance, "CatLair_TeleporterCat");
    let line = if ctx.world.roll(2) == 1 {
        THE_CAT_GUILD_S_KING_IS_IN_TROUBLE
    } else {
        HELP_OUR_GUILD_PLEASE
    };
    screen(ctx, instance, line);
    true
}

/// `CatGuildsLair.startCatLairInstance`: the GM's way straight in.
pub(crate) fn start_cat_lair_instance(ctx: &mut QuestCtx, player: i32) {
    let instance = crate::game_loop::helpers::instance_of(ctx.world, player);
    if ctx.world.instances.get(instance).is_none() {
        return;
    }
    ctx.set_instance_status(instance, TALK_WITH_TELEPORTER_CAT);
    to_start(ctx, player);
}

/// `instances/DreamDungeon/CatGuildsLair/CatGuildsLair`.
pub struct CatGuildsLair;

impl QuestScript for CatGuildsLair {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CatGuildsLair"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/CatGuildsLair"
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
            FELINE_KING,
            FELINE_QUEEN,
        ]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &DREAM_IDS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_status_change(&self, ctx: &mut QuestCtx, instance: i32, status: i32) {
        match status {
            CREATED => {
                crate::game_loop::space::instances::set_duration(ctx.world, instance, 60);
                screen(ctx, instance, THE_CAT_GUILD_S_KING_IS_IN_TROUBLE);
            }
            TALK_WITH_TELEPORTER_CAT => {
                for player in ctx.instance_players(instance) {
                    to_start(ctx, player);
                }
                ctx.set_instance_param(instance, DREAM_WATCHER_COUNTER, 0);
                spawn_lair_group(ctx, instance, "CatLair_Npc_01");
            }
            KILL_FOUR_DREAM_WATCHERS_INSIDE => {
                spawn_lair_group(ctx, instance, "CatLair_Monsters_01");
                spawn_lair_group(ctx, instance, "CatLair_Monsters_02");
                spawn_lair_group(ctx, instance, "CatLair_Monsters_04");
                set_random_titles(ctx, instance, false);
            }
            TALK_WITH_ELVEN_ELDER_CAT => {
                spawn_lair_group(ctx, instance, "CatLair_Npc_02");
                screen(ctx, instance, WHAT_S_THE_FUSS);
                if let Some(cat) = ctx.instance_npc(instance, TELEPORTER_CAT) {
                    ctx.start_quest_timer_for("ADDITIONAL_WAVE", 10_000, cat, 0, false);
                }
            }
            BOSS_FIGHT => {
                ctx.despawn_instance_group(instance, "CatLair_Npc_02");
                // `spawnBoss`.
                let king = ctx.world.roll(2) == 1;
                screen(
                    ctx,
                    instance,
                    if king {
                        WHAT_YOU_ARE_GOING_TO_GIVE_ADVICES
                    } else {
                        IS_SOMETHING_WRONG_WITH_ME
                    },
                );
                let group = if king {
                    "catLair_Boss_FelineKing"
                } else {
                    "catLair_Boss_FelineQueen"
                };
                spawn_lair_group(ctx, instance, group);
            }
            FINISH_INSTANCE => {
                crate::game_loop::space::instances::set_duration(ctx.world, instance, 5);
                screen(ctx, instance, WHEW_AS_I_THOUGHT);
                spawn_lair_group(ctx, instance, "CatLair_Npc_03");
            }
            _ => {}
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let instance = crate::game_loop::helpers::instance_of(ctx.world, ctx.npc);
        if ctx.world.instances.get(instance).is_none() || ctx.instance_status(instance) < CREATED {
            return;
        }
        if event.eq_ignore_ascii_case("ADDITIONAL_WAVE") {
            spawn_lair_group(ctx, instance, "CatLair_Monsters_03");
            set_random_titles(ctx, instance, true);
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
            KILL_FOUR_DREAM_WATCHERS_INSIDE => {
                super::dream_watcher_killed(ctx, instance, &MONSTERS, TALK_WITH_ELVEN_ELDER_CAT);
            }
            BOSS_FIGHT if ctx.npc_id == FELINE_KING || ctx.npc_id == FELINE_QUEEN => {
                ctx.set_instance_status(instance, FINISH_INSTANCE);
            }
            _ => {}
        }
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance: i32) {
        if ctx.instance_status(instance) >= CREATED {
            to_start(ctx, ctx.player);
        }
    }
}

/// `instances/DreamDungeon/CatGuildsLair/TeleporterCat`.
pub struct TeleporterCat;

impl QuestScript for TeleporterCat {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TeleporterCat"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/CatGuildsLair"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[TELEPORTER_CAT]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let instance = instance_in(ctx.world, ctx.player, &DREAM_IDS);
        if instance == 0 {
            return None;
        }
        match ctx.instance_status(instance) {
            CREATED => ctx.set_instance_status(instance, TALK_WITH_TELEPORTER_CAT),
            TALK_WITH_TELEPORTER_CAT => {
                ctx.set_instance_status(instance, KILL_FOUR_DREAM_WATCHERS_INSIDE);
            }
            FINISH_INSTANCE => crate::game_loop::space::instances::destroy(ctx.world, instance),
            _ => {}
        }
        None
    }
}

/// `instances/DreamDungeon/CatGuildsLair/ElvenElderCat`.
pub struct ElvenElderCat;

impl QuestScript for ElvenElderCat {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ElvenElderCat"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/CatGuildsLair"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ELVEN_ELDER_CAT]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let instance = instance_in(ctx.world, ctx.player, &DREAM_IDS);
        if instance != 0 && ctx.instance_status(instance) == TALK_WITH_ELVEN_ELDER_CAT {
            ctx.set_instance_status(instance, BOSS_FIGHT);
        }
        None
    }
}
