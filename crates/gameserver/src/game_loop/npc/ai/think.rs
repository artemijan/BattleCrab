use super::NPC_BOW_RANGE;
use super::RANDOM_WALK_RATE;
use super::ai_type_of;
use super::archer_backs_off;
use super::chase;
use super::check_hate;
use super::check_target;
use super::get_hating;
use super::guard_aggro_scan;
use super::move_npc_to;
use super::notices_target;
use super::npc_leash_return_home;
use super::players_in_range_los;
use super::raid_target_chaos;
use super::set_hate_for;
use super::shuffle_off_a_stacked_mob;
use super::stop_npc;
use super::summons_in_range_los;
use super::target_reconsider;
use crate::game_loop;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::components;
use data::model::components::combat::CoreAiDisabled;
use data::npc_data::AiType;

use crate::game_loop::combat::ATTACK_TIMEOUT_TICKS;

use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;

use crate::game_loop::world::World;
use data::model::npc::AggroList;
use data::model::npc::NpcAi;
use data::model::npc::NpcIntention;
use network::server_packets;
/// A mob that cannot see its target walks towards it only from closer than this
/// (3D).
const CHASE_UNSEEN_RANGE: f64 = 6000.0;

const FORGET_ATTACKERS_RATE: i32 = 500;

enum Mind {
    Friendly,
    Summon,
    Active,
    Attack,
}

pub(super) fn think(world: &mut World, npc_oid: i32) {
    let Some(mind) = mind_of(world, npc_oid) else {
        return;
    };
    let was_thinking = set_thinking(world, npc_oid, true);
    match mind {
        Mind::Friendly => super::friendly::think(world, npc_oid),
        Mind::Summon => think_summon(world, npc_oid),
        Mind::Active => think_active(world, npc_oid),
        Mind::Attack => think_attack(world, npc_oid),
    }
    if !was_thinking {
        set_thinking(world, npc_oid, false);
    }
}

pub(super) fn set_thinking(world: &mut World, npc_oid: i32, value: bool) -> bool {
    world
        .objects
        .get_component_mut::<NpcAi>(&npc_oid)
        .is_some_and(|ai| std::mem::replace(&mut ai.thinking, value))
}

fn mind_of(world: &World, npc_oid: i32) -> Option<Mind> {
    let me = world.objects.object(&npc_oid)?;
    let npc = me.get::<npc::Npc>()?;
    if me.get::<components::stats::Vitals>().is_none_or(|v| v.dead) {
        return None;
    }
    let friendly = npc.friendly_ai(&world.data);
    let summon = !friendly && me.has::<components::summons::ServitorOf>();
    if !(friendly
        || summon
        || npc.attackable_ai(&world.data)
        || npc.is_defender(&world.data)
            && game_loop::siege::active_siege_guard_residence(world, npc_oid).is_some())
    {
        return None;
    }
    // A rooted mob still thinks, since it can attack an adjacent target; a
    // stunned, asleep or paralyzed one does nothing.
    if game_loop::skills::abnormal::has_block_actions(me) {
        return None;
    }
    // With the core AI disabled a monster still thinks, only without the attack
    // order, and its leash still runs.
    if friendly || summon {
        if me.has::<components::combat::CoreAiDisabled>() {
            return None;
        }
        return Some(if friendly {
            Mind::Friendly
        } else {
            Mind::Summon
        });
    }
    match me.get::<NpcAi>()?.intention {
        NpcIntention::Active => Some(Mind::Active),
        NpcIntention::Attack => Some(Mind::Attack),
        // A mob on a `MoveTo` walk (e.g. feared) thinks about nothing until it
        // arrives, or the next think would cancel the flight.
        NpcIntention::MoveTo => None,
    }
}

fn think_summon(world: &mut World, npc_oid: i32) {
    // A fetch errand thinks first and suppresses the follow while it runs.
    if game_loop::servitor::pet_pickup_think(world, npc_oid) {
        return;
    }
    if game_loop::servitor::summon_cast_think(world, npc_oid) {
        return;
    }
    game_loop::servitor::servitor_follow_tick(world, npc_oid);
    if world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.intention == NpcIntention::Attack)
    {
        think_attack(world, npc_oid);
    }
}

fn core_ai_disabled(world: &World, npc_oid: i32) -> bool {
    world.has::<CoreAiDisabled>(npc_oid)
}

pub(crate) fn seed_attack(world: &mut World, npc_oid: i32, target: i32) {
    let target_alive = world
        .objects
        .get_component::<components::stats::Vitals>(&target)
        .is_some_and(|v| !v.dead);
    if !target_alive {
        stop_npc(world, npc_oid);
        return;
    }
    if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
        aggro.0.entry(target).or_default().hate = 1_000_000.0;
    }
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.intention = NpcIntention::Attack;
        ai.attack_timeout_tick = u64::MAX; // commanded attacks don't time out
    }
    think_attack(world, npc_oid);
}

fn players_in_aggro_range(
    world: &World,
    npc_oid: i32,
    region: data::model::region::RegionKey,
    aggro_range: i32,
) -> Vec<i32> {
    let pos = position::position(world, npc_oid);
    let range = f64::from(aggro_range);
    players_in_range_los(world, npc_oid, region, pos.x, pos.y, pos.z, range)
}

pub(super) fn think_active(world: &mut World, npc_oid: i32) {
    let me = world.objects.object(&npc_oid).expect("caller checked");
    let core = me.get::<npc::Npc>().expect("caller checked");
    let is_guard = core.is_guard(&world.data);
    let region = me.get::<components::space::RegionCell>().map(|r| r.0);
    let old_global_aggro = me.get::<NpcAi>().expect("caller checked").global_aggro;
    let global_aggro = old_global_aggro - old_global_aggro.signum();
    let (aggressive, fake_aggressive, aggro_range) = {
        let t = core.template(&world.data);
        // The scan must be monster-only: town guards are flagged aggressive,
        // and without `is_monster` they would attack lawful players. With
        // `ChampionPassive` a champion never seeds hate from the scan.
        let champion_passive =
            world.cfg.champion.enable && world.cfg.champion.passive && core.champion;
        let hostile = t.is_some_and(|t| t.is_monster() && t.is_aggressive)
            && !game_loop::skills::abnormal::is_pacified(me);
        (
            hostile && t.is_some_and(|t| t.aggro_range > 0) && !champion_passive,
            hostile
                && t.is_some_and(|t| t.fake_player.is_some())
                && game_loop::npc::fake_player::is_fake(world, npc_oid),
            t.map_or(0, |t| t.aggro_range),
        )
    };
    if global_aggro != old_global_aggro
        && let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid)
    {
        ai.global_aggro = global_aggro;
    }
    let Some(region) = region else {
        return;
    };

    // A calm mob (negative global aggro) neither seeds hate nor acts on hate it
    // already holds, but still drifts and walks home.
    if fake_aggressive
        && global_aggro >= 0
        && !game_loop::npc::fake_player::think_pickup(world, npc_oid)
    {
        game_loop::npc::fake_player::pick_target(world, npc_oid, aggro_range);
    }

    if aggressive && !fake_aggressive && global_aggro >= 0 {
        let here = position::position(world, npc_oid);
        let mut in_range = players_in_aggro_range(world, npc_oid, region, aggro_range);
        in_range.retain(|&pid| notices_target(world, npc_oid, pid));
        let template_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
        in_range.retain(|&pid| {
            game_loop::quests::dispatch::notify_npc_hate(world, npc_oid, template_id, pid)
        });
        let mut newly_seen: Vec<i32> = Vec::new();
        if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
            for player_oid in in_range {
                let entry = aggro.0.entry(player_oid).or_default();
                if entry.hate == 0.0 {
                    entry.hate = 1.0;
                    newly_seen.push(player_oid);
                }
            }
        }
        if !newly_seen.is_empty() {
            let template_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
            for player_oid in newly_seen {
                game_loop::quests::notify_aggro_range_enter(
                    world,
                    npc_oid,
                    template_id,
                    player_oid,
                );
                game_loop::npc::bosses::queen_ant::on_aggro_range_enter(
                    world,
                    npc_oid,
                    template_id,
                    player_oid,
                );
            }
        }
        // A summon's first sight raises no `onAggroRangeEnter`, and
        // `ON_NPC_HATE` is asked about its owner.
        let mut summons = summons_in_range_los(
            world,
            npc_oid,
            region,
            (here.x, here.y, here.z),
            aggro_range,
        );
        summons.retain(|&summon| {
            let owner = game_loop::servitor::owner_of(world, summon).unwrap_or(0);
            game_loop::quests::dispatch::notify_npc_hate(world, npc_oid, template_id, owner)
        });
        set_hate_for(world, npc_oid, summons);
        game_loop::npc::fake_player::notice_fake_players(world, npc_oid, f64::from(aggro_range));
    }

    // A reputation below zero is the only way a guard aggros a player, since
    // the generic scan is monster-only.
    if global_aggro >= 0 && !fake_aggressive && is_guard {
        guard_aggro_scan(world, npc_oid, region);
        super::perception::guard_mob_scan(world, npc_oid, region);
        game_loop::npc::fake_player::notice_fake_players(world, npc_oid, 500.0);
    }

    if aggro_range > 0
        && let Some(_castle) = game_loop::siege::active_siege_guard_residence(world, npc_oid)
    {
        let mut in_range = players_in_aggro_range(world, npc_oid, region, aggro_range);
        in_range.retain(|&pid| game_loop::siege::attackable_siege_guard(world, npc_oid, pid));
        in_range.retain(|&pid| notices_target(world, npc_oid, pid));
        set_hate_for(world, npc_oid, in_range);
    }

    if global_aggro >= 0 {
        check_hate(world, npc_oid);
        let hated = world
            .objects
            .get_component::<AggroList>(&npc_oid)
            .and_then(AggroList::most_hated);
        if let Some(target) = hated.filter(|_| !core_ai_disabled(world, npc_oid)) {
            let aggro = get_hating(world, npc_oid, target);
            if aggro + f64::from(global_aggro) > 0.0 {
                if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
                    ai.intention = NpcIntention::Attack;
                    ai.attack_timeout_tick = world.tick + ATTACK_TIMEOUT_TICKS;
                }
                super::set_running(world, npc_oid);
            }
            return;
        }
    }

    let may_forget = world.objects.object(&npc_oid).is_some_and(|me| {
        let attacked = me
            .get::<AggroList>()
            .is_some_and(|a| a.0.values().any(|i| i.damage > 0.0));
        attacked
            && me
                .get::<components::stats::Vitals>()
                .is_some_and(|v| v.cur_hp >= f64::from(v.max_hp) && v.cur_mp >= f64::from(v.max_mp))
    });
    if may_forget && world.roll(FORGET_ATTACKERS_RATE) == 0 {
        super::clear_aggro(world, npc_oid);
    }

    let Some(me) = world.objects.object(&npc_oid) else {
        return;
    };
    let activity = me.get::<npc::spawn_scripts::SpawnActivity>();
    if activity.is_some_and(|a| !a.return_home) {
        return;
    }

    // A mob whose target is a dead player stays put: it neither follows its
    // leader nor wanders.
    let target = me.get::<NpcAi>().map_or(0, |ai| ai.target);
    let dead_player_target = target != 0
        && world.objects.has_component::<data::model::Player>(&target)
        && helpers::is_alike_dead(world, target);

    // A minion has no spawn of its own, so it neither walks home nor wanders.
    if let Some(&npc::minions::MinionOf(leader)) = me.get::<npc::minions::MinionOf>() {
        let leader_alive = world
            .objects
            .get_component::<components::stats::Vitals>(&leader)
            .is_some_and(|v| !v.dead)
            && !helpers::is_alike_dead(world, leader);
        if leader_alive && !dead_player_target {
            follow_leader(world, npc_oid, leader);
        }
        return;
    }

    let max_drift = f64::from(world.cfg.npc.max_drift_range);
    let core = me.get::<npc::Npc>().expect("npc");
    let &components::space::Position { x, y, z, .. } = me
        .get::<components::space::Position>()
        .expect("caller checked");
    let spawn = core.spawn_loc;
    let moving = me.has::<components::space::Movement>();
    let t = core.template(&world.data);
    let can_move = t.is_some_and(|t| t.can_move);
    // Raid and grand bosses never wander.
    let random_walk = activity.map_or(t.is_some_and(|t| t.random_walk && !t.is_raid()), |a| {
        a.random_walk
    });
    if !can_move || moving {
        return;
    }
    let dist_sq = f64::from(spawn.0 - x).powi(2) + f64::from(spawn.1 - y).powi(2);
    let invisible = |t: i32| helpers::is_invisible(world, t);
    let holds_target = (world.cfg.npc.attackables_camp_player_corpses || !dead_player_target)
        && !invisible(target)
        && crate::game_loop::space::position::region_cell_of(world, target).is_some()
        && target != 0;
    if dist_sq > max_drift * max_drift && !holds_target {
        if world
            .objects
            .has_component::<npc::walkers::WalkState>(&npc_oid)
            || world
                .objects
                .has_component::<components::combat::Casting>(&npc_oid)
        {
            return;
        }
        super::set_walking(world, npc_oid);
        super::clear_aggro(world, npc_oid);
        super::set_move_to_intention(world, npc_oid, spawn.0, spawn.1, spawn.2);
    } else if dead_player_target {
    } else if random_walk && world.roll(RANDOM_WALK_RATE) == 0 {
        if npc::cast::try_idle_buff(world, npc_oid, false) {
            return;
        }
        random_walk_move(world, npc_oid, (x, y, z), spawn);
    }
}

fn follow_leader(world: &mut World, npc_oid: i32, leader: i32) {
    const MIN_RADIUS: i32 = 30;
    let offset = if npc::minions::is_raid_minion(world, npc_oid) {
        500
    } else {
        200
    };
    let leader_running = world
        .objects
        .get_component::<components::stats::Speeds>(&leader)
        .is_some_and(|s| s.running);
    if leader_running {
        super::set_running(world, npc_oid);
    } else {
        super::set_walking(world, npc_oid);
    }
    let Some((me, lead)) = position::positions_of(world, npc_oid, leader) else {
        return;
    };
    if me.distance_2d(&lead) > f64::from(offset) {
        let x1 = MIN_RADIUS * 2 + world.roll(offset * 2 - MIN_RADIUS * 2 + 1);
        let y1 = x1 + world.roll(offset * 2 - x1 + 1);
        let y1 = (f64::from(y1).powi(2) - f64::from(x1).powi(2))
            .sqrt()
            .to_i32();
        let fold = |base: i32, d: i32| {
            if d > offset + MIN_RADIUS {
                base + d - offset
            } else {
                base - d + MIN_RADIUS
            }
        };
        let (tx, ty) = (fold(lead.x, x1), fold(lead.y, y1));
        move_npc_to(world, npc_oid, tx, ty, lead.z);
    } else if world.roll(RANDOM_WALK_RATE) == 0 {
        npc::cast::try_idle_buff(world, npc_oid, true);
    }
}

fn random_walk_move(world: &mut World, npc_oid: i32, cur: (i32, i32, i32), spawn: (i32, i32, i32)) {
    let drift = world.cfg.npc.max_drift_range;
    // A mob outside the drift radius heads for the spawn point itself.
    let inside = f64::from(cur.0 - spawn.0).hypot(f64::from(cur.1 - spawn.1)) < f64::from(drift);
    let (x1, y1, z1) = if inside {
        // `delta_y` starts in [`delta_x`, 2*drift]; the square root then puts
        // the offset on a quarter arc of the drift circle.
        let delta_x = world.roll(drift * 2);
        let delta_y = delta_x + world.roll(drift * 2 - delta_x + 1);
        let delta_y = (f64::from(delta_y).powi(2) - f64::from(delta_x).powi(2))
            .max(0.0)
            .sqrt()
            .to_i32();
        // The NPC's current z, not the spawn z.
        (
            (delta_x + spawn.0) - drift,
            (delta_y + spawn.1) - drift,
            cur.2,
        )
    } else {
        spawn
    };

    let (vx, vy, vz) = world
        .geo_of(npc_oid)
        .get_valid_location(cur.0, cur.1, cur.2, x1, y1, z1);
    let from_spawn_sq = f64::from(vx - spawn.0).powi(2) + f64::from(vy - spawn.1).powi(2);
    if from_spawn_sq <= f64::from(drift) * f64::from(drift) {
        move_npc_to(world, npc_oid, vx, vy, vz);
    }
}

/// `Distrust` replaces the whole attack think: no hate, leash, faction call or
/// cast.
fn think_attack_distrusted(world: &mut World, npc_oid: i32, forced: i32) {
    let alive = world
        .objects
        .get_component::<components::stats::Vitals>(&forced)
        .is_some_and(|v| !v.dead);
    if !alive {
        super::set_active_intention(world, npc_oid);
        return;
    }
    let (Some(attacker), Some(victim)) = (
        game_loop::combat::combatant(world, npc_oid),
        game_loop::combat::combatant(world, forced),
    ) else {
        super::set_active_intention(world, npc_oid);
        return;
    };
    let range = f64::from(attacker.atk_range) + victim.collision_radius;
    let Some((npos, tpos)) = position::positions_of(world, npc_oid, forced) else {
        return;
    };
    if npos.distance_3d(&tpos) > range {
        chase(world, npc_oid, forced, range);
        return;
    }
    if !crate::game_loop::space::position::can_see_object(world, npc_oid, &npos, forced, &tpos) {
        return;
    }
    let mid_swing = world
        .objects
        .get_component::<components::combat::AttackState>(&npc_oid)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if mid_swing {
        return;
    }
    game_loop::combat::do_auto_attack(world, npc_oid, forced);
}

pub(super) fn think_attack(world: &mut World, npc_oid: i32) {
    let now = world.tick;

    // A casting mob does nothing else. `try_cast` returning `false` for a
    // second cast would otherwise fall through to the chase and swing below.
    if world
        .objects
        .has_component::<components::combat::Casting>(&npc_oid)
    {
        return;
    }

    if let Some(&components::combat::DistrustTarget(forced)) =
        world
            .objects
            .get_component::<components::combat::DistrustTarget>(&npc_oid)
    {
        think_attack_distrusted(world, npc_oid, forced);
        return;
    }

    if world.cfg.npc.aggro_distance_check_enabled && npc_leash_return_home(world, npc_oid) {
        return;
    }
    if core_ai_disabled(world, npc_oid) {
        return;
    }

    check_hate(world, npc_oid);
    let target = world
        .objects
        .get_component::<AggroList>(&npc_oid)
        .and_then(AggroList::most_hated);
    let Some(target_oid) = target else {
        super::set_active_intention(world, npc_oid);
        return;
    };

    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.target = target_oid;
    }

    let target_alive = world
        .objects
        .get_component::<components::stats::Vitals>(&target_oid)
        .is_some_and(|v| !v.dead);
    if !target_alive {
        if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
            aggro.0.remove(&target_oid);
        }
        return;
    }

    // The aggro list is not cleared on timeout; a mob in combat, or with nobody
    // watching, teleports back to its spawn.
    if world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.attack_timeout_tick < now)
    {
        super::set_active_unless_fake(world, npc_oid);
        let Some(npc) = world.objects.get_component::<npc::Npc>(&npc_oid) else {
            return;
        };
        let spawn = npc.spawn_loc;
        let is_monster = npc
            .template(&world.data)
            .is_some_and(data::npc_data::NpcTemplate::is_monster);
        let in_combat = game_loop::combat::has_attack_stance(world, npc_oid);
        let players_visible = {
            let Some(region) = position::region_cell_of(world, npc_oid) else {
                return;
            };
            world.players_visible_from(region).next().is_some()
        };
        let has_spawn = !world
            .objects
            .has_component::<npc::minions::MinionOf>(&npc_oid);
        if is_monster
            && has_spawn
            && helpers::instance_of(world, npc_oid) == 0
            && (in_combat || !players_visible)
        {
            npc::relocate_npc(world, npc_oid, spawn.0, spawn.1, spawn.2, 0);
        }
        return;
    }

    // A running swing blocks only the next swing: the mob must keep thinking
    // and casting through it, or casters lose most of their skill rolls.
    let mid_swing = world
        .objects
        .get_component::<components::combat::AttackState>(&npc_oid)
        .is_some_and(|st| st.attack_end_tick > now);

    {
        let Some((npos, tpos)) = position::positions_of(world, npc_oid, target_oid) else {
            return;
        };
        if !crate::game_loop::space::position::can_see_object(
            world, npc_oid, &npos, target_oid, &tpos,
        ) {
            let can_move = npc::npc_template(world, npc_oid).is_some_and(|t| t.can_move);
            if can_move && npos.distance_3d(&tpos) < CHASE_UNSEEN_RANGE {
                move_npc_to(world, npc_oid, tpos.x, tpos.y, tpos.z);
            }
            return;
        }
    }

    // No faction call here: it fires when the blow lands.
    if npc::cast::try_suicide(world, npc_oid, target_oid) {
        return;
    }

    if shuffle_off_a_stacked_mob(world, npc_oid, target_oid) {
        return;
    }
    if archer_backs_off(world, npc_oid, target_oid) {
        return;
    }
    // Target chaos can swap the target, so it is re-read afterwards.
    if raid_target_chaos(world, npc_oid) {
        return;
    }

    if npc::cast::try_cast(world, npc_oid, target_oid) {
        return;
    }

    let Some(attacker) = game_loop::combat::combatant(world, npc_oid) else {
        return;
    };
    let Some(victim) = game_loop::combat::combatant(world, target_oid) else {
        return;
    };
    // An archer engages at the flat bow range, not its template attack range,
    // and a mob still moving engages at twice its reach.
    let combined_collision = attacker.collision_radius + victim.collision_radius;
    let moving = world
        .objects
        .has_component::<components::space::Movement>(&npc_oid);
    let reach = if ai_type_of(world, npc_oid) == AiType::Archer {
        f64::from(NPC_BOW_RANGE) + combined_collision
    } else if moving {
        (f64::from(attacker.atk_range) + combined_collision) * 2.0
    } else {
        f64::from(attacker.atk_range) + combined_collision
    };
    let dist_sq =
        f64::from(victim.x - attacker.x).powi(2) + f64::from(victim.y - attacker.y).powi(2);

    let can_move = world
        .objects
        .get_component::<npc::Npc>(&npc_oid)
        .expect("npc")
        .template(&world.data)
        .is_some_and(|t| t.can_move);
    // After picking a new target it swings without re-testing the range.
    let mut target_oid = target_oid;
    if dist_sq > reach * reach {
        if can_move && check_target(world, npc_oid, target_oid) {
            chase(world, npc_oid, target_oid, reach);
            return;
        }
        match target_reconsider(world, npc_oid) {
            Some(t) => target_oid = t,
            None => return,
        }
    }

    if mid_swing {
        return;
    }

    if world
        .objects
        .has_component::<components::space::Movement>(&npc_oid)
    {
        world
            .objects
            .remove_component::<components::space::Movement>(&npc_oid);
        let (Some(pos), Some(region)) = (
            maybe_position(world, npc_oid),
            position::region_cell_of(world, npc_oid),
        ) else {
            return;
        };
        broadcast::broadcast_near_region_in(
            world,
            region,
            helpers::instance_of(world, npc_oid),
            &server_packets::stop_move(npc_oid, pos.x, pos.y, pos.z, pos.heading),
        );
    }
    game_loop::combat::do_auto_attack(world, npc_oid, target_oid);
}
