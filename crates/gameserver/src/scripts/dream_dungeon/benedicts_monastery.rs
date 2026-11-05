//! `instances/DreamDungeon/BenedictsMonastery`: Benedict's Monastery (222),
//! with `HolyGrailsRaider` (34313) and `HolyGrail` (18674).
//!
//! - The created status moves on to 1 at once and shows the opening line
//!   thirty seconds later.
//! - The raider's talk (2) sets the re-entry penalty and brings the
//!   monastery's guardians, seven of them Dream Watchers; the opening line
//!   shows now if it hasn't yet.
//! - Four Dream Watchers, or every guardian, bring the raider back (3), whose
//!   talk (4) opens the doors to the Holy Grail. The grail's talk (5) brings
//!   Gabrielle or her minion, at random.
//! - The boss's death opens the Cat Guild's Lair one time in four, else
//!   finishes the monastery (6): five minutes left, the raider's talk closing
//!   it.
//!
//! # Java quirks kept
//!
//! - Seven Dream Watchers are marked though four end the stage.
//! - With no guardians to mark, every player's penalty is lifted and the
//!   monastery destroyed.
//! - The finished monastery brings no NPC: the raider still standing from
//!   the door stage is the one to close it.
//! - The raider and the grail show no page: their first talk returns nothing.

use super::{BENEDICTS_MONASTERY, instance_in, screen, spawn_once};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const CREATED: i32 = 0;
const TALK_WITH_HOLY_GRAILS_RAIDER_NPC_ON_START: i32 = 1;
const KILL_FOUR_DREAM_WATCHERS_INSIDE: i32 = 2;
const TALK_WITH_HOLY_GRAILS_RAIDER_NPC_TO_OPEN_DOORS: i32 = 3;
const TALK_WITH_HOLY_GRAIL_BEFORE_BOSS: i32 = 4;
const BOSS_FIGHT: i32 = 5;
const FINISH_INSTANCE: i32 = 6;

const TEMPLATE: [i32; 1] = [BENEDICTS_MONASTERY];
const MONSTERS: [i32; 4] = [22395, 22396, 22397, 22398];
const MAIN_DOOR_IDS: [i32; 2] = [23150003, 23150004];
const GABRIELLE: i32 = 18680;
const GABRIELLE_MINION: i32 = 18681;
const HOLY_GRAIL: i32 = 18674;
const HOLY_GRAILS_RAIDER: i32 = 34313;

const HUMAN_FIND_THE_HOLY_GRAIL: i32 = 1804406;
const GO_TO_THE_LAST_ROOM: i32 = 1804410;
const ARE_YOU_BRAVE_ENOUGH: i32 = 1804411;
const HOW_DARE_YOU_HUMAN: i32 = 1804412;
const GABRIELLE_IS_NOT_NEEDED: i32 = 1804413;
const HEHEHE_GABRIELLE: i32 = 1804414;

/// `setRandomTitles`: seven guardians at random.
fn set_random_titles(ctx: &mut QuestCtx, instance: i32) {
    let mut monsters =
        crate::game_loop::space::instances::npcs_of_group(ctx.world, instance, "BenedictMonsters");
    if monsters.is_empty() {
        super::give_up(ctx, instance, BENEDICTS_MONASTERY);
        return;
    }
    let mut chosen = Vec::new();
    while chosen.len() < 7 && !monsters.is_empty() {
        let monster = monsters.remove(ctx.world.roll(monsters.len() as i32) as usize);
        chosen.push(monster);
    }
    for monster in chosen {
        super::make_dream_watcher(ctx, monster);
    }
}

/// `instances/DreamDungeon/BenedictsMonastery/BenedictsMonastery`.
pub struct BenedictsMonastery;

impl QuestScript for BenedictsMonastery {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BenedictsMonastery"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/BenedictsMonastery"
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
            GABRIELLE,
            GABRIELLE_MINION,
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
            CREATED => {
                ctx.set_instance_status(instance, TALK_WITH_HOLY_GRAILS_RAIDER_NPC_ON_START);
                super::schedule_first_string(ctx, instance, 30_000);
            }
            KILL_FOUR_DREAM_WATCHERS_INSIDE => {
                super::first_string_or_now(ctx, instance, HUMAN_FIND_THE_HOLY_GRAIL);
                crate::game_loop::space::instances::set_reenter_time(ctx.world, instance);
                ctx.despawn_instance_group(instance, "BenedictNPC_1");
                spawn_once(ctx, instance, "BenedictMonsters");
                set_random_titles(ctx, instance);
            }
            TALK_WITH_HOLY_GRAILS_RAIDER_NPC_TO_OPEN_DOORS => {
                screen(ctx, instance, GO_TO_THE_LAST_ROOM);
                spawn_once(ctx, instance, "BenedictNPC_2");
            }
            TALK_WITH_HOLY_GRAIL_BEFORE_BOSS => {
                screen(ctx, instance, ARE_YOU_BRAVE_ENOUGH);
                spawn_once(ctx, instance, "BenedictNPC_3");
                for door in MAIN_DOOR_IDS {
                    ctx.open_close_instance_door(instance, door, true);
                }
            }
            BOSS_FIGHT => {
                ctx.despawn_instance_group(instance, "BenedictNPC_3");
                // `spawnBoss`.
                let gabrielle = ctx.world.roll(2) == 1;
                screen(
                    ctx,
                    instance,
                    if gabrielle {
                        HOW_DARE_YOU_HUMAN
                    } else {
                        GABRIELLE_IS_NOT_NEEDED
                    },
                );
                let group = if gabrielle {
                    "BenedictMonsters_Boss_Gabriel"
                } else {
                    "BenedictMonsters_Boss_GabrielMinion"
                };
                spawn_once(ctx, instance, group);
            }
            FINISH_INSTANCE => {
                crate::game_loop::space::instances::set_duration(ctx.world, instance, 5);
                screen(ctx, instance, HEHEHE_GABRIELLE);
            }
            _ => {}
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some(instance) = event
            .strip_prefix("FIRST_STRING ")
            .and_then(|i| i.parse::<i32>().ok())
            && ctx.world.instances.get(instance).is_some()
        {
            screen(ctx, instance, HUMAN_FIND_THE_HOLY_GRAIL);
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
            KILL_FOUR_DREAM_WATCHERS_INSIDE => super::dream_watcher_killed(
                ctx,
                instance,
                &MONSTERS,
                &super::DREAM_WATCHER_DEATHS_2,
                TALK_WITH_HOLY_GRAILS_RAIDER_NPC_TO_OPEN_DOORS,
            ),
            BOSS_FIGHT
                if (ctx.npc_id == GABRIELLE || ctx.npc_id == GABRIELLE_MINION)
                    && !super::cat_guilds_lair::calculate_chance_for_cat_lair(ctx, instance) =>
            {
                ctx.set_instance_status(instance, FINISH_INSTANCE);
            }
            _ => {}
        }
    }
}

/// `instances/DreamDungeon/BenedictsMonastery/HolyGrailsRaider`.
pub struct HolyGrailsRaider;

impl QuestScript for HolyGrailsRaider {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "HolyGrailsRaider"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/BenedictsMonastery"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[HOLY_GRAILS_RAIDER]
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
            TALK_WITH_HOLY_GRAILS_RAIDER_NPC_ON_START => {
                ctx.set_instance_status(instance, KILL_FOUR_DREAM_WATCHERS_INSIDE);
            }
            TALK_WITH_HOLY_GRAILS_RAIDER_NPC_TO_OPEN_DOORS => {
                ctx.set_instance_status(instance, TALK_WITH_HOLY_GRAIL_BEFORE_BOSS);
            }
            FINISH_INSTANCE => crate::game_loop::space::instances::destroy(ctx.world, instance),
            _ => {}
        }
        None
    }
}

/// `instances/DreamDungeon/BenedictsMonastery/HolyGrail`.
pub struct HolyGrail;

impl QuestScript for HolyGrail {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "HolyGrail"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DreamDungeon/BenedictsMonastery"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[HOLY_GRAIL]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let instance = instance_in(ctx.world, ctx.player, &TEMPLATE);
        if instance != 0 && ctx.instance_status(instance) == TALK_WITH_HOLY_GRAIL_BEFORE_BOSS {
            ctx.set_instance_status(instance, BOSS_FIGHT);
        }
        None
    }
}
