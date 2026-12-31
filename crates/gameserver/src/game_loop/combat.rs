use commons::number::ToNumber;
use data::model::components::combat::AttackState;
use data::model::components::space::{Collision, Position};
use data::model::components::stats::{CombatStats, Vitals};
use data::model::formulas;

use data::model::movement;

use data::model::stats::BaseStat;

use network::server_packets;

use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;

use crate::game_loop::helpers::{stat_add, stat_mul};

pub(crate) mod attack;
mod damage;
pub(crate) mod damage_message;
pub(crate) mod death;
pub(crate) mod duel;
mod intent;
pub mod pvp;
pub(in crate::game_loop) mod ranged;
pub(crate) mod spawn_protection;
pub(in crate::game_loop) mod target;

pub(crate) use attack::{abort_attack, attacker_display_name, do_auto_attack, handle_attack_hit};
pub(crate) use damage::{
    DamageHit, apply_attack_damage, apply_attack_hit, apply_physical_damage, do_attack_multipliers,
    fire_damage_events, npc_receive::ATTACK_TIMEOUT_TICKS, npc_receive::npc_wake_on_attacked,
    player_receive::player_receive_damage_ex,
};
#[cfg(test)]
pub(crate) use damage::{npc_receive::npc_receive_damage, player_receive::player_receive_damage};
pub(crate) use damage_message::send_damage_message;

use crate::game_loop::net::broadcast;
pub(crate) use intent::{
    ai_target::ai_target, ai_target::cast_target_reachable, ai_target::clear_player_ai,
    ai_target::drop_attack_intent, ai_target::forget_queued_actions,
    ai_target::forget_queued_skill, ai_target::gone_target_spot, ai_target::intends_attack,
    ai_target::is_mid_swing, ai_target::keep_leaving_target_spot, ai_target::player_forget_object,
    ai_target::players_forget_object, ai_target::set_player_idle_intention, attack_intent,
    chase::arm_arrived_revalidate, chase::arrived_revalidate, chase::pawn_destination,
    chase::stop_follow, chase::take_chase_path_reply, door::apply_door_damage,
    handle_attack_request, interact::NORMAL_FOLLOW_PERIOD_MS, interact::start_follow_intent,
    interact::start_interact_intent, interact::start_pickup_intent, player_cast_think,
    player_combat_tick, resume_attack_intent, run_queued_action, start_attack_intent,
};

pub(crate) const COMBAT_STANCE_TICKS: u64 = 150;

pub(crate) fn is_npc_oid(object_id: i32) -> bool {
    object_id >= crate::game_loop::npc::FIRST_NPC_OBJECT_ID
}

pub(crate) fn vitals_of(world: &World, object_id: i32) -> Option<&Vitals> {
    world.objects.get_component::<Vitals>(&object_id)
}

pub(crate) fn hp_percent_of(world: &World, object_id: i32) -> i32 {
    vitals_of(world, object_id).map_or(100, |v| {
        data::model::max_vitals::hp_percent_of(v.cur_hp, v.max_hp)
    })
}

/// A breached siege gate (0 HP) and a vanished object both count as dead.
pub(crate) fn target_is_dead(world: &World, object_id: i32) -> bool {
    if let Some(door) = world
        .objects
        .get_component::<data::model::door::Door>(&object_id)
    {
        return door.current_hp <= 0;
    }
    vitals_of(world, object_id).is_none_or(|v| v.dead)
}

pub(crate) struct Combatant {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    pub collision_radius: f64,
    pub dead: bool,
    pub p_atk: f64,
    pub p_def: f64,
    pub crit_stat: f64,
    pub accuracy: i32,
    pub evasion: i32,
    pub p_atk_spd: i32,
    pub random_dmg: i32,
    pub atk_range: i32,
    pub shield_def: f64,
    /// Block rate already multiplied by the CON bonus; 0 without a shield.
    pub shield_rate: f64,
    pub con_bonus: f64,
    pub holds_shield: bool,
}

impl Combatant {
    pub(crate) fn position(&self) -> Position {
        Position {
            x: self.x,
            y: self.y,
            z: self.z,
            heading: self.heading,
        }
    }
}

pub(crate) fn hit_condition(
    world: &World,
    attacker: &Combatant,
    target: &Combatant,
    position: data::model::movement::Position,
) -> f64 {
    let is_night = data::model::game_time::is_night_at(world.now_millis());
    let bonus = &world.data.hit_condition_bonus;
    bonus.condition_bonus(attacker.z, target.z, position, is_night)
}

pub(crate) fn door_collision_radius(world: &World, door_id: i32) -> f64 {
    world
        .data
        .door_data
        .get(door_id)
        .map_or(0.0, |t| f64::from(t.collision_radius))
}
pub(crate) fn stationary_pawn(pos: &Position) -> Combatant {
    Combatant {
        x: pos.x,
        y: pos.y,
        z: pos.z,
        heading: pos.heading,
        collision_radius: 0.0,
        dead: false,
        p_atk: 0.0,
        p_def: 0.0,
        crit_stat: 0.0,
        accuracy: 0,
        evasion: 0,
        p_atk_spd: 0,
        random_dmg: 0,
        atk_range: 0,
        shield_def: 0.0,
        shield_rate: 0.0,
        con_bonus: 1.0,
        holds_shield: false,
    }
}
pub(crate) fn combatant(world: &World, object_id: i32) -> Option<Combatant> {
    if let Some(door) = world
        .objects
        .get_component::<data::model::door::Door>(&object_id)
    {
        let pos = world.objects.get_component::<Position>(&object_id)?;
        let p_def = world
            .data
            .door_data
            .get(door.door_id)
            .map_or(0.0, |t| f64::from(t.p_def));
        return Some(Combatant {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            heading: pos.heading,
            collision_radius: door_collision_radius(world, door.door_id),
            dead: door.current_hp <= 0,
            p_atk: 0.0,
            p_def,
            crit_stat: 40.0,
            accuracy: 0,
            evasion: 0,
            p_atk_spd: 300,
            random_dmg: 0,
            atk_range: 40,
            shield_def: 0.0,
            shield_rate: 0.0,
            con_bonus: 1.0,
            holds_shield: false,
        });
    }
    if world
        .objects
        .has_component::<data::model::static_object::StaticObj>(&object_id)
    {
        let pos = world.objects.get_component::<Position>(&object_id)?;
        return Some(stationary_pawn(pos));
    }
    let pos = world.objects.get_component::<Position>(&object_id)?;
    let collision = world.objects.get_component::<Collision>(&object_id)?;
    let vitals = world.objects.get_component::<Vitals>(&object_id)?;
    let cs = world.objects.get_component::<CombatStats>(&object_id)?;
    let (shield_def, shield_rate, con_bonus, holds_shield) = shield_stats(world, object_id);
    Some(Combatant {
        x: pos.x,
        y: pos.y,
        z: pos.z,
        heading: pos.heading,
        collision_radius: collision.radius,
        dead: vitals.dead,
        p_atk: cs.p_atk,
        p_def: cs.p_def,
        crit_stat: cs.crit_hit,
        accuracy: cs.accuracy,
        // Read per attack, not from the cached `CombatStats`: the move-type
        // evasion applies only while running.
        evasion: cs.evasion + move_type_evasion_bonus(world, object_id),
        p_atk_spd: cs.p_atk_spd,
        random_dmg: cs.random_dmg,
        atk_range: cs.atk_range,
        shield_def,
        shield_rate,
        con_bonus,
        holds_shield,
    })
}

pub(crate) fn defence_rates(
    world: &World,
    target_oid: i32,
    rate: data::model::stats::Stat,
    add: data::model::stats::Stat,
) -> (f64, f64) {
    use crate::game_loop::helpers::{stat_add, stat_mul};
    (
        stat_mul(world, target_oid, rate) + stat_add(world, target_oid, rate),
        stat_add(world, target_oid, add),
    )
}

/// 1.0 for an attacker without a positional crit-rate stat.
pub(crate) fn crit_rate_position_mul(
    world: &World,
    object_id: i32,
    position: movement::Position,
) -> f64 {
    world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&object_id)
        .and_then(|m| {
            m.by_position
                .get(&(data::model::stats::Stat::CriticalRate, position))
                .copied()
        })
        .unwrap_or(1.0)
}

pub(crate) fn crit_damage_auto(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    position: movement::Position,
) -> formulas::physical::CritDamage {
    let stats = CritDamageStats::read(world, attacker_oid, target_oid, position);
    formulas::physical::CritDamage {
        mul: formulas::physical::crit_damage_mul(
            stats.mul * stats.position_mul,
            stats.vulnerability,
        ),
        add: formulas::physical::crit_damage_add(stats.add, stats.defence_add),
    }
}

struct CritDamageStats {
    mul: f64,
    position_mul: f64,
    vulnerability: f64,
    add: f64,
    defence_add: f64,
}

impl CritDamageStats {
    fn read(
        world: &World,
        attacker_oid: i32,
        target_oid: i32,
        position: movement::Position,
    ) -> Self {
        use data::model::components::stats::StatModifiers;
        use data::model::stats::Stat;
        Self {
            mul: stat_mul(world, attacker_oid, Stat::CriticalDamage),
            position_mul: world.comp_or(attacker_oid, 1.0, |m: &StatModifiers| {
                m.position_value(Stat::CriticalDamage, position)
            }),
            vulnerability: stat_mul(world, target_oid, Stat::DefenceCriticalDamage),
            add: stat_add(world, attacker_oid, Stat::CriticalDamageAdd),
            defence_add: stat_add(world, target_oid, Stat::DefenceCriticalDamageAdd),
        }
    }
}

/// For blows the position and vulnerability multipliers count half:
/// `((v-1)/2)+1`.
pub(crate) fn blow_crit_damage(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    position: movement::Position,
) -> formulas::physical::BlowCritDamage {
    let stats = CritDamageStats::read(world, attacker_oid, target_oid, position);
    formulas::physical::BlowCritDamage {
        mult: stats.mul
            * (((stats.position_mul - 1.0) / 2.0) + 1.0)
            * (((stats.vulnerability - 1.0) / 2.0) + 1.0),
        // A blow keeps the plain sum of the two adds, without the `max(0, add -
        // defAdd)` clamp.
        p_atk_add: (stats.add + stats.defence_add)
            * (crit_damage_skill(world, attacker_oid, target_oid, false) / 2.0),
    }
}

pub(crate) fn crit_damage_skill(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    magic: bool,
) -> f64 {
    use data::model::stats::Stat;
    let mul_of = |oid: i32, s: Stat| stat_mul(world, oid, s);
    let (attack_stat, defence_stat) = if magic {
        (Stat::MagicCriticalDamage, Stat::DefenceMagicCriticalDamage)
    } else {
        (
            Stat::PhysicalSkillCriticalDamage,
            Stat::DefencePhysicalSkillCriticalDamage,
        )
    };
    formulas::physical::crit_damage_mul(
        mul_of(attacker_oid, attack_stat),
        mul_of(target_oid, defence_stat),
    )
}

pub(crate) fn crit_damage_add_skill(
    world: &World,
    attacker_oid: i32,
    target_oid: i32,
    magic: bool,
) -> f64 {
    use crate::game_loop::helpers::stat_add;
    use data::model::stats::Stat;
    let (attack_stat, defence_stat) = if magic {
        (
            Stat::MagicCriticalDamageAdd,
            Stat::DefenceMagicCriticalDamageAdd,
        )
    } else {
        (
            Stat::PhysicalSkillCriticalDamageAdd,
            Stat::DefencePhysicalSkillCriticalDamageAdd,
        )
    };
    formulas::physical::crit_damage_add(
        stat_add(world, attacker_oid, attack_stat),
        stat_add(world, target_oid, defence_stat),
    )
}

fn move_type_evasion_bonus(world: &World, object_id: i32) -> i32 {
    let Some(mods) = world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&object_id)
    else {
        return 0;
    };
    let move_type = crate::game_loop::stats::regen::move_type_of(world, object_id);
    mods.move_type_value(data::model::stats::Stat::EvasionRate, move_type)
        .to_i32()
}

pub(crate) fn send_shield_message(world: &World, target_oid: i32, shield: u8) {
    use data::model::formulas::physical::{SHIELD_PERFECT, SHIELD_SUCCEED};
    let id = match shield {
        SHIELD_SUCCEED => network::server_packets::sm_ids::YOUR_SHIELD_DEFENSE_HAS_SUCCEEDED,
        SHIELD_PERFECT => {
            network::server_packets::sm_ids::YOUR_EXCELLENT_SHIELD_DEFENSE_WAS_A_SUCCESS
        }
        _ => return,
    };
    crate::game_loop::helpers::send_sm_bare_to_player(world, target_oid, id);
}

pub(crate) fn roll_shield_use(world: &mut World, attacker_oid: i32, target_oid: i32) -> u8 {
    let (_, shield_rate, con_bonus, holds_shield) = shield_stats(world, target_oid);
    let ranged = ranged::is_ranged(ranged::attack_type(world, attacker_oid));
    let shield = roll_block(
        world,
        (attacker_oid, target_oid),
        holds_shield,
        shield_rate,
        con_bonus,
        ranged,
    );
    send_shield_message(world, target_oid, shield);
    shield
}

pub(crate) fn roll_block(
    world: &mut World,
    (attacker_oid, target_oid): (i32, i32),
    holds_shield: bool,
    shield_rate: f64,
    con_bonus: f64,
    ranged: bool,
) -> u8 {
    use data::model::formulas::physical::{SHIELD_NONE, calc_shield_use};
    if !holds_shield || outside_shield_arc(world, attacker_oid, target_oid) {
        return SHIELD_NONE;
    }
    let rate = if ranged {
        shield_rate * 1.3
    } else {
        shield_rate
    };
    let rate_roll = world.roll(100);
    let perfect_roll = if rate > f64::from(rate_roll) {
        world.roll(100)
    } else {
        0
    };
    calc_shield_use(
        shield_rate,
        con_bonus,
        ranged,
        false,
        rate_roll,
        perfect_roll,
    )
}

/// The angle difference is taken around the circle, so headings on both sides
/// of 0 compare correctly.
fn outside_shield_arc(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    if crate::game_loop::skills::abnormal::shields_from_all_angles(world, target_oid) {
        return false;
    }
    let Some((a, t)) = positions_of(world, attacker_oid, target_oid) else {
        return false;
    };
    let bearing = f64::from(a.y - t.y)
        .atan2(f64::from(a.x - t.x))
        .to_degrees();
    let off = (bearing - crate::game_loop::skills::affect::heading_to_degree(t.heading))
        .rem_euclid(360.0);
    off.min(360.0 - off) > 60.0
}

pub(crate) fn shield_stats(world: &World, object_id: i32) -> (f64, f64, f64, bool) {
    use data::model::components::stats::{BaseStats, StatModifiers};
    use data::model::inventory::{Inventory, PaperdollSlot};
    use data::model::stats::Stat;
    let Some(base) = world.objects.get_component::<BaseStats>(&object_id) else {
        return npc_shield_stats(world, object_id);
    };
    let con_bonus = world.data.stat_bonus.bonus(BaseStat::Con, base.con);
    let shield = world
        .objects
        .get_component::<Inventory>(&object_id)
        .and_then(|inv| {
            inv.paperdoll_item(PaperdollSlot::LHand)
                .map(|it| it.item_id)
        })
        .filter(|&id| is_shield_item(world, id))
        .and_then(|id| world.data.item_data.item_stats(id));
    // Without an equipped shield, shield-defence buffs contribute nothing.
    let Some(shield) = shield else {
        return (0.0, 0.0, con_bonus, false);
    };
    let (def, rate) = (
        f64::from(shield.shield_def.unwrap_or(0)),
        f64::from(shield.shield_rate.unwrap_or(0)),
    );
    let (def, rate) = match world.objects.get_component::<StatModifiers>(&object_id) {
        Some(mods) => (
            data::model::stat_finalize::finalize(mods, Stat::ShieldDefence, def),
            data::model::stat_finalize::finalize(mods, Stat::ShieldDefenceRate, rate),
        ),
        None => (def, rate),
    };
    (def, rate * con_bonus, con_bonus, true)
}

/// Arrows and sigils in the left hand block nothing and spend no roll.
fn is_shield_item(world: &World, item_id: i32) -> bool {
    use data::item_data::kinds::{ArmorType, ItemKind};
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|it| it.kind == ItemKind::Armor)
        && world.data.item_data.armor_type(item_id) != ArmorType::Sigil
}

fn npc_shield_stats(world: &World, object_id: i32) -> (f64, f64, f64, bool) {
    let Some(t) = crate::game_loop::npc::npc_template(world, object_id) else {
        return (0.0, 0.0, 1.0, false);
    };
    let con_bonus = world.data.stat_bonus.bonus(BaseStat::Con, t.base_con);
    if t.lhand == 0 || !is_shield_item(world, t.lhand) {
        return (0.0, 0.0, con_bonus, false);
    }
    (
        t.base_shld_def,
        t.base_shld_rate * con_bonus,
        con_bonus,
        true,
    )
}

/// A servitor's shots stay at 1 whatever its master wields; only a player's own
/// weapon enchant moves the number.
pub(crate) fn shots_bonus_of(world: &World, object_id: i32) -> f64 {
    use data::model::components::stats::CombatStats;
    world
        .objects
        .get_component::<CombatStats>(&object_id)
        .map_or(
            1.0,
            data::model::components::stats::CombatStats::shots_bonus,
        )
}

pub(crate) fn distance_2d(a: &Combatant, b: &Combatant) -> f64 {
    (f64::from(b.x - a.x).powi(2) + f64::from(b.y - a.y).powi(2)).sqrt()
}

pub(crate) fn refresh_attack_stance(world: &mut World, player_object_id: i32) {
    if !world
        .objects
        .has_component::<data::model::Player>(&player_object_id)
    {
        if let Some(owner) = crate::game_loop::servitor::owner_of(world, player_object_id) {
            if owner != player_object_id {
                refresh_attack_stance(world, owner);
            }
        } else {
            npc_client_start_auto_attack(world, player_object_id);
        }
        return;
    }
    let now = world.tick;
    let Some(st) = world
        .objects
        .get_component_mut::<AttackState>(&player_object_id)
    else {
        return;
    };
    let was_in_stance = st.stance_until_tick > now;
    st.stance_until_tick = now + COMBAT_STANCE_TICKS;
    if !was_in_stance {
        for summon in crate::game_loop::servitor::summons_of(world, player_object_id) {
            broadcast::broadcast_from(world, summon, &server_packets::auto_attack_start(summon));
        }
        broadcast::broadcast_including_self(
            world,
            player_object_id,
            &server_packets::auto_attack_start(player_object_id),
        );
    }
}

pub(crate) fn npc_client_start_auto_attack(world: &mut World, npc_oid: i32) {
    let attackable = crate::game_loop::npc::npc_template(world, npc_oid)
        .is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    if !attackable
        || world
            .objects
            .has_component::<data::model::components::combat::CoreAiDisabled>(&npc_oid)
    {
        return;
    }
    let now = world.tick;
    let Some(st) = world.objects.get_component_mut::<AttackState>(&npc_oid) else {
        return;
    };
    let start = !st.auto_attacking;
    st.auto_attacking = true;
    st.stance_until_tick = now + COMBAT_STANCE_TICKS;
    if start {
        broadcast::broadcast_from(world, npc_oid, &server_packets::auto_attack_start(npc_oid));
    }
}

/// `AutoAttackStop` only; the stance task keeps running and sends its own stop
/// at expiry.
pub(crate) fn npc_client_stop_auto_attack(world: &mut World, npc_oid: i32) {
    let Some(st) = world.objects.get_component_mut::<AttackState>(&npc_oid) else {
        return;
    };
    if !st.auto_attacking {
        return;
    }
    st.auto_attacking = false;
    broadcast::broadcast_from(world, npc_oid, &server_packets::auto_attack_stop(npc_oid));
}

/// On stun, sleep or paralysis: `AutoAttackStop` goes out even if not in
/// stance, and the stance task is removed so no second stop follows.
pub(crate) fn on_action_blocked(world: &mut World, object_id: i32) {
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::auto_attack_stop(object_id),
    );
    if crate::game_loop::servitor::owner_of(world, object_id).is_some_and(|o| o != object_id) {
        return;
    }
    if let Some(st) = world.objects.get_component_mut::<AttackState>(&object_id) {
        st.stance_until_tick = 0;
        st.auto_attacking = false;
    }
}

pub(crate) fn stance_tick(world: &mut World) {
    let now = world.tick;
    let mut expired: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&data::model::Player, &AttackState)>(|(p, st)| {
            if st.stance_until_tick != 0 && st.stance_until_tick <= now {
                expired.push(p.object_id);
            }
        });
    let mut expired_npcs: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&data::model::npc::Npc, &mut AttackState)>(|(n, mut st)| {
            if st.stance_until_tick != 0 && st.stance_until_tick <= now {
                st.stance_until_tick = 0;
                st.auto_attacking = false;
                expired_npcs.push(n.object_id);
            }
        });
    for npc_oid in expired_npcs {
        broadcast::broadcast_from(world, npc_oid, &server_packets::auto_attack_stop(npc_oid));
    }
    for object_id in expired {
        if let Some(st) = world.objects.get_component_mut::<AttackState>(&object_id) {
            st.stance_until_tick = 0;
        }
        broadcast::broadcast_including_self(
            world,
            object_id,
            &server_packets::auto_attack_stop(object_id),
        );
        for summon in crate::game_loop::servitor::summons_of(world, object_id) {
            broadcast::broadcast_from(world, summon, &server_packets::auto_attack_stop(summon));
        }
    }
}

pub(crate) fn wields_two_handed(world: &World, attacker_oid: i32) -> bool {
    world
        .objects
        .get_component::<data::model::inventory::Inventory>(&attacker_oid)
        .is_some_and(|inv| {
            let rhand = inv.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand);
            rhand != 0
                && world
                    .data
                    .item_data
                    .get(rhand)
                    .is_some_and(|t| t.body_part == data::item_data::SLOT_LR_HAND)
        })
}

/// Whether the actor is in combat stance; this is what refuses logout. For an
/// NPC it is the auto-attack flag, not the stance task.
pub(crate) fn has_attack_stance(world: &World, object_id: i32) -> bool {
    if let Some(owner) = crate::game_loop::servitor::owner_of(world, object_id)
        && owner != object_id
    {
        return has_attack_stance(world, owner);
    }
    let is_player = world
        .objects
        .has_component::<data::model::Player>(&object_id);
    world
        .objects
        .get_component::<AttackState>(&object_id)
        .is_some_and(|st| {
            if is_player {
                st.stance_until_tick > world.tick
            } else {
                st.auto_attacking
            }
        })
}
