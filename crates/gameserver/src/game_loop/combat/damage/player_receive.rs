use super::{DamageHit, apply_physical_damage, gm_cannot_give_damage};
use crate::game_loop::combat::attacker_display_name;
use crate::game_loop::combat::is_npc_oid;
use crate::game_loop::combat::refresh_attack_stance;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::distance::collision_radius;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::components::stats::PlayerVitals;
use data::model::components::stats::Vitals;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

/// The servitor's share needs a first servitor within 1000 units and is capped
/// at its HP - 1, so the transfer never kills it.
fn transfer_damage_to_servitor(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
) -> (f64, i32) {
    let percent = helpers::stat_add(
        world,
        player_oid,
        data::model::stats::Stat::TransferDamageSummonPercent,
    );
    if percent <= 0.0 {
        return (damage, 0);
    }
    let Some(servitor) = crate::game_loop::servitor::first_servitor(world, player_oid) else {
        return (damage, 0);
    };
    if !crate::game_loop::space::distance::within_3d(world, player_oid, servitor, 1000.0) {
        return (damage, 0);
    }
    let servitor_hp = world
        .objects
        .get_component::<Vitals>(&servitor)
        .map_or(0, |v| v.cur_hp.to_i32());
    let transferred =
        helpers::whole_percent(damage.to_i32(), percent.to_i32()).min(servitor_hp - 1);
    if transferred <= 0 {
        return (damage, 0);
    }
    let moved = transferred;
    let transferred = f64::from(transferred);
    apply_physical_damage(
        world,
        attacker_oid,
        servitor,
        transferred,
        DamageHit {
            overload: true,
            ..DamageHit::default()
        },
    );
    (damage - transferred, moved)
}

const ARCANE_SHIELD: i32 = 1556;

/// `None` when MP paid for the whole hit. MP is charged the rest of the hit
/// after the shield's share, so a 60% shield spends MP on 40% and HP takes
/// nothing.
fn mana_shield(world: &mut World, player_oid: i32, damage: f64) -> Option<f64> {
    let percent = helpers::stat_value(
        world,
        player_oid,
        data::model::stats::Stat::ManaShieldPercent,
        0.0,
    );
    let share = helpers::whole_percent(damage.to_i32(), percent.to_i32());
    if share <= 0 {
        return Some(damage);
    }
    let mp_damage = (damage - f64::from(share)).trunc();
    let cur_mp = world
        .objects
        .get_component::<Vitals>(&player_oid)
        .map_or(0.0, |v| v.cur_mp);
    if mp_damage > cur_mp {
        helpers::send_sm_bare_to_player(
            world,
            player_oid,
            sm_ids::MP_BECAME_0_AND_THE_ARCANE_SHIELD_IS_DISAPPEARING,
        );
        crate::game_loop::skills::effects::handle_buff_expire(world, player_oid, ARCANE_SHIELD);
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&player_oid) {
            v.cur_mp = 0.0;
        }
        crate::game_loop::skills::effects::broadcast_vitals(world, player_oid);
        return Some(mp_damage - cur_mp);
    }
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&player_oid) {
        v.cur_mp -= mp_damage;
    }
    crate::game_loop::skills::effects::broadcast_vitals(world, player_oid);
    helpers::send_sm_to_player(
        world,
        player_oid,
        sm_ids::ARCANE_SHIELD_DECREASED_YOUR_MP_BY_S1_INSTEAD_OF_HP,
        &[SmParam::Int(mp_damage.to_i32())],
    );
    None
}

/// The share goes to a living caster within 1000: a party mate of a player
/// victim, or for a summon a member of its owner's party or the lone owner.
/// Capped at the caster's HP - 1. HP takes only the part CP did not pay, so
/// damage-taken modifiers cannot push the share past the cap.
pub(super) fn transfer_damage_to_player(
    world: &mut World,
    victim: i32,
    attacker_oid: i32,
    damage: f64,
) -> f64 {
    use crate::game_loop::space::distance::{distance_2d, within_3d_collision};
    let Some(caster) = world
        .objects
        .get_component::<data::model::components::combat::TransferDamageTo>(&victim)
        .map(|t| t.0)
    else {
        return damage;
    };
    let owner = crate::game_loop::servitor::owner_of(world, victim);
    let anchor = owner.unwrap_or(victim);
    let in_party = crate::game_loop::party::party_members(world, anchor).is_some();
    let linked = if in_party {
        caster != victim && crate::game_loop::party::same_party(world, anchor, caster)
    } else {
        owner == Some(caster)
    };
    if !linked
        || helpers::is_dead(world, caster)
        || !within_3d_collision(world, victim, caster, 1000.0)
    {
        return damage;
    }
    let stat = data::model::stats::Stat::TransferDamageToPlayer;
    let percent = if world
        .objects
        .has_component::<data::model::components::stats::StatModifiers>(&victim)
    {
        helpers::stat_value(world, victim, stat, 0.0)
    } else {
        crate::game_loop::skills::effects::damage::npc_buff_stat(world, victim, stat).0
    };
    let caster_hp = world
        .objects
        .get_component::<Vitals>(&caster)
        .map_or(0.0, |v| v.cur_hp);
    let transfer =
        helpers::whole_percent(damage.to_i32(), percent.to_i32()).min(caster_hp.to_i32() - 1);
    if transfer <= 0 {
        return damage;
    }
    let members_in_range = crate::game_loop::party::party_members(world, caster)
        .unwrap_or_default()
        .into_iter()
        .filter(|&m| m != caster)
        .filter(|&m| {
            distance_2d(world, m, caster).is_some_and(|d| {
                d <= 1000.0 + collision_radius(world, m) + collision_radius(world, caster)
            })
        })
        .count()
        .to_i32();
    let mut hp_damage = transfer;
    if (helpers::is_playable(world, attacker_oid)
        || crate::game_loop::npc::fake_player::is_fake(world, attacker_oid))
        && let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&caster)
        && pv.cur_cp > 0.0
    {
        let cp = pv.cur_cp.min(f64::from(transfer));
        pv.cur_cp -= cp;
        hp_damage -= cp.to_i32();
        crate::game_loop::skills::effects::broadcast_vitals(world, caster);
    }
    let share = if !in_party {
        hp_damage
    } else if members_in_range > 0 {
        hp_damage / members_in_range
    } else {
        return damage;
    };
    player_receive_damage_ex(
        world,
        caster,
        attacker_oid,
        f64::from(share),
        DamageHit {
            direct_to_hp: true,
            ..DamageHit::default()
        },
    );
    damage - f64::from(transfer)
}

#[cfg(test)]
pub(crate) fn player_receive_damage(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
) {
    player_receive_damage_ex(
        world,
        player_oid,
        attacker_oid,
        damage,
        DamageHit::default(),
    );
}

pub(crate) fn player_receive_damage_ex(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
    hit: DamageHit,
) {
    let undying = crate::game_loop::combat::damage_message::is_undying(world, player_oid);
    let can_cheat_death =
        !undying && crate::game_loop::skills::effects::can_cheat_death(world, player_oid);
    if crate::game_loop::commerce::offline_trade::is_damage_immune(world, player_oid) {
        return;
    }
    if crate::game_loop::skills::abnormal::fury_unfaced(world, player_oid, attacker_oid) {
        return;
    }
    // Not gated on DoT, unlike for NPCs: a poison tick wakes a sleeping player.
    crate::game_loop::skills::effects::stop_effects_on_damage(world, player_oid);
    if world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .is_some_and(|p| p.store_type != 0)
    {
        crate::game_loop::commerce::private_store::quit_store(world, player_oid);
    } else if crate::game_loop::character::sit_stand::is_sitting(world, player_oid) {
        crate::game_loop::character::sit_stand::stand_up(world, player_oid);
    }
    if attacker_oid != player_oid && gm_cannot_give_damage(world, attacker_oid) {
        return;
    }
    if attacker_oid != player_oid
        && world
            .objects
            .has_component::<data::model::Player>(&attacker_oid)
        && crate::game_loop::combat::duel::player_hit_blocked(world, player_oid, attacker_oid)
    {
        return;
    }
    let attacker_is_playable = helpers::is_playable(world, attacker_oid)
        || crate::game_loop::npc::fake_player::is_fake(world, attacker_oid);
    // Self-inflicted damage (drowning and falling name the victim as attacker)
    // is silent and bypasses CP.
    let attacker_is_other = attacker_oid != player_oid;
    let (mut damage, to_servitor) = if attacker_is_other {
        transfer_damage_to_servitor(world, player_oid, attacker_oid, damage)
    } else {
        (damage, 0)
    };
    // The figure the damage message reports: transfers lower it, the mana
    // shield does not.
    let mut full_value = damage;
    if attacker_is_other {
        let Some(left) = mana_shield(world, player_oid, damage) else {
            return;
        };
        let after = transfer_damage_to_player(world, player_oid, attacker_oid, left);
        if after < left {
            full_value = after;
        }
        damage = after;
    }
    let mut died = false;
    let mut cheated_death = false;
    let (remaining, cur_hp) = {
        let Some((vitals, mut pvitals)) = world
            .objects
            .get_many_mut::<(&mut Vitals, &mut PlayerVitals)>(&player_oid)
        else {
            return;
        };
        if vitals.dead {
            return;
        }
        let mut remaining = damage;
        if attacker_is_other && attacker_is_playable && !hit.direct_to_hp {
            let cp_absorb = remaining.min(pvitals.cur_cp);
            pvitals.cur_cp -= cp_absorb;
            remaining -= cp_absorb;
        }
        (remaining, vitals.cur_hp)
    };
    let lethal = remaining > 0.0 && !undying && cur_hp - remaining <= 0.0;
    let duel_defeat = lethal
        && !can_cheat_death
        && crate::game_loop::combat::duel::duel_lethal_guard(world, player_oid, remaining);
    if duel_defeat && attacker_oid != player_oid {
        if world
            .objects
            .has_component::<data::model::Player>(&attacker_oid)
        {
            crate::game_loop::combat::set_player_idle_intention(world, attacker_oid);
            if let Some(cid) = helpers::client_for_player(world, attacker_oid) {
                helpers::send_action_failed(world, cid);
            }
        } else if is_npc_oid(attacker_oid) {
            npc::ai::set_active_intention(world, attacker_oid);
        }
    }
    let (cp_after, hp_after) = {
        let Some((mut vitals, pvitals)) = world
            .objects
            .get_many_mut::<(&mut Vitals, &PlayerVitals)>(&player_oid)
        else {
            return;
        };
        if duel_defeat {
        } else if lethal && can_cheat_death {
            cheated_death = true;
        } else {
            died = super::cut_hp(&mut vitals, remaining, undying);
        }
        (pvitals.cur_cp.to_i32(), vitals.cur_hp.to_i32())
    };
    let (cp_after, hp_after) = if cheated_death {
        crate::game_loop::skills::effects::cheat_death(world, player_oid);
        let cp = world
            .objects
            .get_component::<PlayerVitals>(&player_oid)
            .map_or(cp_after, |p| p.cur_cp.to_i32());
        let hp = world
            .objects
            .get_component::<Vitals>(&player_oid)
            .map_or(hp_after, |v| v.cur_hp.to_i32());
        (cp, hp)
    } else {
        (cp_after, hp_after)
    };

    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, player_oid);

    let full_value = full_value.to_i32();
    let announce = attacker_is_other && full_value > 0 && !hit.dot;
    if let Some(client_id) = helpers::client_for_player(world, player_oid).filter(|_| announce) {
        let attacker_name = attacker_display_name(world, attacker_oid);
        let victim_name = helpers::shown_name_or_empty(world, player_oid);
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2,
                &[
                    SmParam::PlayerName(victim_name),
                    attacker_name,
                    SmParam::Int(full_value),
                    SmParam::Popup {
                        target: player_oid,
                        attacker: attacker_oid,
                        damage: -full_value,
                    },
                ],
            ),
        );
    }
    if announce
        && to_servitor > 0
        && world
            .objects
            .has_component::<data::model::Player>(&attacker_oid)
    {
        helpers::send_sm_to_player(
            world,
            attacker_oid,
            sm_ids::YOU_HAVE_DEALT_S1_DAMAGE_TO_YOUR_TARGET_AND_S2_DAMAGE_TO_THE_SERVITOR,
            &[SmParam::Int(full_value), SmParam::Int(to_servitor)],
        );
    }
    if !died {
        refresh_attack_stance(world, player_oid);
    }

    broadcast::broadcast_including_self(
        world,
        player_oid,
        &server_packets::status_update(
            player_oid,
            true,
            0,
            &[
                (server_packets::status_update_type::CUR_CP, cp_after),
                (server_packets::status_update_type::CUR_HP, hp_after),
            ],
        ),
    );
    crate::game_loop::party::notify_party_vitals(world, player_oid);

    if died {
        crate::game_loop::death::player_do_die(world, player_oid, attacker_oid);
    }
}
