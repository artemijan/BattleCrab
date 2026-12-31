use crate::game_loop::combat::combatant;
use crate::game_loop::combat::refresh_attack_stance;
use crate::game_loop::combat::wields_two_handed;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::skills::effects::target_p_def;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components;
use data::model::formulas;
use data::model::movement;
use data::model::ticks::ms_to_ticks;
use network::server_packets;

pub(super) fn do_door_swing(world: &mut World, attacker_oid: i32, door_oid: i32) {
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

    let door_pdef = target_p_def(world, door_oid);
    let damage = formulas::physical::calc_auto_attack_damage(
        attacker.p_atk,
        1.0,
        movement::Position::Front,
        door_pdef,
        false,
        formulas::physical::CritDamage::default(),
        false,
        1.0,
        crate::game_loop::combat::ranged::is_ranged(
            crate::game_loop::combat::ranged::equipped_weapon_type(world, attacker_oid)
                .unwrap_or_default(),
        ),
        1.0,
        1.0,
        1.0,
        helpers::stat_mul(
            world,
            attacker_oid,
            data::model::stats::Stat::AutoAttackDamageBonus,
        ),
    )
    .to_i32();

    crate::game_loop::space::position::face(
        world,
        attacker_oid,
        (attacker.x, attacker.y),
        (dpos.x, dpos.y),
    );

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

    let hit = server_packets::AttackHit {
        target_object_id: door_oid,
        damage,
        miss: false,
        crit: false,
        soulshot: false,
        ss_grade: 0,
        blocked: false,
    };
    // Doors roll no miss, crit or shield.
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

pub(crate) fn apply_door_damage(
    world: &mut World,
    attacker_oid: i32,
    door_oid: i32,
    damage: i32,
    hit: crate::game_loop::combat::DamageHit,
) {
    crate::game_loop::siege::doors::call_defenders(world, door_oid, attacker_oid);
    // A wall outside an instance takes damage only from a siege weapon
    // servitor; every other hit is lost without events or a message.
    if wall_refuses(world, attacker_oid, door_oid) {
        return;
    }
    let _ = crate::game_loop::combat::fire_damage_events(
        world,
        attacker_oid,
        door_oid,
        f64::from(damage),
        hit,
    );
    // A blocked hit cuts nothing, but the damage message still goes out.
    let blocked = (!hit.dot && crate::game_loop::skills::abnormal::is_hp_blocked(world, door_oid))
        || crate::game_loop::combat::damage::gm_cannot_give_damage(world, attacker_oid);
    if !blocked {
        crate::game_loop::siege::damage_door(world, door_oid, damage);
    }
    crate::game_loop::combat::send_damage_message(world, attacker_oid, door_oid, damage, hit);
}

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
