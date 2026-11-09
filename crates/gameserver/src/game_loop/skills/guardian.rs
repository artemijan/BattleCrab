//! Guardians (E7): the NPCs a `SummonGuardian` effect spawns — the Elemental
//! Unicorn (17000–17002) and the Lord Knight's Guardian (34205–34207). Java
//! splits this between `effects/SummonGuardian.java` (the spawn),
//! `instance/Guardian.java` (follow the owner, copy their buffs, the 1 s
//! attack task) and `CharSummonTable.store/restoreGuardians` (they come back
//! after a relog); all of it lives here.
//!
//! A guardian is an `Attackable` with its owner as summoner: it is in the
//! owner's [`SummonedNpcs`], carries [`SummonerRef`] (so its actions count as
//! the owner's) and is marked [`Guardian`]. Its AI is
//! `npc::ai::think::think_guardian`.
//!
//! `AssistOwnerCast` and `AssistOwnerAttack` command them (and any servitor
//! of a listed id) from the owner's casts and swings: the listeners are in
//! `skills::effects::triggers`, the summons' half is here.
//!
//! Not modelled: `setShowSummonAnimation`, and the `isClone` appearance,
//! which no skill on this dist sets.

use crate::game_loop::helpers;
use crate::model::components::summons::{Guardian, SummonedNpcs, SummonerRef};
use crate::model::npc::NpcAi;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `Guardian`'s attack task period (`scheduleAtFixedRate(…, 1000, 1000)`).
const THINK_PERIOD_MS: i32 = 1000;

/// `thinkCombat`'s leash: past this the guardian drops what it does and
/// follows.
const LEASH_DISTANCE: f64 = 400.0;

/// `PlayerVariables.SUMMONED_GUARDIAN_NPC_IDS`.
const SUMMONED_GUARDIAN_NPC_IDS: &str = "SUMMONED_GUARDIAN_NPC_IDS";

/// `CharSummonTable.restoreGuardians`'s despawn delay: 20 minutes.
const RESTORED_DESPAWN_MS: i32 = 1_200_000;

/// The live guardians in `owner_oid`'s summoned-NPC list.
pub(crate) fn guardians_of(world: &World, owner_oid: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<SummonedNpcs>(&owner_oid)
        .map(|l| {
            l.0.iter()
                .copied()
                .filter(|oid| world.objects.has_component::<Guardian>(oid))
                .collect()
        })
        .unwrap_or_default()
}

/// The owner of a guardian.
pub(crate) fn guardian_owner(world: &World, npc_oid: i32) -> Option<i32> {
    if !world.objects.has_component::<Guardian>(&npc_oid) {
        return None;
    }
    world
        .objects
        .get_component::<SummonerRef>(&npc_oid)
        .map(|s| s.0)
}

/// `SummonGuardian.instant`. Java casts the effector to a player and throws
/// for anything else; here a non-player simply summons nothing.
pub(crate) fn summon_guardian(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    npc_id: i32,
    npc_count: i32,
    despawn_ms: i32,
    single_instance: bool,
) {
    if helpers::is_dead(world, target_oid) {
        return;
    }
    if npc_id <= 0 || npc_count <= 0 {
        return;
    }
    let Some(mounted) = helpers::player(world, caster_oid).map(|p| p.is_mounted()) else {
        return;
    };
    if mounted || world.data.npc_data.get(npc_id).is_none() {
        return;
    }
    // `singleInstance`: every summoned NPC goes, whatever its id.
    if single_instance {
        let summoned: Vec<i32> = world
            .objects
            .get_component::<SummonedNpcs>(&caster_oid)
            .map(|l| l.0.clone())
            .unwrap_or_default();
        for oid in summoned {
            delete_guardian(world, oid);
        }
    }
    let Some((mut x, mut y, z)) = crate::game_loop::space::position::pos_of(world, target_oid)
    else {
        return;
    };
    for _ in 0..npc_count {
        // `Rnd.nextBoolean() ? Rnd.get(0, 20) : Rnd.get(-20, 0)`, piling up
        // per NPC.
        x += scatter(world);
        y += scatter(world);
        spawn_guardian(world, caster_oid, npc_id, (x, y, z), despawn_ms);
    }
}

fn scatter(world: &mut World) -> i32 {
    if world.roll(2) == 0 {
        world.roll(21)
    } else {
        -world.roll(21)
    }
}

/// `new Guardian(template, player)` through `startAttackTask`: spawn at the
/// point in the owner's instance, full HP/MP, linked to the owner, running,
/// with the owner's buffs, following the owner, and the despawn and attack
/// tasks armed.
fn spawn_guardian(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    (x, y, z): (i32, i32, i32),
    despawn_ms: i32,
) -> Option<i32> {
    let instance = helpers::instance_of(world, owner_oid);
    let npc_oid = if instance > 0 {
        crate::game_loop::space::instances::spawn_npc(world, instance, npc_id, x, y, z, 0)?
    } else {
        crate::game_loop::npc::spawn_npc_at(world, npc_id, x, y, z, 0)?
    };
    helpers::restore_hp_mp(world, npc_oid);
    world
        .objects
        .add_components(&npc_oid, (SummonerRef(owner_oid), Guardian::default()));
    match world.objects.get_component_mut::<SummonedNpcs>(&owner_oid) {
        Some(list) => list.0.push(npc_oid),
        None => world
            .objects
            .add_components(&owner_oid, SummonedNpcs(vec![npc_oid])),
    }
    copy_summoner_effects(world, owner_oid, npc_oid);
    follow_summoner(world, npc_oid);
    crate::game_loop::npc::ai::set_running(world, npc_oid);
    // The owner's `ABILITY_CHANGE` share (`CreatureStat`'s Guardian leg).
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, npc_oid);
    // `scheduleDespawn`.
    world.scheduler.schedule(
        world.tick + ms_to_ticks(despawn_ms),
        ScheduledTask::EffectPointDespawn { npc_oid },
    );
    world.scheduler.schedule(
        world.tick + ms_to_ticks(THINK_PERIOD_MS),
        ScheduledTask::GuardianThink { npc_oid },
    );
    Some(npc_oid)
}

/// `Guardian.onSpawn` / `Shadow.onSpawn`: every continuous buff on the owner
/// that is not harmful lands on the summon too, for the full time it landed
/// with (`info.getAbnormalTime()`), and the summon takes each of the owner's
/// running passives (`addSkill`).
pub(crate) fn copy_summoner_effects(world: &mut World, owner_oid: i32, npc_oid: i32) {
    use crate::model::skill::target::OperateType;
    let buffs: Vec<(i32, i32, i32)> = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&owner_oid)
        .map(|b| {
            b.0.iter()
                .filter(|b| !b.passive)
                .map(|b| (b.skill_id, b.skill_level, b.abnormal_time))
                .collect()
        })
        .unwrap_or_default();
    for (id, level, abnormal_time) in buffs {
        let Some(skill) = world.data.skill_data.get(id, level).cloned() else {
            continue;
        };
        // `getEffectList().getBuffs()`: not a dance, toggle, debuff or
        // triggered skill; then `!hasNegativeEffect() && isContinuous()`.
        if skill.is_dance()
            || skill.operate_type == OperateType::Toggle
            || skill.is_debuff
            || skill.is_triggered_skill
            || skill.is_bad()
            || !skill.is_continuous
        {
            continue;
        }
        crate::game_loop::skills::effects::apply_continuous_effects(
            world,
            npc_oid,
            npc_oid,
            &skill,
            Some(abnormal_time),
            false,
        );
    }
    let passives: Vec<(i32, i32)> =
        crate::game_loop::skills::effects::started_skills(world, owner_oid)
            .into_iter()
            .filter(|s| s.operate_type == OperateType::Passive)
            .map(|s| (s.id, s.level))
            .collect();
    for (id, level) in passives {
        crate::game_loop::servitor::add_shared_passive(world, npc_oid, id, level);
    }
}

/// `Guardian.followSummoner(true)`: target the owner and follow them, unless
/// already following. The port's FOLLOW intention is an `NpcFollow` on the
/// owner while the AI is not attacking (`think::think_guardian`).
fn follow_summoner(world: &mut World, npc_oid: i32) {
    let Some(owner) = guardian_owner(world, npc_oid) else {
        return;
    };
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.target = owner;
    }
    let following = world
        .objects
        .get_component::<crate::model::components::space::NpcFollow>(&npc_oid)
        .is_some_and(|f| f.target_object_id == owner)
        && world
            .objects
            .get_component::<NpcAi>(&npc_oid)
            .is_some_and(|ai| ai.intention != crate::model::npc::NpcIntention::Attack);
    if following {
        return;
    }
    crate::game_loop::npc::ai::set_running(world, npc_oid);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.intention = crate::model::npc::NpcIntention::Active;
    }
    crate::game_loop::npc::ai::follow::start_follow(world, npc_oid, owner);
}

/// `Guardian.deleteMe` — despawn a guardian (anything else in the list is
/// left alone; `SummonGuardian`'s `singleInstance` deletes every summoned
/// NPC, see [`summon_guardian`]).
fn delete_guardian(world: &mut World, npc_oid: i32) {
    crate::game_loop::npc::despawn_npc_by_oid(world, npc_oid);
}

/// `ScheduledTask::GuardianThink` — `Guardian.thinkCombat`, then the next
/// one a second later. The chain ends with the guardian.
pub(crate) fn handle_guardian_think(world: &mut World, npc_oid: i32) {
    if guardian_owner(world, npc_oid).is_none() {
        return;
    }
    think_combat(world, npc_oid);
    if world.objects.has_component::<Guardian>(&npc_oid) {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(THINK_PERIOD_MS),
            ScheduledTask::GuardianThink { npc_oid },
        );
    }
}

fn think_combat(world: &mut World, npc_oid: i32) {
    let Some(owner) = guardian_owner(world, npc_oid) else {
        return;
    };
    // `!isOnline() && !isOfflinePlay()` → `deleteMe`. A logged-out owner is
    // gone from the world here; an offline shop or player is still in it and
    // online.
    if helpers::player(world, owner).is_none() {
        delete_guardian(world, npc_oid);
        return;
    }
    if helpers::is_dead(world, npc_oid) {
        return;
    }
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&npc_oid)
        || crate::game_loop::skills::abnormal::is_control_blocked(world, npc_oid)
    {
        return;
    }
    if crate::geo::distance::distance_3d(world, npc_oid, owner).is_some_and(|d| d > LEASH_DISTANCE)
    {
        crate::game_loop::combat::abort_attack(world, npc_oid);
        follow_summoner(world, npc_oid);
        crate::game_loop::npc::broadcast_npc_info(world, npc_oid);
    }
    let attack_target = world
        .objects
        .get_component::<Guardian>(&npc_oid)
        .and_then(|g| g.attack_target);
    if attack_target.is_some() {
        return;
    }
    // Java remembers the owner's target here and never uses it: once it is
    // set, only the leash above makes the guardian follow again.
    let owner_target = if helpers::is_dead(world, owner) {
        None
    } else {
        world
            .objects
            .get_component::<crate::model::components::combat::TargetRef>(&owner)
            .and_then(|t| t.0)
            .filter(|&t| {
                !helpers::is_dead(world, t)
                    && crate::game_loop::npc::is_creature(world, t)
                    && crate::game_loop::combat::target::is_auto_attackable(world, owner, t)
            })
    };
    match owner_target {
        Some(t) => {
            if let Some(g) = world.objects.get_component_mut::<Guardian>(&npc_oid) {
                g.attack_target = Some(t);
            }
        }
        None => follow_summoner(world, npc_oid),
    }
}

/// `UnsummonGuardiansOnExit.onExit` — the summon buff ran out: every
/// guardian the bearer has out goes.
pub(crate) fn unsummon_guardians(world: &mut World, owner_oid: i32) {
    for oid in guardians_of(world, owner_oid) {
        delete_guardian(world, oid);
    }
}

/// `Player.onTeleported`'s guardian loop: each guardian is moved to the
/// owner.
pub(crate) fn teleport_guardians(world: &mut World, owner_oid: i32) {
    let Some(pos) = world
        .objects
        .get_component::<crate::model::components::space::Position>(&owner_oid)
        .copied()
    else {
        return;
    };
    for oid in guardians_of(world, owner_oid) {
        crate::game_loop::npc::relocate_npc(world, oid, pos.x, pos.y, pos.z, pos.heading);
    }
}

/// `CharSummonTable.storeGuardians`, run before every save: remember the ids
/// of the live guardians. Java only writes a non-empty list, so a variable
/// left by an earlier save survives one with no guardian out.
pub(crate) fn store_guardians(world: &mut World, owner_oid: i32) {
    let ids: Vec<String> = guardians_of(world, owner_oid)
        .into_iter()
        .filter(|&oid| !helpers::is_dead(world, oid))
        .filter_map(|oid| crate::game_loop::npc::npc_id_of(world, oid))
        .map(|id| id.to_string())
        .collect();
    if ids.is_empty() {
        return;
    }
    if let Some(vars) = world
        .objects
        .get_component_mut::<crate::model::components::player::PlayerVariables>(&owner_oid)
    {
        vars.set(SUMMONED_GUARDIAN_NPC_IDS, ids.join(","));
    }
}

/// `CharSummonTable.restoreGuardians`, at enter-world: the stored guardians
/// come back beside the player for 20 minutes, and the skill list is resent
/// 3 s later. Java stops at the first id with no template.
pub(crate) fn restore_guardians(world: &mut World, owner_oid: i32) {
    let Some(ids) = world
        .objects
        .get_component_mut::<crate::model::components::player::PlayerVariables>(&owner_oid)
        .and_then(|vars| {
            let ids = vars.get_str(SUMMONED_GUARDIAN_NPC_IDS)?.to_string();
            vars.remove(SUMMONED_GUARDIAN_NPC_IDS);
            Some(ids)
        })
    else {
        return;
    };
    for npc_id in ids.split(',').filter_map(|s| s.trim().parse::<i32>().ok()) {
        if world.data.npc_data.get(npc_id).is_none() {
            return;
        }
        let Some((mut x, mut y, z)) = crate::game_loop::space::position::pos_of(world, owner_oid)
        else {
            return;
        };
        x += scatter(world);
        y += scatter(world);
        spawn_guardian(world, owner_oid, npc_id, (x, y, z), RESTORED_DESPAWN_MS);
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(3000),
        ScheduledTask::RefreshSkillList {
            object_id: owner_oid,
        },
    );
}

/// `processSummonActions`' pick: the owner's servitors, then their summoned
/// NPCs, of a wanted NPC id and not disabled.
fn assisting_summons(
    world: &World,
    owner_oid: i32,
    wanted: impl Fn(i32) -> bool,
) -> (Vec<i32>, Vec<i32>) {
    let pick = |oids: Vec<i32>| -> Vec<i32> {
        oids.into_iter()
            .filter(|&oid| {
                crate::game_loop::npc::npc_id_of(world, oid).is_some_and(&wanted)
                    && !crate::game_loop::skills::abnormal::is_disabled(world, oid)
            })
            .collect()
    };
    let summoned = world
        .objects
        .get_component::<SummonedNpcs>(&owner_oid)
        .map(|l| l.0.clone())
        .unwrap_or_default();
    (
        pick(crate::game_loop::servitor::all_servitors(world, owner_oid)),
        pick(summoned),
    )
}

/// `AssistOwnerCast.processSummonActions`: each summon with the id targets
/// `target` and casts the skills one by one, the i-th 1250·i + 50 ms later.
pub(crate) fn assist_cast(
    world: &mut World,
    owner_oid: i32,
    target_oid: i32,
    summon_id: i32,
    skills: &[(i32, i32)],
) {
    let (servitors, npcs) = assisting_summons(world, owner_oid, |id| id == summon_id);
    for summon_oid in servitors.into_iter().chain(npcs) {
        if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&summon_oid) {
            ai.target = target_oid;
        }
        for (i, &(skill_id, skill_level)) in skills.iter().enumerate() {
            if crate::game_loop::skills::skill_by_id(world, skill_id, skill_level).is_none() {
                continue;
            }
            let delay = 1250 * i as i32 + 50;
            world.scheduler.schedule(
                world.tick + ms_to_ticks(delay),
                ScheduledTask::AssistOwnerCast {
                    summon_oid,
                    skill_id,
                    skill_level,
                },
            );
        }
    }
}

/// One of `castSkills`' scheduled casts: a harmful skill first sets the
/// attack intention on the target, then `doCast` at the summon's target.
/// Java's task checks nothing else, so a summon that has died or been
/// stunned since still tries.
pub(crate) fn handle_assist_cast(world: &mut World, summon_oid: i32, skill_id: i32, level: i32) {
    let Some(target_oid) = world
        .objects
        .get_component::<NpcAi>(&summon_oid)
        .map(|ai| ai.target)
    else {
        return;
    };
    let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, level) else {
        return;
    };
    if skill.is_bad() {
        if crate::game_loop::servitor::owner_of(world, summon_oid).is_some() {
            crate::game_loop::servitor::summon_set_attack(world, summon_oid, target_oid);
        } else {
            // `AttackableAI`'s attack intention; with no hate on the target
            // its next think drops back to ACTIVE, the follow stopped.
            crate::game_loop::npc::ai::set_attack_intention(world, summon_oid);
        }
    }
    crate::game_loop::npc::cast::start_cast(world, summon_oid, target_oid, &skill);
}

/// `AssistOwnerAttack.processSummonActions`: a servitor with one of the ids
/// is ordered to attack (`Summon.doAttack`); a summoned NPC targets the
/// victim and swings at once. Java first sends it toward the target, but
/// `doAutoAttack` stops that move as it swings.
pub(crate) fn assist_attack(
    world: &mut World,
    owner_oid: i32,
    target_oid: i32,
    summon_ids: &[i32],
) {
    let (servitors, npcs) = assisting_summons(world, owner_oid, |id| summon_ids.contains(&id));
    for servitor in servitors {
        crate::game_loop::servitor::summon_set_attack(world, servitor, target_oid);
    }
    for npc_oid in npcs {
        if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
            ai.target = target_oid;
        }
        crate::game_loop::npc::ai::stop_npc(world, npc_oid);
        crate::game_loop::combat::do_auto_attack(world, npc_oid, target_oid);
    }
}
