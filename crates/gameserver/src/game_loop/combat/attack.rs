use super::apply_door_damage;
use super::combatant;
use super::crit_damage_auto;
use super::crit_rate_position_mul;
use super::is_npc_oid;
use super::refresh_attack_stance;
use super::shots_bonus_of;
use super::vitals_of;
use super::wields_two_handed;
use super::{apply_attack_damage, defence_rates};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::stats::Stat;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::combat::AttackState;
use data::model::components::combat::Intent;
use data::model::formulas;
use data::model::inventory::PaperdollSlot;
use data::model::movement::get_position;
use data::model::ticks::ms_to_ticks;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

pub(crate) fn do_auto_attack(world: &mut World, attacker_oid: i32, target_oid: i32) {
    let Some(attacker) = combatant(world, attacker_oid) else {
        return;
    };
    let Some(target) = combatant(world, target_oid) else {
        return;
    };
    if attacker.dead || target.dead {
        return;
    }
    // Also stops an attack loop that was already running when the stun landed.
    if !npc::is_summon(world, attacker_oid)
        && (crate::game_loop::skills::abnormal::is_blocked_from_actions(world, attacker_oid)
            || crate::game_loop::skills::abnormal::is_physical_attack_muted(world, attacker_oid))
    {
        return;
    }
    // A non-playable mid-swing refuses too: NPC AIs think on every event, and
    // would otherwise restart the swing several times a tick.
    let is_playable = npc::is_summon(world, attacker_oid)
        || world
            .objects
            .has_component::<data::model::Player>(&attacker_oid);
    if !is_playable
        && world
            .objects
            .get_component::<AttackState>(&attacker_oid)
            .is_some_and(|st| st.attack_end_tick > world.tick)
    {
        return;
    }

    if refuses_swing(world, attacker_oid, target_oid) {
        return;
    }
    crate::game_loop::skills::effects::control::stop_effects_on_action(world, attacker_oid);

    let seen = position::positions_of(world, attacker_oid, target_oid)
        .is_none_or(|(a, t)| position::can_see_object(world, attacker_oid, &a, target_oid, &t));
    if !seen {
        if let Some(client_id) = helpers::client_for_player(world, attacker_oid) {
            crate::game_loop::helpers::send_sm_and_action_failed(
                world,
                client_id,
                sm_ids::CANNOT_SEE_TARGET,
                &[],
            );
        }
        if world
            .objects
            .has_component::<data::model::Player>(&attacker_oid)
        {
            super::set_player_idle_intention(world, attacker_oid);
        } else {
            world.objects.remove_component::<Intent>(&attacker_oid);
            if world
                .objects
                .has_component::<data::model::npc::Npc>(&attacker_oid)
                && !helpers::is_playable(world, attacker_oid)
            {
                npc::ai::set_active_intention(world, attacker_oid);
            }
        }
        return;
    }

    // A weapon that cannot strike keeps the intent; `AttackDormant` holds the
    // every-tick think.
    let non_attack_weapon = world
        .objects
        .get_component::<data::model::Player>(&attacker_oid)
        .filter(|p| !p.is_gm(&world.data))
        .and_then(|_| {
            world
                .objects
                .get_component::<data::model::inventory::Inventory>(&attacker_oid)
        })
        .map(|inv| inv.paperdoll_item_id(PaperdollSlot::RHand))
        .filter(|&rhand| rhand != 0 && !world.data.item_data.is_attack_weapon(rhand));
    if let Some(rhand) = non_attack_weapon {
        let sm = if world.data.item_data.weapon_type(rhand)
            == data::item_data::kinds::WeaponType::FishingRod
        {
            sm_ids::YOU_LOOK_ODDLY_AT_THE_FISHING_POLE_IN_DISBELIEF_AND_REALIZE_THAT_YOU_CAN_T_ATTACK_ANYTHING_WITH_THIS
        } else {
            sm_ids::THAT_WEAPON_CANNOT_PERFORM_ANY_ATTACKS
        };
        if let Some(client_id) = helpers::client_for_player(world, attacker_oid) {
            helpers::send_sm_and_action_failed(world, client_id, sm, &[]);
        }
        if world.objects.has_component::<Intent>(&attacker_oid) {
            world.objects.add_components(
                &attacker_oid,
                data::model::components::combat::AttackDormant,
            );
        }
        return;
    }

    let weapon_id = active_weapon_id(world, attacker_oid);
    let weapon_type = if weapon_id != 0 {
        world.data.item_data.weapon_type(weapon_id)
    } else {
        data::item_data::kinds::WeaponType::None
    };
    let attack_type = super::ranged::attack_type(world, attacker_oid);

    // The reload delay applies to any creature holding a ranged weapon, so
    // never to an NPC.
    if super::ranged::is_ranged(weapon_type)
        && let Err(why) = super::ranged::prepare_ranged_shot(world, attacker_oid, weapon_type)
    {
        super::ranged::report_refusal(world, attacker_oid, why);
        return;
    }

    let time_atk = formulas::timing::calculate_time_between_attacks(attacker.p_atk_spd);
    let two_handed = wields_two_handed(world, attacker_oid);
    let time_to_hit =
        formulas::timing::calculate_time_to_hit(time_atk, attack_type, two_handed, false);
    let time_to_second_hit =
        formulas::timing::calculate_time_to_hit(time_atk, attack_type, two_handed, true);

    position::face(
        world,
        attacker_oid,
        (attacker.x, attacker.y),
        (target.x, target.y),
    );

    if is_npc_oid(attacker_oid) {
        crate::game_loop::servitor::recharge_shots(world, attacker_oid, true);
    } else {
        recharge_soulshots(world, attacker_oid);
    }

    // A dual weapon rolls miss, shield, crit and damage twice, each hit at half
    // damage; the first hit that lands consumes the soulshot and its boost
    // covers the rest of the swing.
    let is_dual = matches!(
        attack_type,
        data::item_data::kinds::WeaponType::Dual
            | data::item_data::kinds::WeaponType::DualBlunt
            | data::item_data::kinds::WeaponType::DualDagger
            | data::item_data::kinds::WeaponType::DualFist
    );
    let swing = Swing {
        attacker_oid,
        attacker: &attacker,
        attack_type,
        ranged_weapon: super::ranged::is_ranged(weapon_type),
    };

    let mut rolled: Vec<(i32, bool, bool, i32, bool, bool)> = Vec::new();
    let mut shot_consumed = false;
    for _ in 0..if is_dual { 2 } else { 1 } {
        let (miss, crit, damage, blocked) = roll_hit(
            world,
            &swing,
            (target_oid, &target),
            is_dual,
            &mut shot_consumed,
        );
        rolled.push((target_oid, miss, crit, damage, shot_consumed, blocked));
    }
    for extra in sweep_targets(world, attacker_oid, target_oid, weapon_id) {
        let Some(extra_target) = combatant(world, extra) else {
            continue;
        };
        let (miss, crit, damage, blocked) = roll_hit(
            world,
            &swing,
            (extra, &extra_target),
            false,
            &mut shot_consumed,
        );
        rolled.push((extra, miss, crit, damage, shot_consumed, blocked));
    }

    // A hit rolled before the shot was spent carries grade 0. S80/S84 count as
    // S, R95/R99 as R.
    let weapon_grade = world.data.item_data.get(weapon_id).map_or(0, |t| {
        use data::item_data::kinds::CrystalType;
        match t.crystal_type.plus() {
            CrystalType::R => 6,
            CrystalType::Event => 0,
            other => other.level(),
        }
    });

    let mut hits: Vec<server_packets::AttackHit> = Vec::new();
    for &(hit_target, miss, crit, damage, ss, blocked) in &rolled {
        hits.push(server_packets::AttackHit {
            target_object_id: hit_target,
            damage,
            miss,
            crit,
            soulshot: ss,
            ss_grade: if ss { weapon_grade } else { 0 },
            blocked,
        });
    }

    let now = world.tick;
    // Always added: it carries the counter that aborts a pending hit.
    if !world.objects.has_component::<AttackState>(&attacker_oid) {
        world
            .objects
            .add_components(&attacker_oid, AttackState::default());
    }
    if let Some(st) = world
        .objects
        .get_component_mut::<AttackState>(&attacker_oid)
    {
        st.attack_end_tick = now + ms_to_ticks(time_atk);
        st.finish_cancelled = false;
    }
    let swing_seq = world
        .objects
        .get_component::<AttackState>(&attacker_oid)
        .map_or(0, |st| st.swing_seq);
    for (i, hit) in hits.iter().enumerate() {
        let hit_ms = if is_dual && i == 1 {
            time_to_second_hit
        } else {
            time_to_hit
        };
        world.scheduler.schedule(
            now + ms_to_ticks(hit_ms),
            ScheduledTask::AttackHit {
                swing_seq,
                attacker: attacker_oid,
                target: hit.target_object_id,
                damage: hit.damage,
                miss: hit.miss,
                crit: hit.crit,
            },
        );
    }
    if is_npc_oid(attacker_oid) {
        world.scheduler.schedule(
            now + ms_to_ticks(time_atk),
            ScheduledTask::NpcAttackReady {
                npc_oid: attacker_oid,
            },
        );
    } else {
        world.scheduler.schedule(
            now + ms_to_ticks(time_atk),
            ScheduledTask::AttackFinish {
                object_id: attacker_oid,
                swing_seq,
            },
        );
    }

    let soulshot_visual = players_inventory(world, attacker_oid)
        .map_or(0, data::model::brooch_jewel::soulshot_visual_substitute);
    let pkt = server_packets::attack(
        attacker_oid,
        soulshot_visual,
        &hits,
        attacker.x,
        attacker.y,
        attacker.z,
        target.x,
        target.y,
        target.z,
    );
    if is_npc_oid(attacker_oid) {
        let Some(region) = position::region_cell_of(world, attacker_oid) else {
            return;
        };
        broadcast::broadcast_near_region_in(
            world,
            region,
            helpers::instance_of(world, attacker_oid),
            &pkt,
        );
    } else {
        broadcast::broadcast_including_self(world, attacker_oid, &pkt);
    }

    // The acting player of a summon is its owner, so a pet's swing flags and
    // stances the owner. Nothing happens from inside a PVP zone or on oneself.
    let actor = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
    if world.objects.has_component::<data::model::Player>(&actor)
        && actor != target_oid
        && !crate::game_loop::combat::pvp::inside_pvp_zone(world, actor)
    {
        refresh_attack_stance(world, actor);
        crate::game_loop::combat::pvp::update_pvp_status_target(world, actor, target_oid);
    }
    crate::game_loop::npc::fake_player::flag_on_strike(world, attacker_oid, target_oid);
    if world
        .objects
        .has_component::<data::model::Player>(&attacker_oid)
    {
        crate::game_loop::npc::fake_player::flag_striker(world, attacker_oid, target_oid);
    }
}

struct Swing<'a> {
    attacker_oid: i32,
    attacker: &'a super::Combatant,
    attack_type: data::item_data::kinds::WeaponType,
    ranged_weapon: bool,
}

/// Returns (miss, crit, damage, blocked); `blocked` covers both a shield block
/// and an HP-blocked target.
fn roll_hit(
    world: &mut World,
    swing: &Swing,
    (target_oid, target): (i32, &super::Combatant),
    half_damage: bool,
    shot_consumed: &mut bool,
) -> (bool, bool, i32, bool) {
    let attacker = swing.attacker;
    let position = get_position(attacker.x, attacker.y, target.x, target.y, target.heading);
    let condition = super::hit_condition(world, attacker, target, position);
    let miss_roll = world.roll(1000);
    let miss =
        formulas::physical::calc_hit_miss(attacker.accuracy, target.evasion, condition, miss_roll);
    if !*shot_consumed && !miss {
        *shot_consumed = if is_npc_oid(swing.attacker_oid) {
            crate::game_loop::servitor::uncharge_soulshot(world, swing.attacker_oid)
        } else {
            world
                .objects
                .get_component_mut::<data::model::Player>(&swing.attacker_oid)
                .is_some_and(|p| p.uncharge_shot(data::model::ShotType::Soulshots))
        };
    }
    if miss {
        super::send_shield_message(world, target_oid, formulas::physical::SHIELD_NONE);
        return (true, false, 0, false);
    }
    let shots_bonus = shots_bonus_of(world, swing.attacker_oid);
    let (crit, dmg, shield) = roll_landed_hit(
        world,
        (swing.attacker_oid, attacker),
        (target_oid, target),
        swing.attack_type,
        swing.ranged_weapon,
        position,
        *shot_consumed,
        shots_bonus,
    );
    super::send_shield_message(world, target_oid, shield);
    let dmg = if half_damage { dmg / 2.0 } else { dmg };
    let blocked = shield != formulas::physical::SHIELD_NONE
        || crate::game_loop::skills::abnormal::is_hp_blocked(world, target_oid);
    (false, crit, dmg.to_i32(), blocked)
}

/// The active weapon id, 0 for none. An NPC and a servitor hold none, whatever
/// the template shows in `rhand`.
pub(crate) fn active_weapon_id(world: &World, oid: i32) -> i32 {
    if let Some(inv) = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&oid)
    {
        return inv.paperdoll_item_id(PaperdollSlot::RHand);
    }
    if !world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&oid)
    {
        return 0;
    }
    crate::game_loop::servitor::owner_of(world, oid)
        .and_then(|owner| {
            world
                .objects
                .get_component::<data::model::inventory::PetInventory>(&owner)
        })
        .map_or(0, |pi| pi.0.paperdoll_item_id(PaperdollSlot::RHand))
}

/// True when the swing is refused. A siege ally or a target now in a peace zone
/// also drops the attack.
fn refuses_swing(world: &mut World, attacker_oid: i32, target_oid: i32) -> bool {
    if !super::target::is_targetable(world, target_oid) {
        return true;
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
    let player = world
        .objects
        .has_component::<data::model::Player>(&player)
        .then_some(player);
    let client = player.and_then(|p| helpers::client_for_player(world, p));
    let attacker_is_npc = world
        .objects
        .has_component::<data::model::npc::Npc>(&attacker_oid)
        && !helpers::is_playable(world, attacker_oid);
    let drop_attack = |world: &mut World| {
        if player == Some(attacker_oid) {
            super::set_player_idle_intention(world, attacker_oid);
        } else {
            world.objects.remove_component::<Intent>(&attacker_oid);
        }
        if attacker_is_npc {
            npc::ai::set_active_intention(world, attacker_oid);
        }
    };
    let surrounding = match (
        position::region_cell_of(world, attacker_oid),
        position::region_cell_of(world, target_oid),
    ) {
        (Some(a), Some(b)) => (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1,
        _ => true,
    };
    let attacker_is_player = world
        .objects
        .has_component::<data::model::Player>(&attacker_oid);
    if (attacker_is_npc && helpers::is_alike_dead(world, target_oid))
        || !surrounding
        || (attacker_is_player && helpers::is_dead(world, target_oid))
    {
        drop_attack(world);
        if let Some(cid) = client {
            helpers::send_action_failed(world, cid);
        }
        return true;
    }
    let cannot_attack_form = world
        .data
        .transforms
        .get(crate::game_loop::admin::transforms::transform_id_of(
            world,
            attacker_oid,
        ))
        .is_some_and(|t| !t.can_attack);
    if cannot_attack_form {
        if let Some(cid) = client {
            helpers::send_action_failed(world, cid);
        }
        return true;
    }
    let Some(player) = player else {
        return false;
    };
    if crate::game_loop::combat::pvp::is_siege_friend(world, player, target_oid) {
        if let Some(cid) = client {
            helpers::send_sm_and_action_failed(
                world,
                cid,
                sm_ids::FORCE_ATTACK_IS_IMPOSSIBLE_AGAINST_A_TEMPORARY_ALLIED_MEMBER_DURING_A_SIEGE,
                &[],
            );
        }
        return true;
    }
    if crate::game_loop::space::zones::is_inside_peace_zone(world, attacker_oid, target_oid) {
        drop_attack(world);
        if let Some(cid) = client {
            helpers::send_action_failed(world, cid);
        }
        return true;
    }
    let team_of = |oid: i32| {
        world
            .objects
            .get_component::<data::model::Player>(&oid)
            .map(|p| (p.on_event, p.on_solo_event, p.team))
    };
    if let Some((true, false, team)) = team_of(player)
        && helpers::is_playable(world, target_oid)
        && team_of(crate::game_loop::combat::pvp::acting_player(
            world, target_oid,
        ))
        .is_some_and(|(_, _, t)| t == team)
    {
        if let Some(cid) = client {
            helpers::send_action_failed(world, cid);
        }
        return true;
    }
    false
}

fn sweep_targets(world: &World, attacker_oid: i32, main_target: i32, weapon_id: i32) -> Vec<i32> {
    let max_targets = helpers::stat_add(world, attacker_oid, Stat::AttackCountMax).to_i32() + 1;
    if max_targets <= 1 {
        return Vec::new();
    }
    let single = Stat::PhysicalPolearmTargetSingle;
    if helpers::stat_value(world, attacker_oid, single, 0.0) > 0.0 {
        return Vec::new();
    }
    let (radius, angle) = sweep_radius_angle(world, attacker_oid, weapon_id);
    if radius <= 0 || angle <= 0 {
        return Vec::new();
    }
    let Some(origin) = maybe_position(world, attacker_oid) else {
        return Vec::new();
    };
    let Some(region) = position::region_cell_of(world, attacker_oid) else {
        return Vec::new();
    };
    let heading_deg = f64::from(origin.heading) * 360.0 / 65536.0;
    let instance = helpers::instance_of(world, attacker_oid);

    let candidates: Vec<i32> = world
        .players_visible_from(region)
        .chain(world.npcs_visible_from(region))
        .chain(world.doors_visible_from(region))
        .collect();
    let mut out = Vec::new();
    let mut room = max_targets - 1;
    for candidate in candidates {
        if room <= 0 {
            break;
        }
        if candidate == main_target || candidate == attacker_oid {
            continue;
        }
        if helpers::instance_of(world, candidate) != instance {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        if pos.distance_3d(&origin) > f64::from(radius) {
            continue;
        }
        let dead = match world
            .objects
            .get_component::<data::model::door::Door>(&candidate)
        {
            Some(door) => door.current_hp <= 0,
            None => {
                vitals_of(world, candidate).is_none() || helpers::is_alike_dead(world, candidate)
            }
        };
        if dead {
            continue;
        }
        if !super::target::attackable::is_auto_attackable(world, attacker_oid, candidate) {
            continue;
        }
        // The angle difference takes the short way round, so a target just
        // across heading 0 is not skipped.
        let direction = f64::from(pos.y - origin.y)
            .atan2(f64::from(pos.x - origin.x))
            .to_degrees();
        let mut delta = (direction - heading_deg).abs() % 360.0;
        if delta > 180.0 {
            delta = 360.0 - delta;
        }
        if delta > f64::from(angle) {
            continue;
        }
        out.push(candidate);
        room -= 1;
    }
    out
}

pub(super) fn recharge_soulshots(world: &mut World, player_oid: i32) {
    let charged = helpers::player(world, player_oid)
        .is_some_and(|p| p.is_charged_shot(data::model::ShotType::Soulshots));
    if !charged {
        crate::game_loop::items::recharge_shots(world, player_oid, true, false, false);
    }
}

pub(crate) fn players_inventory(
    world: &World,
    object_id: i32,
) -> Option<&data::model::inventory::Inventory> {
    helpers::player(world, object_id)?;
    world.comp_opt(object_id)
}

pub(crate) fn weapon_or_fists(world: &World, object_id: i32, weapon_id: i32) -> i32 {
    match helpers::player(world, object_id) {
        Some(p) if weapon_id == 0 => p.fists_item_id(),
        _ => weapon_id,
    }
}

fn sweep_radius_angle(world: &World, attacker_oid: i32, weapon_id: i32) -> (i32, i32) {
    if helpers::is_playable(world, attacker_oid) {
        let weapon_id = weapon_or_fists(world, attacker_oid, weapon_id);
        if let Some(t) = world.data.item_data.get(weapon_id) {
            return (t.attack_radius, t.attack_angle);
        }
        return (40, 0);
    }
    let angle = npc::npc_template(world, attacker_oid).map_or(0, |t| t.base_attack_angle);
    (40, angle)
}

/// Cancels the swing in flight by bumping the attacker's swing counter, since
/// the scheduler cannot cancel; the stale hit is dropped when it fires.
pub(crate) fn abort_attack(world: &mut World, object_id: i32) {
    let now = world.tick;
    let Some(st) = world.objects.get_component_mut::<AttackState>(&object_id) else {
        return;
    };
    if st.attack_end_tick <= now {
        return;
    }
    st.swing_seq = st.swing_seq.wrapping_add(1);
    st.finish_cancelled = true;
    if let Some(cid) = helpers::client_for_player(world, object_id) {
        helpers::send_action_failed(world, cid);
    }
}

pub(crate) fn handle_attack_hit(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: i32,
    miss: bool,
    crit: bool,
    swing_seq: u64,
) {
    if world
        .objects
        .get_component::<AttackState>(&attacker)
        .is_some_and(|st| st.swing_seq != swing_seq)
    {
        return;
    }
    let attacker_alive = vitals_of(world, attacker).map(|v| !v.dead);
    if attacker_alive != Some(true) {
        return;
    }
    if !miss {
        if is_npc_oid(attacker) {
            crate::game_loop::servitor::recharge_shots(world, attacker, true);
        } else {
            crate::game_loop::items::recharge_shots(world, attacker, true, false, false);
        }
    }
    // The siege is re-checked because the hit can outlive it; a gate broken
    // since the swing began takes nothing.
    if world
        .objects
        .has_component::<data::model::door::Door>(&target)
    {
        if !super::target_is_dead(world, target)
            && crate::game_loop::siege::attackable_door(world, attacker, target)
        {
            apply_door_damage(
                world,
                attacker,
                target,
                damage,
                super::DamageHit {
                    critical: crit,
                    ..Default::default()
                },
            );
        }
        return;
    }
    let target_alive = vitals_of(world, target).map(|v| !v.dead);
    if target_alive != Some(true) {
        return;
    }

    if miss {
        // A miss gives the target no combat stance.
        crate::game_loop::skills::effects::fire_avoid_triggers(world, attacker, target);
        return;
    }
    if arrow_blocked(world, attacker, target) {
        return;
    }

    let damage = super::do_attack_multipliers(world, attacker, target, f64::from(damage), false);
    apply_attack_damage(world, attacker, target, damage, false, crit, None, 0);
    crate::game_loop::npc::doppelganger::on_summoner_offense(world, attacker, target);

    crate::game_loop::skills::effects::fire_option_attack_triggers(world, attacker, target, crit);
    if crit {
        crate::game_loop::items::item_skills::apply_conditional_skills(
            world,
            attacker,
            target,
            None,
            data::item_data::template::ItemSkillType::OnCriticalSkill,
        );
    }
    wipe_cp_on_cursed_hit(world, attacker, target);
}

fn wipe_cp_on_cursed_hit(world: &mut World, attacker: i32, target: i32) {
    use crate::game_loop::items::cursed_weapon::is_cursed;
    let Some(hero) = world
        .objects
        .get_component::<data::model::Player>(&attacker)
        .map(|p| p.is_hero)
    else {
        return;
    };
    if crate::game_loop::skills::abnormal::is_hp_blocked(world, target)
        || !(is_cursed(world, attacker) || (hero && is_cursed(world, target)))
    {
        return;
    }
    let Some(pv) = world
        .objects
        .get_component_mut::<data::model::components::stats::PlayerVitals>(&target)
    else {
        return;
    };
    pv.cur_cp = 0.0;
    helpers::send_to_player(
        world,
        target,
        server_packets::status_update(
            target,
            true,
            0,
            &[(server_packets::status_update_type::CUR_CP, 0)],
        ),
    );
    crate::game_loop::party::notify_party_vitals(world, target);
}

fn arrow_blocked(world: &World, attacker: i32, target: i32) -> bool {
    let weapon_id = active_weapon_id(world, attacker);
    if weapon_id == 0 || !super::ranged::is_ranged(world.data.item_data.weapon_type(weapon_id)) {
        return false;
    }
    let Some((a, t)) = position::positions_of(world, attacker, target) else {
        return false;
    };
    if crate::game_loop::space::position::can_see_object(world, attacker, &a, target, &t) {
        return false;
    }
    helpers::send_sm_to_player(
        world,
        target,
        sm_ids::YOU_HAVE_AVOIDED_C1_S_ATTACK,
        &[SmParam::Text(helpers::object_name(world, attacker))],
    );
    helpers::send_sm_bare_to_player(world, attacker, sm_ids::YOU_HAVE_MISSED);
    true
}

pub(crate) fn attacker_display_name(world: &World, attacker: i32) -> SmParam {
    if let Some(p) = world
        .objects
        .get_component::<data::model::Player>(&attacker)
    {
        SmParam::PlayerName(p.shown_name().to_string())
    } else if let Some(t) = npc::npc_template(world, attacker) {
        SmParam::NpcName(t.id)
    } else {
        SmParam::Text(String::new())
    }
}

pub(crate) fn roll_landed_hit(
    world: &mut World,
    (attacker_oid, attacker): (i32, &super::Combatant),
    (target_oid, target): (i32, &super::Combatant),
    attack_type: data::item_data::kinds::WeaponType,
    ranged_weapon: bool,
    position: data::model::movement::Position,
    ss: bool,
    shots_bonus: f64,
) -> (bool, f64, u8) {
    let shield = super::roll_block(
        world,
        (attacker_oid, target_oid),
        target.holds_shield,
        target.shield_rate,
        target.con_bonus,
        super::ranged::is_ranged(attack_type),
    );
    let crit_roll = world.roll(1000);
    let (def_crit_rate, def_crit_add) = defence_rates(
        world,
        target_oid,
        Stat::DefenceCriticalRate,
        Stat::DefenceCriticalRateAdd,
    );
    let crit = formulas::physical::calc_auto_attack_crit(
        attacker.crit_stat,
        def_crit_rate,
        def_crit_add,
        position,
        crit_rate_position_mul(world, attacker_oid, position),
        attacker.z,
        target.z,
        crate::game_loop::skills::effects::creature_level(world, attacker_oid),
        crate::game_loop::skills::effects::creature_level(world, target_oid),
        world.data.combat_caps.max_p_crit_rate,
        crit_roll,
    );
    let r = attacker.random_dmg;
    let rand_roll = if r > 0 { world.roll(2 * r + 1) - r } else { 0 };
    let eff_pdef = target.p_def
        + if shield == formulas::physical::SHIELD_SUCCEED {
            target.shield_def
        } else {
            0.0
        };
    let dmg = if shield == formulas::physical::SHIELD_PERFECT {
        1.0
    } else {
        formulas::physical::calc_auto_attack_damage(
            attacker.p_atk,
            formulas::physical::random_damage_multiplier(rand_roll),
            position,
            eff_pdef,
            crit,
            crit_damage_auto(world, attacker_oid, target_oid, position),
            ss,
            shots_bonus,
            ranged_weapon,
            crate::game_loop::skills::effects::calc_attack_trait_bonus(
                world,
                attacker_oid,
                target_oid,
            ),
            crate::game_loop::skills::effects::attribute_mod_no_skill(
                world,
                attacker_oid,
                target_oid,
            ),
            crate::game_loop::skills::effects::pvp_pve_bonus(world, attacker_oid, target_oid, None),
            helpers::stat_mul(world, attacker_oid, Stat::AutoAttackDamageBonus),
        )
    };
    (crit, dmg, shield)
}
