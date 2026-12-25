//! Life-state commands — `AdminHeal`/`AdminRes`, the `//set_hp`/`//set_mp`/
//! `//set_cp` EditChar vitals, and `AdminKill`. All operate on the current
//! target (or the GM) and push the resulting `StatusUpdate`.

use crate::game_loop::admin::lookup::find_online_player;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{nth_arg, send_message, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::stats::{PlayerVitals, Vitals};
use data::model::npc::Npc;
use network::server_packets::{self, status_update_type as sut};

/// `AdminHeal`'s `//heal [name|radius]` — port of `AdminHeal.handleHeal`. With no
/// argument, heal the current target (or the GM if nothing is selected). A
/// `<name>` heals that online player; a numeric `<radius>` heals every visible
/// creature (players *and* NPCs) within it. Healing sets HP/MP to max (and CP to
/// max for players) but does **not** revive — Java `setCurrentHpMp` leaves the
/// death state untouched. A non-creature target replies `INVALID_TARGET`.
pub(super) fn admin_heal(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let mut obj = target::current(world, object_id);
    if let Some(&arg) = args.first() {
        if let Some(named) = find_online_player(world, arg) {
            obj = Some(named);
        } else if let Ok(radius) = arg.parse::<i32>() {
            // Java walks `forEachVisibleObject` and never reads the radius it
            // reports (J, fixed): the port heals within the radius it names.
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
        // A non-name, non-numeric argument falls through to the target/self.
    }
    let target = obj.unwrap_or(object_id);
    if world.objects.has_component::<Vitals>(&target) {
        heal_creature(world, target);
    } else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
    }
}

/// Java `//heal` on one creature: HP/MP → max (CP → max for players), no revive.
/// StatusUpdate goes to the player (+ party), or is broadcast near an NPC.
/// Also the `_bbsheal` community-board action.
pub(crate) fn heal_creature(world: &mut World, target: i32) {
    let is_player = world.objects.has_component::<Player>(&target);
    let (max_hp, max_mp) = {
        let Some(v) = world.objects.get_component_mut::<Vitals>(&target) else {
            return;
        };
        // `CreatureStatus.setCurrentHp/Mp` (and `PlayerStatus.setCurrentCp`)
        // refuse on the dead: a heal never fills a corpse's bars.
        if v.dead {
            return;
        }
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
        (v.max_hp, v.max_mp)
    };
    let mut updates = vec![(sut::CUR_HP, max_hp), (sut::CUR_MP, max_mp)];
    if is_player && let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&target) {
        pv.cur_cp = pv.max_cp as f64;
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

/// `AdminRes`'s `//res [name|radius]` — revive the targeted player (or self);
/// with a `<name>` argument the named online player; with a numeric argument
/// every player within that radius.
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
    // `doResurrect(obj.asCreature())` on any target: a dead NPC targeted
    // with plain `//res` gets up too.
    let target = target::current(world, object_id).unwrap_or(object_id);
    res_creature(world, target);
}

/// `AdminRes`'s `//res_monster [radius]` — revive the targeted NPC, or every
/// non-player creature within `radius`.
/// Java runs the radius sweep and then still checks the target, so a radius
/// with no NPC targeted also answers `INVALID_TARGET`.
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
    let Some(target) =
        target::current(world, object_id).filter(|oid| world.objects.has_component::<Npc>(oid))
    else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
        return;
    };
    res_creature(world, target);
}

/// Java `AdminRes.doResurrect` — revive one dead creature. For a player:
/// `restoreExp(100.0)` then `doRevive()`, so the pools come back at the config
/// respawn shares (65% HP on the stock config), not full. For an NPC corpse:
/// cancel its pending decay (via the `!dead` guard) and `Creature.doRevive` it
/// in place — the same config shares, a `Revive` broadcast.
fn res_creature(world: &mut World, target: i32) {
    if !world
        .objects
        .get_component::<Vitals>(&target)
        .is_some_and(|v| v.dead)
    {
        return;
    }
    if world.objects.has_component::<Player>(&target) {
        // No pool percentages (the config shares stand), 100% of the death exp.
        super::death::do_revive_with(world, target, 0, 0, 0, 100.0);
    } else if world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&target)
    {
        // `DecayTaskManager.cancel` + `Pet.doRevive()`: no exp back, the
        // food clock and the pet's info restarted.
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
            (v.max_hp, v.cur_hp as i32)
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

/// The vitals `//editchar` can set directly.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Vital {
    Hp,
    Mp,
    Cp,
}

/// `//set_hp`/`//set_mp`/`//set_cp <n>` — set a vital on the targeted
/// **creature** (Java `setCurrentHp/Mp/Cp`, clamped to its max). No creature
/// target is `INVALID_TARGET`; a missing or bad number the usage line.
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
                match vital {
                    Vital::Hp => {
                        v.cur_hp = value.clamp(0.0, v.max_hp as f64);
                        v.dead = v.cur_hp < 0.5;
                        (sut::CUR_HP, v.cur_hp as i32)
                    }
                    _ => {
                        v.cur_mp = value.clamp(0.0, v.max_mp as f64);
                        (sut::CUR_MP, v.cur_mp as i32)
                    }
                }
            }
            Vital::Cp => {
                // `setCurrentCp` on a creature without CP changes nothing.
                let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&target) else {
                    return;
                };
                pv.cur_cp = value.clamp(0.0, pv.max_cp as f64);
                (sut::CUR_CP, pv.cur_cp as i32)
            }
        }
    };
    if world.objects.has_component::<data::model::Player>(&target) {
        let packet = server_packets::status_update(target, true, 0, &[update]);
        super::helpers::send_to_player(world, target, packet);
        super::party::notify_party_vitals(world, target);
    } else if vital == Vital::Hp {
        // An NPC's HP bar is what the watchers around it see.
        crate::game_loop::skills::instant::heal::broadcast_hp_bar(world, target, 0);
    }
}

/// `AdminKill`'s `//kill [name [radius] | radius]` — kill the current target
/// (player or NPC), the named online player, or (numeric arg) every creature
/// in radius but the GM and a `FriendlyNpc`. `//kill <name> <radius>` kills
/// every creature around that player (not the player itself, not the GM);
/// a bad radius there is "Invalid radius.".
///
/// Java registers `admin_kill_monster` under the same `startsWith("admin_kill")`
/// body, so it kills players as well; the port keeps its name's meaning
/// (J, fixed): its radius and target skip players.
pub(super) fn admin_kill(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    monster: bool,
) {
    if let Some(arg) = args.first() {
        // `//kill <name>` — a named online player (not for `//kill_monster`).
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

/// The creatures a `//kill` radius reaches around `center`: Java's
/// `forEachVisibleObjectInRange` (never the centre itself) minus the GM and
/// any `FriendlyNpc`.
fn kill_sweep(world: &World, center: i32, gm_oid: i32, radius: i32, players: bool) -> Vec<i32> {
    super::lookup::creatures_in_range(world, center, radius, players, true)
        .into_iter()
        .filter(|&oid| oid != gm_oid)
        .filter(|&oid| {
            !crate::game_loop::npc::npc_template(world, oid)
                .is_some_and(|t| t.type_name == "FriendlyNpc")
        })
        .collect()
}

/// Java `AdminKill.kill` — **deal lethal damage**, rather than call the death
/// path directly:
///
/// ```java
/// if (target.isPlayer())
/// {
///     if (!target.isGM()) target.stopAllEffects(); // e.g. invincibility effect
///     target.reduceCurrentHp(target.getMaxHp() + target.getMaxCp() + 1, activeChar, null);
/// }
/// else if (Config.CHAMPION_ENABLE && target.isChampion())
///     target.reduceCurrentHp((target.getMaxHp() * Config.CHAMPION_HP) + 1, activeChar, null);
/// else
/// {
///     // (invul is cleared around the blow and restored after)
///     target.reduceCurrentHp(target.getMaxHp() + 1, activeChar, null);
/// }
/// ```
///
/// **Going through the damage path is the whole point.** The reward split reads
/// the victim's `AggroList`, which only the damage path writes, so a kill that
/// registers no damage has no damage dealer: this used to call `npc_do_die`
/// straight and a GM got neither exp nor drops off it — the corpse of a mob
/// with a full drop table came up empty, which is exactly the case a GM runs
/// `//kill` to check. Found by driving the real server (`e2e_create::drop_check`).
///
/// A non-champion NPC's invul flag (`npc.setInvul`, kept on its `AdminFlags`)
/// is cleared for the blow and put back after it, as Java's last branch does.
/// Java tests `isInvul()`, which a teleport in progress (or, for a summon, its
/// owner's spawn protection) also sets, and then restores with
/// `setInvul(true)`, so such a target came out of `//kill` invulnerable for
/// good; the port clears and restores the flag alone (J, fixed). A champion
/// keeps its flag, as in Java. A player's own `//invul` **is** honoured by the
/// damage path, which is what Java does too — its `reduceCurrentHp` refuses on
/// `isInvul` and only the non-player branch clears the flag first.
///
/// `admin_kill` is `AdminKill`'s copy. `AdminMenu.handleKill` (`//kill_menu`)
/// has the same three blows without either strip: no `stopAllEffects` on a
/// player and no invul clear on an NPC, so an invulnerable NPC is floored at
/// 1 HP there.
pub(super) fn kill_creature(world: &mut World, target: i32, killer_oid: i32, admin_kill: bool) {
    use crate::game_loop::combat::{DamageHit, apply_physical_damage};

    // The three-argument call: a summon or clone that outlives the blow (an
    // undying floor) tells its owner what it took.
    let overload = DamageHit {
        overload: true,
        ..DamageHit::default()
    };

    if world.objects.has_component::<Player>(&target) {
        // `if (!target.isGM()) target.stopAllEffects();` — the invincibility
        // *buff* (not the GM flag) is the one Java names, and stripping it is
        // why the sweep comes before the blow.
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
        let max_cp = world
            .objects
            .get_component::<PlayerVitals>(&target)
            .map_or(0, |v| v.max_cp);
        let lethal = f64::from(max_hp) + f64::from(max_cp) + 1.0;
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
