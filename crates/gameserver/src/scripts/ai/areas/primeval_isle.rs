pub(in crate::scripts) mod elroki_teleporters;

use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::ai;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::positions_of;
use commons::number::ToNumber;
use data::model::npc::AggroList;

const EGG: i32 = 18344;
const SAILREN: i32 = 29065;
pub(crate) const SPRIGANT_ANESTHESIA: i32 = 18345;
pub(crate) const SPRIGANT_POISON: i32 = 18346;
const TREX: [i32; 3] = [22215, 22216, 22217];
const ORNIT: i32 = 22742;
const DEINO: i32 = 22743;
const MONSTERS: [i32; 17] = [
    22196, 22198, 22200, 22202, 22203, 22205, 22208, 22210, 22211, 22213, 22223, 22224, 22225,
    22226, 22227, ORNIT, DEINO,
];
const VEGETABLE: [i32; 8] = [22200, 22201, 22202, 22203, 22204, 22205, 22224, 22225];
const ATTACK_NPCS: [i32; 21] = [
    EGG, 22215, 22216, 22217, 22196, 22198, 22200, 22202, 22203, 22205, 22208, 22210, 22211, 22213,
    22223, 22224, 22225, 22226, 22227, ORNIT, DEINO,
];
const CREATURE_SEE_NPCS: [i32; 20] = [
    22215, 22216, 22217, 22196, 22198, 22200, 22202, 22203, 22205, 22208, 22210, 22211, 22213,
    22223, 22224, 22225, 22226, 22227, ORNIT, DEINO,
];

const GHOST_DESPAWN: &str = "GHOST_DESPAWN";
const START_INVUL: &str = "START_INVUL";
const START_INVUL_2: &str = "START_INVUL_2";

const ANESTHESIA: i32 = 5085;
const DEADLY_POISON: i32 = 5086;
const BERSERK: i32 = 5087;
const LONG_RANGE_STUN: i32 = 5120;
const SPECIAL_STUN: i32 = 5083;
const SPECIAL_SILENCE: i32 = 5081;
const SPECIAL_SPIN: i32 = 5082;
const CREW_SKILL: i32 = 6172;
const INVINCIBLE: i32 = 5225;
const DEINONYCHUS: i32 = 14828;
const LIFE_STONE_ACQUIRED: i32 = 1_800_878;
const LIFE_STONE_NO_ROOM: i32 = 1_800_879;
const KILL_NPCS: [i32; 4] = [EGG, SAILREN, DEINO, ORNIT];
const SPAWN_NPCS: [i32; 22] = [
    SPRIGANT_ANESTHESIA,
    SPRIGANT_POISON,
    22215,
    22216,
    22217,
    22196,
    22198,
    22200,
    22202,
    22203,
    22205,
    22208,
    22210,
    22211,
    22213,
    22223,
    22224,
    22225,
    22226,
    22227,
    ORNIT,
    DEINO,
];

pub struct PrimevalIsle;

impl QuestScript for PrimevalIsle {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PrimevalIsle"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/PrimevalIsle"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &ATTACK_NPCS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &SPAWN_NPCS
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }
    fn aggro_enter_npcs(&self) -> &[i32] {
        &TREX
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &TREX
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &CREATURE_SEE_NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.npc_id == EGG {
            egg_on_attack(ctx);
        } else if TREX.contains(&ctx.npc_id) {
            trex_on_attack(ctx);
        } else {
            monster_on_attack(ctx);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if [SPRIGANT_ANESTHESIA, SPRIGANT_POISON].contains(&ctx.npc_id) {
            ctx.world.scheduler.schedule(
                ctx.world.tick + 150,
                crate::game_loop::scheduler::ScheduledTask::SprigantTrap { npc_oid: npc },
            );
        } else if TREX.contains(&ctx.npc_id) {
            if ai_int(ctx, "CollectGhost") == 1 {
                let minutes = ctx
                    .world
                    .data
                    .npc_data
                    .get(ctx.npc_id)
                    .and_then(|t| t.ai_params.get("CollectGhostDespawnTime"))
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(30);
                ctx.add_timer(GHOST_DESPAWN, minutes * 60_000, npc, 0);
            }
        } else {
            ctx.set_npc_var_int("SELFBUFF_USED", 0);
            ctx.set_npc_var_int("SKILL_MULTIPLER", 1);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            GHOST_DESPAWN if ctx.npc_is_attacking(npc) => {
                ctx.add_timer(GHOST_DESPAWN, 1_800_000, npc, 0);
            }
            GHOST_DESPAWN => ctx.delete_npc(),
            START_INVUL => {
                ctx.npc_cast(npc, npc, INVINCIBLE, 1);
                ctx.add_timer(START_INVUL_2, 30_000, npc, 0);
            }
            START_INVUL_2 => ctx.apply_skill_effects(INVINCIBLE, 1, npc, npc),
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let id = ctx.npc_id;
        if id == DEINO || (id == ORNIT && ctx.npc_script_value() != 1) {
            return;
        }
        if id != SAILREN && ctx.roll(100) >= 3 {
            return;
        }
        if id == SAILREN {
            let party = ctx.party_members();
            if !party.is_empty() {
                let pick = *ctx.pick(&party);
                ctx.retarget(pick);
            }
        }
        if !ctx.is_inventory_under_80() {
            ctx.send_screen_message_npc_string(LIFE_STONE_NO_ROOM, 2, 6000);
            return;
        }
        ctx.give_items(DEINONYCHUS, 1);
        let no_pet = crate::game_loop::servitor::pet_of(ctx.world, ctx.player).is_none();
        if let Some(stone) = ctx.item_object_id(DEINONYCHUS)
            && no_pet
        {
            crate::game_loop::items::etc_item::use_item_by_object_id(ctx.world, ctx.player, stone);
        }
        ctx.send_screen_message_npc_string(LIFE_STONE_ACQUIRED, 2, 6000);
    }

    fn on_aggro_range_enter(&self, ctx: &mut QuestCtx) {
        if ctx.npc_script_value() != 0 {
            return;
        }
        ctx.set_npc_script_value(1);
        ctx.npc_say_text("?");
        if let Some(a) = ctx.world.objects.get_component_mut::<AggroList>(&ctx.npc) {
            a.0.clear();
        }
        let (trex, player) = (ctx.npc, ctx.player);
        ctx.world.scheduler.schedule(
            ctx.world.tick + 60,
            crate::game_loop::scheduler::ScheduledTask::TrexAttack {
                trex_oid: trex,
                player_oid: player,
            },
        );
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if skill_id == CREW_SKILL {
            let npc = ctx.npc;
            ctx.add_timer(START_INVUL, 4000, npc, 0);
            if let Some(prey) = ctx.npc_target(npc)
                && npc_id_of(ctx.world, prey).is_some()
                && !ctx.is_oid_dead(prey)
            {
                ctx.npc_do_die(prey, npc);
            }
        }
        if skill_id != BERSERK {
            return;
        }
        let in_combat = ctx
            .world
            .objects
            .get_component::<AggroList>(&ctx.npc)
            .is_some_and(|a| !a.0.is_empty());
        if !in_combat {
            return;
        }
        let hp = hp_percent(ctx, ctx.npc);
        if hp < 60.0 {
            ctx.set_npc_script_value(3);
            if let Some(target) = most_hated(ctx, ctx.npc) {
                let npc = ctx.npc;
                if let Some(a) = ctx.world.objects.get_component_mut::<AggroList>(&npc) {
                    a.0.entry(target).or_default().hate += 555.0;
                }
                ai::seed_attack(ctx.world, npc, target);
            }
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if MONSTERS.contains(&ctx.npc_id) {
            monster_on_creature_see(ctx, creature);
        } else {
            trex_on_creature_see(ctx, creature);
        }
    }
}

fn egg_on_attack(ctx: &mut QuestCtx) {
    if ctx.npc_script_value() != 0 || ctx.roll(100) > 80 {
        return;
    }
    ctx.set_npc_script_value(1);
    let mut nearby = ctx.visible_npcs(ctx.npc, Some(500));
    nearby.retain(|&oid| ctx.npc_is_attackable_class(oid) && !ctx.is_oid_dead(oid));
    for mob in nearby {
        if ctx.roll(2) == 0 {
            let target = ctx.killing_playable();
            ai::seed_attack(ctx.world, mob, target);
        }
    }
}

fn trex_on_attack(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    let sv = ctx.npc_script_value();
    let hp = hp_percent(ctx, npc);
    if hp <= 30.0 {
        if sv == 3 {
            ctx.npc_cast(npc, npc, BERSERK, 1);
        } else if sv == 1 {
            ctx.npc_cast(npc, npc, BERSERK, 2);
        }
    } else if hp <= 60.0 && sv == 3 {
        ctx.npc_cast(npc, npc, BERSERK, 1);
    }

    let Some((from, to)) = positions_of(ctx.world, npc, ctx.player) else {
        return;
    };
    let far = from.distance_3d(&to) > 100.0;
    let ready = |ctx: &QuestCtx, (id, lv): (i32, i32)| !ctx.npc_skill_disabled(npc, id, lv);
    if far {
        if ready(ctx, (LONG_RANGE_STUN, 1)) && ctx.roll(100) <= 10 * sv {
            let target = ctx.player;
            ctx.npc_cast(npc, target, LONG_RANGE_STUN, 1);
        }
        return;
    }
    let Some(mh) = most_hated(ctx, npc) else {
        return;
    };
    for (skill, odds) in [
        ((LONG_RANGE_STUN, 1), 10),
        ((SPECIAL_STUN, 4), 5),
        ((SPECIAL_SILENCE, 4), 3),
        ((SPECIAL_SPIN, 4), 5),
    ] {
        if ready(ctx, skill) && ctx.roll(100) <= odds * sv {
            ctx.npc_cast(npc, mh, skill.0, skill.1);
        }
    }
}

fn monster_on_creature_see(ctx: &mut QuestCtx, creature: i32) {
    if ctx.player == 0 {
        return;
    }
    let npc = ctx.npc;
    if (ctx.npc_id == DEINO && ctx.roll(100) < 30)
        || (ctx.npc_id == ORNIT && ctx.npc_script_value() == 0)
    {
        if let Some(a) = ctx.world.objects.get_component_mut::<AggroList>(&npc) {
            a.0.clear();
        }
        ctx.set_npc_script_value(1);
        ctx.npc_set_running(npc);
        let Some((from, at)) = positions_of(ctx.world, creature, npc) else {
            return;
        };
        let (dx, dy) = (f64::from(at.x - from.x), f64::from(at.y - from.y));
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let (nx, ny) = (
            at.x + (dx / len * 3000.0).to_i32(),
            at.y + (dy / len * 3000.0).to_i32(),
        );
        let (vx, vy, vz) = ctx
            .world
            .geo_of(npc)
            .get_valid_location(at.x, at.y, at.z, nx, ny, at.z);
        ai::move_npc_to(ctx.world, npc, vx, vy, vz);
        return;
    }
    let Some(tpl) = ctx.world.data.npc_data.get(ctx.npc_id) else {
        return;
    };
    let ag_type = tpl
        .ai_params
        .get("ag_type")
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0);
    if ag_type != 1 {
        return;
    }
    let prob1 = ai_int(ctx, "ProbPhysicalSpecial1");
    let prob2 = ai_int(ctx, "ProbPhysicalSpecial2");
    let s1 = tpl.ai_skill_params.get("PhysicalSpecial1").copied();
    let s2 = tpl.ai_skill_params.get("PhysicalSpecial2").copied();
    let mult = npc_var(ctx, "SKILL_MULTIPLER");
    if ctx.roll(100) <= prob1 * mult {
        if let Some((id, lvl)) = s1 {
            ctx.npc_cast(npc, creature, id, lvl);
        }
    } else if ctx.roll(100) <= prob2 * mult
        && let Some((id, lvl)) = s2
    {
        ctx.npc_cast(npc, creature, id, lvl);
    }
}

fn trex_on_creature_see(ctx: &mut QuestCtx, creature: i32) {
    let prey_id = npc_id_of(ctx.world, creature);
    if !prey_id.is_some_and(|id| VEGETABLE.contains(&id)) {
        return;
    }
    let npc = ctx.npc;
    ctx.npc_cast(npc, creature, CREW_SKILL, 1);
    ctx.npc_set_running(npc);
    ai::seed_attack(ctx.world, npc, creature);
}

fn monster_on_attack(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    let hp = hp_percent(ctx, npc);
    set_npc_var(ctx, "SKILL_MULTIPLER", if hp <= 50.0 { 2 } else { 1 });

    let mut target = None;
    if hp <= 30.0 && npc_var(ctx, "SELFBUFF_USED") == 0 {
        target = most_hated(ctx, npc);
        if let Some(a) = ctx.world.objects.get_component_mut::<AggroList>(&npc) {
            a.0.clear();
        }
        let buff = ctx
            .world
            .data
            .npc_data
            .get(ctx.npc_id)
            .and_then(|t| t.ai_skill_params.get("SelfRangeBuff1").copied());
        if let Some((id, lvl)) = buff {
            set_npc_var(ctx, "SELFBUFF_USED", 1);
            ctx.npc_cast(npc, npc, id, lvl);
            ctx.npc_set_running(npc);
            if let Some(t) = target {
                ai::seed_attack(ctx.world, npc, t);
            }
        }
    }
    let Some(t) = target else {
        return;
    };
    let (prob1, prob2) = (
        ai_int(ctx, "ProbPhysicalSpecial1"),
        ai_int(ctx, "ProbPhysicalSpecial2"),
    );
    let tpl_skills = ctx.world.data.npc_data.get(ctx.npc_id).map(|tpl| {
        (
            tpl.ai_skill_params.get("PhysicalSpecial1").copied(),
            tpl.ai_skill_params.get("PhysicalSpecial2").copied(),
        )
    });
    let Some((s1, s2)) = tpl_skills else { return };
    let mult = npc_var(ctx, "SKILL_MULTIPLER");
    if ctx.roll(100) <= prob1 * mult
        && let Some((id, lvl)) = s1
    {
        ctx.npc_cast(npc, t, id, lvl);
    }
    if ctx.roll(100) <= prob2 * mult
        && let Some((id, lvl)) = s2
    {
        ctx.npc_cast(npc, t, id, lvl);
    }
}

fn ai_int(ctx: &QuestCtx, name: &str) -> i32 {
    ctx.world
        .data
        .npc_data
        .get(ctx.npc_id)
        .and_then(|t| t.ai_params.get(name))
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0)
}

fn npc_var(ctx: &QuestCtx, name: &str) -> i32 {
    ctx.world
        .objects
        .get_component::<data::model::npc::Npc>(&ctx.npc)
        .and_then(|n| n.vars.get(name).copied())
        .unwrap_or(0)
}

fn set_npc_var(ctx: &mut QuestCtx, name: &str, value: i32) {
    if let Some(n) = ctx
        .world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&ctx.npc)
    {
        n.vars.insert(name.to_string(), value);
    }
}

/// 100.0 when the HP is unknown or the maximum is zero.
fn hp_percent(ctx: &QuestCtx, oid: i32) -> f64 {
    crate::game_loop::helpers::hp_fraction(ctx.world, oid).map_or(100.0, |f| f * 100.0)
}

fn most_hated(ctx: &QuestCtx, oid: i32) -> Option<i32> {
    ctx.world
        .objects
        .get_component::<AggroList>(&oid)
        .and_then(|a| {
            a.0.iter()
                .max_by(|x, y| x.1.hate.total_cmp(&y.1.hate))
                .map(|(k, _)| *k)
        })
}

pub(crate) fn handle_sprigant_trap(world: &mut crate::game_loop::world::World, npc_oid: i32) {
    let Some(template_id) = npc_id_of(world, npc_oid) else {
        return;
    };
    let dead = is_dead(world, npc_oid);
    if dead {
        return;
    }
    let skill_id = if template_id == SPRIGANT_ANESTHESIA {
        ANESTHESIA
    } else {
        DEADLY_POISON
    };
    crate::game_loop::npc::cast::cast_skill(world, npc_oid, npc_oid, skill_id, 1);
    world.scheduler.schedule(
        world.tick + 150,
        crate::game_loop::scheduler::ScheduledTask::SprigantTrap { npc_oid },
    );
}

pub(crate) fn handle_trex_attack(
    world: &mut crate::game_loop::world::World,
    trex_oid: i32,
    player_oid: i32,
) {
    if let Some(n) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&trex_oid)
    {
        n.script_value = 0;
    }
    let close = positions_of(world, trex_oid, player_oid)
        .is_some_and(|(trex, player)| trex.distance_3d(&player) <= 800.0);
    if !close {
        return;
    }
    crate::game_loop::npc::cast::cast_skill(world, trex_oid, player_oid, LONG_RANGE_STUN, 1);
    ai::seed_attack(world, trex_oid, player_oid);
}
