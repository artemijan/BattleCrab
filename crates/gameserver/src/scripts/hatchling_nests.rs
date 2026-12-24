//! The Hatchling Nest (instance template 269) and the Hatchling Cage (270) —
//! port of `dist/game/data/scripts/instances/BalthusKnights/HatchlingNest.java`,
//! `HatchlingCage.java` and the cage's half of
//! `ai/others/BalthusKnights/Monsters/GemDragon/`: where a Balthus Knight
//! begins (10552), and five hatchlings and four gem dragons in the knights'
//! yoke, which only a skill breaks (10553).
//!
//! F253: the yoke never held, its spell having no effects.
//! Round 20: the yoke and the halving hold only on 10553's third step.

use crate::game_loop::quests::{DamageReturn, QuestCtx, QuestScript};
use crate::game_loop::skills::expertise;
use crate::model::components::skills::SkillBook;

pub const NEST: i32 = 269;
pub const CAGE: i32 = 270;
const NEST_QUEST: &str = "Q10552_ChallengeBalthusKnight";
const CAGE_QUEST: &str = "Q10553_WhatMattersMoreThanAbility";
const HATCHLING: i32 = 24089;
const GEM_DRAGON: i32 = 24097;
/// Expertise S.
const EXPERTISE: (i32, i32) = (239, 5);
const YOKE: (i32, i32) = (32167, 1);
const YOKE_RELEASE: (i32, i32) = (32168, 1);

/// The yoke's spell has no effects in the datapack, so the script keeps it,
/// and shows the dragon as stone.
const YOKED: &str = "yoked";
const FLESH_STONE: i16 = 12;

const TOP_CENTER: i32 = 2;
const ATTACK_A_HATCHLING: i32 = 1_803_473;
const OPEN_THE_SKILL_WINDOW: i32 = 1_803_435;
const USE_A_SKILL: i32 = 1_803_461;

fn attack_a_hatchling(ctx: &QuestCtx, world: i32) {
    ctx.instance_screen_message_npc_string(
        world,
        ATTACK_A_HATCHLING,
        TOP_CENTER,
        30000,
        false,
        &[],
    );
}

pub struct HatchlingNest;

impl QuestScript for HatchlingNest {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "HatchlingNest"
    }

    fn html_dir(&self) -> &'static str {
        "instances/BalthusKnights"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[HATCHLING]
    }

    fn instance_templates(&self) -> &[i32] {
        &[NEST]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance"
            && ctx.with_other_quest(NEST_QUEST, |q| q.is_started()) == Some(true)
        {
            ctx.enter_instance(NEST);
            let player = ctx.player;
            if let Some(book) = ctx.world.objects.get_component_mut::<SkillBook>(&player) {
                book.0.insert(EXPERTISE.0, EXPERTISE.1);
            }
            expertise::refresh_expertise_penalty(ctx.world, player);
            ctx.send_skill_list();
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        attack_a_hatchling(ctx, instance_id);
    }

    /// The last of the three dead, a fourth comes running.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != NEST
            || !ctx.instance_alive_npcs(world, HATCHLING).is_empty()
        {
            return;
        }
        let to = ctx.instance_template_location(world, "middlePointRoom");
        for npc in ctx.spawn_instance_group(world, "balthus_start_2523_03m1") {
            ctx.npc_stay_put(npc);
            ctx.npc_set_running(npc);
            if let Some((x, y, z, _)) = to {
                let (dx, dy) = (ctx.roll(201) - 100, ctx.roll(201) - 100);
                ctx.npc_move_to(npc, (x + dx, y + dy, z));
            }
        }
        attack_a_hatchling(ctx, world);
    }
}

pub struct HatchlingCage;

impl QuestScript for HatchlingCage {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "HatchlingCage"
    }

    fn html_dir(&self) -> &'static str {
        "instances/BalthusKnights"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[HATCHLING, GEM_DRAGON]
    }

    fn damage_received_npcs(&self) -> &[i32] {
        &[GEM_DRAGON]
    }

    fn instance_templates(&self) -> &[i32] {
        &[CAGE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance"
            && ctx.with_other_quest(CAGE_QUEST, |q| q.is_started()) == Some(true)
        {
            ctx.enter_instance(CAGE);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        attack_a_hatchling(ctx, instance_id);
    }

    /// What has fallen says what comes next; the quest counts for itself, and
    /// may have done so already.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        let id = ctx.npc_id;
        if ctx.instance_template(world) != CAGE || !ctx.instance_alive_npcs(world, id).is_empty() {
            return;
        }
        if id == HATCHLING {
            ctx.tutorial_show_id(15);
            ctx.send_screen_message_npc_string(OPEN_THE_SKILL_WINDOW, TOP_CENTER, 8000);
            ctx.add_timer(&format!("GEM_DRAGONS {world}"), 5000, 0, 0);
        } else {
            // The quest has to count the last one yet.
            ctx.add_timer(&format!("LEAVE {world}"), 1000, 0, 0);
        }
    }

    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        _attacker: i32,
        _damage: f64,
        skill: bool,
    ) -> Option<DamageReturn> {
        let npc = ctx.npc;
        if ctx.player == 0 || ctx.instance_template(ctx.npc_instance()) != CAGE {
            return None;
        }
        let yoked = ctx.npc_var_int(YOKED) == 1;
        // `GemDragon.onAttack`'s word comes on any blow at a yoked dragon; the
        // yoke and the halving only while the quest is on its third step.
        if ctx.with_other_quest(CAGE_QUEST, |q| q.is_cond(3)) != Some(true) {
            if yoked && !skill {
                ctx.send_screen_message_npc_string(USE_A_SKILL, TOP_CENTER, 5000);
            }
            return None;
        }
        if skill {
            if yoked {
                ctx.set_npc_var_int(YOKED, 0);
                ctx.npc_set_abnormal_visual(npc, FLESH_STONE, false);
                ctx.npc_enable_core_ai(npc);
                ctx.npc_do_cast(npc, npc, YOKE_RELEASE);
            }
            return Some(DamageReturn::Override(ctx.npc_max_hp(npc) * 0.5));
        }
        yoked.then(|| {
            ctx.send_screen_message_npc_string(USE_A_SKILL, TOP_CENTER, 5000);
            DamageReturn::Terminate
        })
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some((event, world)) = event.split_once(' ') else {
            return;
        };
        let world = world.parse().unwrap_or(0);
        if ctx.instance_template(world) != CAGE {
            return;
        }
        if event == "LEAVE" {
            return ctx.finish_instance(world, 0);
        }
        for npc in ctx.spawn_instance_group(world, "balthus_cage_2523_01m2") {
            ctx.npc_stay_put(npc);
            ctx.npc_do_cast(npc, npc, YOKE);
            ctx.set_npc_var_int_of(npc, YOKED, 1);
            ctx.npc_set_abnormal_visual(npc, FLESH_STONE, true);
            ctx.npc_disable_core_ai(npc);
        }
        ctx.instance_screen_message_npc_string(world, USE_A_SKILL, TOP_CENTER, 5000, false, &[]);
    }
}
