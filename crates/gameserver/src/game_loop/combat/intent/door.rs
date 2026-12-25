//! Melee against siege gates: the door swing (`DoorAction`'s attack path), door
//! damage and `Door.reduceCurrentHp`'s wall gate.

use crate::game_loop::combat::combatant;
use crate::game_loop::combat::refresh_attack_stance;
use crate::game_loop::combat::wields_two_handed;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::skills::effects::target_p_def;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::components;
use data::model::formulas;
use data::model::movement;
use data::model::ticks::ms_to_ticks;
use network::server_packets;

/// A player's melee swing against a targeted siege gate — the in-reach half of
/// the `DoorAction` attack path, called from `player_attack_think` once the
/// chase (`chase_target`) has closed the distance. Doors don't roll
/// miss/crit/shield and have no AI, so this is a straight pAtk-vs-pDef hit
/// (front, no shot); paced by the attacker's swing period so the loop
/// auto-repeats until the gate breaches, and the damage lands at the swing's
/// `timeToHit` through the same queued-hit machinery as `do_auto_attack`
/// (so an abort mid-swing drops it).
pub(super) fn do_door_swing(world: &mut World, attacker_oid: i32, door_oid: i32) {
    // Re-check the siege gate (the loop can outlive the siege ending).
    if !crate::game_loop::siege::attackable_door(world, attacker_oid, door_oid) {
        world
            .objects
            .remove_component::<components::combat::Intent>(&attacker_oid);
        return;
    }
    let Some(attacker) = combatant(world, attacker_oid) else {
        return;
    };
    let Some(dpos) = maybe_position(world, door_oid) else {
        return;
    };

    // Damage: pAtk vs the door's pDef (front, no crit, no shot).
    let door_pdef = target_p_def(world, door_oid);
    let damage = formulas::physical::calc_auto_attack_damage(
        attacker.p_atk,
        1.0,
        movement::Position::Front,
        door_pdef,
        false,
        // A door swing never crits, so the crit stats are never read.
        formulas::physical::CritDamage::default(),
        false,
        // No shot is spent on a door, so `SHOTS_BONUS` never multiplies
        // anything — Java's `ssBonus` is a flat 1 on the `ss == false` arm.
        1.0,
        // Doors are hit with whatever is in hand; the weapon mod still
        // applies, so a bow batters a gate on 154 like it does anything else.
        crate::game_loop::combat::ranged::is_ranged(
            crate::game_loop::combat::ranged::equipped_weapon_type(world, attacker_oid)
                .unwrap_or_default(),
        ),
        // A door is not a creature: it carries no traits, no elements and no
        // pvp/pve side, so all three multipliers are their identity.
        1.0,
        1.0,
        1.0,
        helpers::stat_mul(
            world,
            attacker_oid,
            data::model::stats::Stat::AutoAttackDamageBonus,
        ),
    ) as i32;

    // Face the gate (Java `doAttack` `setHeading`).
    let heading =
        movement::calculate_heading((dpos.x - attacker.x) as f64, (dpos.y - attacker.y) as f64);
    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&attacker_oid)
    {
        pos.heading = heading;
    }

    // Pace the loop: hold the next swing for the attacker's attack period and
    // fire the swing-end hook (queued action), exactly like `do_auto_attack`.
    let time_atk = formulas::timing::calculate_time_between_attacks(attacker.p_atk_spd);
    let now = world.tick;
    let mut swing_seq = 0;
    if let Some(st) = world
        .objects
        .get_component_mut::<components::combat::AttackState>(&attacker_oid)
    {
        st.attack_end_tick = now + ms_to_ticks(time_atk);
        st.finish_cancelled = false;
        swing_seq = st.swing_seq;
    }
    world.scheduler.schedule(
        now + ms_to_ticks(time_atk),
        ScheduledTask::AttackFinish {
            object_id: attacker_oid,
            swing_seq,
        },
    );
    // Land the damage at `timeToHit`, like a creature swing (Java `doAttack`
    // schedules `onHitTimeNotDual`); the shared `AttackHit` task carries the
    // door branch, and the seq guard drops it if the swing is aborted.
    let two_handed = wields_two_handed(world, attacker_oid);
    let time_to_hit = formulas::timing::calculate_time_to_hit(
        time_atk,
        crate::game_loop::combat::ranged::attack_type(world, attacker_oid),
        two_handed,
        false,
    );
    world.scheduler.schedule(
        now + ms_to_ticks(time_to_hit),
        ScheduledTask::AttackHit {
            attacker: attacker_oid,
            target: door_oid,
            damage,
            miss: false,
            crit: false,
            swing_seq,
        },
    );

    // Broadcast the swing.
    let hit = server_packets::AttackHit {
        target_object_id: door_oid,
        damage,
        miss: false,
        crit: false,
        soulshot: false,
        ss_grade: 0,
        blocked: false,
    };
    // A door swing is a player's (`player_attack_think`): the brooch-jewel
    // substitute applies as on any other `Attack`.
    let soulshot_visual = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&attacker_oid)
        .map_or(0, data::model::brooch_jewel::soulshot_visual_substitute);
    let pkt = server_packets::attack(
        attacker_oid,
        soulshot_visual,
        std::slice::from_ref(&hit),
        attacker.x,
        attacker.y,
        attacker.z,
        dpos.x,
        dpos.y,
        dpos.z,
    );
    broadcast::broadcast_including_self(world, attacker_oid, &pkt);
    refresh_attack_stance(world, attacker_oid);
}

/// Apply damage to a siege door's HP; `siege::damage_door` pushes the
/// refreshed door status to nearby clients and handles a breach.
/// Shared by the melee swing (`do_door_swing`) and offensive skills
/// (`skills::effects::apply_skill_damage`).
///
/// `Door.reduceCurrentHp` hands a non-wall door straight to
/// `Creature.reduceCurrentHp`, so a gate hit publishes the damage events like
/// any other.
pub(crate) fn apply_door_damage(
    world: &mut World,
    attacker_oid: i32,
    door_oid: i32,
    damage: i32,
    hit: crate::game_loop::combat::DamageHit,
) {
    // `Creature.doAttack` / `SkillCaster`: `notifyAction(ATTACKED)` on the
    // door's `DoorAI` before the damage lands.
    crate::game_loop::siege::doors::call_defenders(world, door_oid, attacker_oid);
    // `Door.reduceCurrentHp`: a wall outside an instance takes damage only
    // from a siege weapon servitor (golem, cannon); every other hit is lost
    // before `Creature.reduceCurrentHp` (no events, no HP change, and no
    // damage message — `sendDamageMessage` is the last line of that method,
    // and no other attack path sends one; round 51). The wall flag was not
    // read, so players broke the castle walls by hand.
    if wall_refuses(world, attacker_oid, door_oid) {
        return;
    }
    // A door carries no buffs, so nothing overrides the amount.
    let _ = crate::game_loop::combat::fire_damage_events(
        world,
        attacker_oid,
        door_oid,
        f64::from(damage),
        hit,
    );
    // `DoorStatus` is `CreatureStatus`: a door under a GM's `//invul`
    // (`isHpBlocked`, DoT aside) and a GM whose access level gives no damage
    // cut nothing, but the damage message still goes out (round 51).
    let blocked = (!hit.dot && crate::game_loop::skills::abnormal::is_hp_blocked(world, door_oid))
        || crate::game_loop::combat::damage::gm_cannot_give_damage(world, attacker_oid);
    // `Door.broadcastStatusUpdate` overrides the creature one: the HP goes out
    // in `damage_door`'s `StaticObjectInfo` + `DoorStatusUpdate`, and no plain
    // `StatusUpdate` follows.
    if !blocked {
        crate::game_loop::siege::damage_door(world, door_oid, damage);
    }
    crate::game_loop::combat::send_damage_message(world, attacker_oid, door_oid, damage, hit);
}

/// Whether `Door.reduceCurrentHp`'s wall gate drops this hit: the door is a
/// wall (`isWall`), not in an instance, and the attacker is not a servitor of
/// the `SIEGE_WEAPON` race.
fn wall_refuses(world: &World, attacker_oid: i32, door_oid: i32) -> bool {
    let is_wall = world
        .objects
        .get_component::<data::model::door::Door>(&door_oid)
        .and_then(|d| world.data.door_data.get(d.door_id))
        .is_some_and(|t| t.is_wall);
    if !is_wall || helpers::instance_of(world, door_oid) != 0 {
        return false;
    }
    let siege_weapon = world
        .objects
        .has_component::<data::model::components::summons::ServitorOf>(&attacker_oid)
        && crate::game_loop::npc::npc_template(world, attacker_oid)
            .and_then(|t| t.race)
            .is_some_and(|r| r == data::enums::Race::SiegeWeapon as i32);
    !siege_weapon
}
