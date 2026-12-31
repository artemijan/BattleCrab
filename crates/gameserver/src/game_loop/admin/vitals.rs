use crate::game_loop::admin::lookup::find_online_player;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{nth_arg, send_message, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::stats::{PlayerVitals, Vitals};
use data::model::npc::Npc;
use network::server_packets::{self, status_update_type as sut};

pub(super) fn admin_heal(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let mut obj = target::current(world, object_id);
    if let Some(&arg) = args.first() {
        if let Some(named) = find_online_player(world, arg) {
            obj = Some(named);
        } else if let Ok(radius) = arg.parse::<i32>() {
            for oid in super::lookup::creatures_in_range(world, object_id, radius, true, true) {
                heal_creature(world, oid);
            }
            send_message(
                world,
                client_id,
                &format!("Healed within {radius} unit radius."),
            );
            return;
        }
    }
    let target = obj.unwrap_or(object_id);
    if world.objects.has_component::<Vitals>(&target) {
        heal_creature(world, target);
    } else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
    }
}

pub(crate) fn heal_creature(world: &mut World, target: i32) {
    let is_player = world.objects.has_component::<Player>(&target);
    let (max_hp, max_mana) = {
        let Some(v) = world.objects.get_component_mut::<Vitals>(&target) else {
            return;
        };
        if v.dead {
            return;
        }
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
        (v.max_hp, v.max_mp)
    };
    let mut updates = vec![(sut::CUR_HP, max_hp), (sut::CUR_MP, max_mana)];
    if is_player && let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&target) {
        pv.cur_cp = f64::from(pv.max_cp);
        updates.push((sut::CUR_CP, pv.max_cp));
    }
    let packet = server_packets::status_update(
        target,
        crate::game_loop::helpers::is_playable(world, target),
        0,
        &updates,
    );
    if is_player {
        super::helpers::send_to_player(world, target, packet);
        super::party::notify_party_vitals(world, target);
    } else {
        broadcast::broadcast_from(world, target, &packet);
    }
}

pub(super) fn admin_res(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if let Some(arg) = args.first() {
        if let Some(named) = find_online_player(world, arg) {
            res_creature(world, named);
            return;
        }
        let Some(radius) = arg.parse::<i32>().ok() else {
            send_message(world, client_id, "Enter a valid player name or radius.");
            return;
        };
        for oid in super::lookup::creatures_in_range(world, object_id, radius, true, false) {
            res_creature(world, oid);
        }
        send_message(
            world,
            client_id,
            &format!("Resurrected all players within a {radius} unit radius."),
        );
        return;
    }
    let target = target::current(world, object_id).unwrap_or(object_id);
    res_creature(world, target);
}

/// A radius with no NPC targeted also answers `INVALID_TARGET`.
pub(super) fn admin_res_monster(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if let Some(arg) = args.first() {
        let Ok(radius) = arg.parse::<i32>() else {
            send_message(world, client_id, "Enter a valid radius.");
            return;
        };
        for oid in super::lookup::creatures_in_range(world, object_id, radius, false, true) {
            res_creature(world, oid);
        }
        send_message(
            world,
            client_id,
            &format!("Resurrected all non-players within a {radius} unit radius."),
        );
    }
    let Some(target) = target::current_npc(world, object_id) else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
        return;
    };
    res_creature(world, target);
}

fn res_creature(world: &mut World, target: i32) {
    if !world
        .objects
        .get_component::<Vitals>(&target)
        .is_some_and(|v| v.dead)
    {
        return;
    }
    if world.objects.has_component::<Player>(&target) {
        super::death::do_revive_with(world, target, 0, 0, 0, 100.0);
    } else if world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&target)
    {
        if let Some(owner) = crate::game_loop::servitor::owner_of(world, target) {
            super::death::pet_do_revive(world, owner, target, 0, 0);
        }
    } else if world.objects.has_component::<Npc>(&target) {
        let (hp_pct, mp_pct) = (
            world.cfg.character.respawn_restore_hp,
            world.cfg.character.respawn_restore_mp,
        );
        let (max_hp, cur_hp) = {
            let Some(v) = world.objects.get_component_mut::<Vitals>(&target) else {
                return;
            };
            v.dead = false;
            if hp_pct > 0.0 {
                v.cur_hp = v.cur_hp.max(f64::from(v.max_hp) * hp_pct / 100.0);
            }
            if mp_pct > 0.0 {
                v.cur_mp = v.cur_mp.max(f64::from(v.max_mp) * mp_pct / 100.0);
            }
            (v.max_hp, v.cur_hp.to_i32())
        };
        broadcast::broadcast_from(world, target, &server_packets::revive(target));
        broadcast::broadcast_from(
            world,
            target,
            &server_packets::status_update(
                target,
                crate::game_loop::helpers::is_playable(world, target),
                0,
                &[(sut::MAX_HP, max_hp), (sut::CUR_HP, cur_hp)],
            ),
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Vital {
    Hp,
    Mp,
    Cp,
}

pub(super) fn set_vital(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    vital: Vital,
    args: &[&str],
) {
    let usage = match vital {
        Vital::Hp => "Usage: //set_hp 1000",
        Vital::Mp => "Usage: //set_mp 1000",
        Vital::Cp => "Usage: //set_cp 1000",
    };
    let Some(target) =
        target::current(world, object_id).filter(|t| world.objects.has_component::<Vitals>(t))
    else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
        return;
    };
    let Some(value) = nth_arg::<f64>(args, 0) else {
        send_message(world, client_id, usage);
        return;
    };
    let update = {
        match vital {
            Vital::Hp | Vital::Mp => {
                let Some(v) = world.objects.get_component_mut::<Vitals>(&target) else {
                    return;
                };
                if vital == Vital::Hp {
                    v.cur_hp = value.clamp(0.0, f64::from(v.max_hp));
                    v.dead = v.cur_hp < 0.5;
                    (sut::CUR_HP, v.cur_hp.to_i32())
                } else {
                    v.cur_mp = value.clamp(0.0, f64::from(v.max_mp));
                    (sut::CUR_MP, v.cur_mp.to_i32())
                }
            }
            Vital::Cp => {
                let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&target) else {
                    return;
                };
                pv.cur_cp = value.clamp(0.0, f64::from(pv.max_cp));
                (sut::CUR_CP, pv.cur_cp.to_i32())
            }
        }
    };
    if world.objects.has_component::<data::model::Player>(&target) {
        let packet = server_packets::status_update(target, true, 0, &[update]);
        super::helpers::send_to_player(world, target, packet);
        super::party::notify_party_vitals(world, target);
    } else if vital == Vital::Hp {
        crate::game_loop::skills::instant::heal::broadcast_hp_bar(world, target, 0);
    }
}

pub(super) fn admin_kill(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    monster: bool,
) {
    if let Some(arg) = args.first() {
        if !monster && let Some(named) = find_online_player(world, arg) {
            if let Some(radius_arg) = args.get(1) {
                let Ok(radius) = radius_arg.parse::<i32>() else {
                    send_message(world, client_id, "Invalid radius.");
                    return;
                };
                for oid in kill_sweep(world, named, object_id, radius, true) {
                    kill_creature(world, oid, object_id, true);
                }
                send_message(
                    world,
                    client_id,
                    &format!("Killed all characters within a {radius} unit radius."),
                );
                return;
            }
            kill_creature(world, named, object_id, true);
            return;
        }
        let Some(radius) = arg.parse::<i32>().ok() else {
            send_message(
                world,
                client_id,
                if monster {
                    "Usage: //kill_monster <radius>"
                } else {
                    "Usage: //kill <player_name | radius>"
                },
            );
            return;
        };
        for oid in kill_sweep(world, object_id, object_id, radius, !monster) {
            kill_creature(world, oid, object_id, true);
        }
        send_message(
            world,
            client_id,
            &format!("Killed all characters within a {radius} unit radius."),
        );
        return;
    }
    let Some(target) = target::current(world, object_id) else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
        return;
    };
    if monster && world.objects.has_component::<Player>(&target) {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
        return;
    }
    kill_creature(world, target, object_id, true);
}

fn kill_sweep(world: &World, center: i32, gm_oid: i32, radius: i32, players: bool) -> Vec<i32> {
    super::lookup::creatures_in_range(world, center, radius, players, true)
        .into_iter()
        .filter(|&oid| oid != gm_oid)
        .filter(|&oid| {
            crate::game_loop::npc::npc_template(world, oid)
                .is_none_or(|t| t.type_name != "FriendlyNpc")
        })
        .collect()
}

/// Kills by dealing lethal damage, never by calling the death path: exp and
/// drops are split from the `AggroList`, which only damage writes. A
/// non-champion NPC's invul flag is lifted for the blow and put back after it.
pub(super) fn kill_creature(world: &mut World, target: i32, killer_oid: i32, admin_kill: bool) {
    use crate::game_loop::combat::{DamageHit, apply_physical_damage};

    let overload = DamageHit {
        overload: true,
        ..DamageHit::default()
    };

    if world.objects.has_component::<Player>(&target) {
        // Effects are stripped before the blow so that an invincibility buff
        // cannot block it.
        let target_is_gm = world
            .objects
            .get_component::<Player>(&target)
            .is_some_and(|p| p.is_gm(&world.data));
        if admin_kill && !target_is_gm {
            crate::game_loop::skills::effects::expire_buffs_where(world, target, |_, _| true);
        }
        let Some(max_hp) = world
            .objects
            .get_component::<Vitals>(&target)
            .map(|v| v.max_hp)
        else {
            return;
        };
        let max_combat = world
            .objects
            .get_component::<PlayerVitals>(&target)
            .map_or(0, |v| v.max_cp);
        let lethal = f64::from(max_hp) + f64::from(max_combat) + 1.0;
        apply_physical_damage(world, killer_oid, target, lethal, overload);
    } else if world.objects.has_component::<Npc>(&target) {
        let Some(max_hp) = world
            .objects
            .get_component::<Vitals>(&target)
            .map(|v| v.max_hp)
        else {
            return;
        };
        let champion = world.cfg.champion.enable
            && world
                .objects
                .get_component::<Npc>(&target)
                .is_some_and(|n| n.champion);
        if champion {
            let lethal = f64::from(max_hp) * f64::from(world.cfg.champion.hp) + 1.0;
            apply_physical_damage(world, killer_oid, target, lethal, overload);
            return;
        }
        let was_invul = admin_kill
            && world
                .objects
                .get_component::<data::model::components::player::AdminFlags>(&target)
                .is_some_and(|f| f.invul);
        if was_invul {
            crate::game_loop::npc::set_invul(world, target, false);
        }
        apply_physical_damage(world, killer_oid, target, f64::from(max_hp) + 1.0, overload);
        if was_invul {
            crate::game_loop::npc::set_invul(world, target, true);
        }
    }
}
