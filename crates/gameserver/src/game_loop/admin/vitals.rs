//! Life-state commands: `AdminHeal`, `AdminRes` and `AdminKill`, ported
//! against Java, and the `setCurrentHp` family the `//set_hp` commands write
//! through.
//!
//! Java's quirks, kept as written (details on each fn): `//heal <radius>`
//! heals everything visible whatever the radius; `//kill_monster` is
//! `//kill`; `//kill <name> <radius>` spares the named centre; `//res` on a
//! player gives back all the death exp and revives to the configured respawn
//! share, not to full; `//res_monster <radius>` still checks the selection
//! afterwards. Port choice: doors are not creatures here, so a door
//! selection is `INVALID_TARGET` (`//heal`) or the `NullPointerException`
//! line (`//res`), where Java would act on it.

use crate::game_loop::admin::find_online_player;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_sm_bare_to_client, send_sys_message};
use crate::game_loop::net::broadcast;
use crate::game_loop::npc;
use crate::game_loop::space::position::region_cell_of;
use crate::model::Player;
use crate::model::components::stats::{PlayerVitals, Vitals};
use crate::model::npc::Npc;
use crate::network::server_packets::{self, status_update_type as sut};
use crate::world::World;

/// `AdminHeal.onCommand`: `//heal` alone heals the target (or the GM);
/// `//heal <rest>` takes `substring(11)` as a player name or a radius.
pub(super) fn admin_heal(world: &mut World, client_id: u32, gm: i32, full: &str) {
    if full == "admin_heal" {
        handle_heal(world, client_id, gm, None);
    } else if full.starts_with("admin_heal") {
        match full.get(11..) {
            Some(rest) => handle_heal(world, client_id, gm, Some(rest)),
            None => send_sys_message(world, client_id, "Incorrect target/radius specified."),
        }
    }
}

/// `AdminHeal.handleHeal`. **The radius is only printed**: Java heals every
/// creature the GM can see (`forEachVisibleObject`, no range), the GM
/// excepted.
fn handle_heal(world: &mut World, client_id: u32, gm: i32, player: Option<&str>) {
    let mut obj = target::current(world, gm);
    if let Some(name) = player {
        if let Some(named) = find_online_player(world, name) {
            obj = Some(named);
        } else if let Ok(radius) = name.parse::<i32>() {
            for oid in visible_creatures(world, gm) {
                heal_creature(world, oid);
            }
            send_sys_message(
                world,
                client_id,
                &format!("Healed within {radius} unit radius."),
            );
            return;
        }
    }
    let target = obj.unwrap_or(gm);
    if npc::is_creature(world, target) {
        heal_creature(world, target);
    } else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
    }
}

/// `World.forEachVisibleObject(gm, Creature.class, …)`: every player and NPC
/// in the surrounding regions, the GM excepted.
fn visible_creatures(world: &World, gm: i32) -> Vec<i32> {
    let Some(region) = region_cell_of(world, gm) else {
        return Vec::new();
    };
    let mut out: Vec<i32> = world
        .players_visible_from(region)
        .filter(|&oid| oid != gm)
        .collect();
    out.extend(world.npcs_visible_from(region));
    out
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
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
        (v.max_hp, v.max_mp)
    };
    let mut updates = vec![(sut::CUR_HP, max_hp), (sut::CUR_MP, max_mp)];
    if is_player && let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&target) {
        pv.cur_cp = pv.max_cp as f64;
        updates.push((sut::CUR_CP, pv.max_cp));
    }
    let packet = server_packets::status_update(target, &updates);
    if is_player {
        super::helpers::send_to_player(world, target, packet);
        super::party::notify_party_vitals(world, target);
    } else {
        broadcast::broadcast_from(world, target, &packet);
    }
}

/// `AdminRes.onCommand`. `//res <x>` takes `split(" ")[1]`, so a doubled
/// space hands it the empty string.
pub(super) fn admin_res(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let parts = commons::util::java_split(full, " ");
    if full.starts_with("admin_res ") {
        match parts.get(1) {
            Some(param) => handle_res(world, client_id, gm, Some(param), full),
            None => super::handler_exception(
                world,
                client_id,
                full,
                &format!(
                    "java.lang.ArrayIndexOutOfBoundsException: Index 1 out of bounds for length {}",
                    parts.len()
                ),
            ),
        }
    } else if full == "admin_res" {
        handle_res(world, client_id, gm, None, full);
    } else if full.starts_with("admin_res_monster ") {
        match parts.get(1) {
            Some(param) => handle_non_player_res(world, client_id, gm, param),
            None => super::handler_exception(
                world,
                client_id,
                full,
                &format!(
                    "java.lang.ArrayIndexOutOfBoundsException: Index 1 out of bounds for length {}",
                    parts.len()
                ),
            ),
        }
    } else if full == "admin_res_monster" {
        handle_non_player_res(world, client_id, gm, "");
    }
}

/// `AdminRes.handleRes`: a named player, every player in the radius, or the
/// target (any creature, the GM when nothing is selected). A selection that
/// is not a creature is Java's `NullPointerException`.
fn handle_res(world: &mut World, client_id: u32, gm: i32, param: Option<&str>, full: &str) {
    let mut obj = target::current(world, gm);
    if let Some(param) = param {
        if let Some(named) = find_online_player(world, param) {
            obj = Some(named);
        } else {
            let Ok(radius) = param.parse::<i32>() else {
                send_sys_message(world, client_id, "Enter a valid player name or radius.");
                return;
            };
            for oid in super::creatures_in_range(world, gm, radius, true, false) {
                do_resurrect(world, oid);
            }
            send_sys_message(
                world,
                client_id,
                &format!("Resurrected all players within a {radius} unit radius."),
            );
            return;
        }
    }
    let target = obj.unwrap_or(gm);
    if !npc::is_creature(world, target) {
        super::handler_exception(
            world,
            client_id,
            full,
            "java.lang.NullPointerException: Cannot invoke \"org.l2jmobius.gameserver.entity.actor.Creature.isDead()\" because \"targetChar\" is null",
        );
        return;
    }
    do_resurrect(world, target);
}

/// `AdminRes.handleNonPlayerRes`. **The radius sweep falls through to the
/// target**: after it, no selection or a player one still answers
/// `INVALID_TARGET`, and an NPC selection is revived as well.
fn handle_non_player_res(world: &mut World, client_id: u32, gm: i32, radius_str: &str) {
    let obj = target::current(world, gm);
    if !radius_str.is_empty() {
        let Ok(radius) = radius_str.parse::<i32>() else {
            send_sys_message(world, client_id, "Enter a valid radius.");
            return;
        };
        for oid in super::creatures_in_range(world, gm, radius, false, true) {
            do_resurrect(world, oid);
        }
        send_sys_message(
            world,
            client_id,
            &format!("Resurrected all non-players within a {radius} unit radius."),
        );
    }
    let Some(target) = obj.filter(|t| !world.objects.has_component::<Player>(t)) else {
        send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET);
        return;
    };
    if npc::is_creature(world, target) {
        do_resurrect(world, target);
    }
}

/// `AdminRes.doResurrect`: nothing for the living. A player gets all the exp
/// the death cost back, then `doRevive` (the configured respawn share of
/// each pool); an NPC's decay is cancelled (the corpse timer checks the dead
/// flag) and it revives with the same shares.
fn do_resurrect(world: &mut World, target: i32) {
    if !world
        .objects
        .get_component::<Vitals>(&target)
        .is_some_and(|v| v.dead)
    {
        return;
    }
    if world.objects.has_component::<Player>(&target) {
        crate::game_loop::combat::death::restore_exp(world, target, 100.0);
        crate::game_loop::combat::death::do_revive(world, target);
        crate::game_loop::character::player_info::broadcast_user_info(world, target);
    } else {
        revive_npc(world, target);
    }
}

/// `Creature.doRevive` for an NPC: alive again, HP and MP raised to the
/// `RespawnRestoreHP`/`MP` share when below it, and `Revive` broadcast.
fn revive_npc(world: &mut World, target: i32) {
    let Some(region) = region_cell_of(world, target) else {
        return;
    };
    let (hp, mp) = (
        world.cfg.character.respawn_restore_hp,
        world.cfg.character.respawn_restore_mp,
    );
    let (cur_hp, cur_mp) = {
        let Some(v) = world.objects.get_component_mut::<Vitals>(&target) else {
            return;
        };
        v.dead = false;
        let hp_floor = v.max_hp as f64 * hp / 100.0;
        if hp > 0.0 && v.cur_hp < hp_floor {
            v.cur_hp = hp_floor;
        }
        let mp_floor = v.max_mp as f64 * mp / 100.0;
        if mp > 0.0 && v.cur_mp < mp_floor {
            v.cur_mp = mp_floor;
        }
        (v.cur_hp as i32, v.cur_mp as i32)
    };
    broadcast::broadcast_near_region(world, region, &server_packets::revive(target));
    broadcast::broadcast_near_region(
        world,
        region,
        &server_packets::status_update(target, &[(sut::CUR_HP, cur_hp), (sut::CUR_MP, cur_mp)]),
    );
}

/// `CreatureStatus.setCurrentHp`/`setCurrentMp`/`PlayerStatus.setCurrentCp`:
/// nothing for the dead; at or past the max the pool fills, below it takes
/// the value as given — HP and MP may go negative, CP floors at 0 — and
/// nothing dies of it. A changed gauge is broadcast.
pub(super) fn set_current_vital(
    world: &mut World,
    target: i32,
    vital: super::editchar::Vital,
    value: f64,
) {
    use super::editchar::Vital;
    let is_player = world.objects.has_component::<Player>(&target);
    let update = match vital {
        Vital::Hp | Vital::Mp => {
            let Some(v) = world.objects.get_component_mut::<Vitals>(&target) else {
                return;
            };
            if v.dead {
                return;
            }
            let (cur, max, kind) = match vital {
                Vital::Hp => (&mut v.cur_hp, v.max_hp, sut::CUR_HP),
                _ => (&mut v.cur_mp, v.max_mp, sut::CUR_MP),
            };
            let old = *cur as i64;
            *cur = if value >= max as f64 {
                max as f64
            } else {
                value
            };
            (old as f64 != *cur).then_some((kind, *cur as i32))
        }
        Vital::Cp => {
            if world
                .objects
                .get_component::<Vitals>(&target)
                .is_some_and(|v| v.dead)
            {
                return;
            }
            let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&target) else {
                return;
            };
            let old = pv.cur_cp as i32;
            let new = value.max(0.0);
            pv.cur_cp = if new >= pv.max_cp as f64 {
                pv.max_cp as f64
            } else {
                new
            };
            (f64::from(old) != pv.cur_cp).then_some((sut::CUR_CP, pv.cur_cp as i32))
        }
    };
    let Some(update) = update else {
        return;
    };
    let packet = server_packets::status_update(target, &[update]);
    if is_player {
        super::helpers::send_to_player(world, target, packet);
        super::party::notify_party_vitals(world, target);
    } else {
        broadcast::broadcast_from(world, target, &packet);
    }
}

/// `AdminKill.onCommand`; `//kill_monster` is the same command (both
/// `startsWith("admin_kill")`).
///
/// - `//kill <name> <radius>` kills around the named player, **not the player
///   themself** (the sweep never visits its centre), the GM and friendly
///   NPCs excepted; a bad radius is "Invalid radius.".
/// - `//kill <name>` kills that player; `//kill <radius>` kills around the
///   GM, friendly NPCs excepted.
/// - Bare, it kills the selected creature.
pub(super) fn admin_kill(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let mut st = full.split_whitespace();
    st.next();
    let Some(first) = st.next() else {
        match target::current(world, gm).filter(|t| npc::is_creature(world, *t)) {
            Some(target) => kill_creature(world, target, gm, true),
            None => {
                send_sm_bare_to_client(world, client_id, server_packets::sm_ids::INVALID_TARGET)
            }
        }
        return;
    };
    let friendly = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<Npc>(&oid)
            .is_some_and(|n| n.friendly_ai(world))
    };
    if let Some(named) = find_online_player(world, first) {
        if let Some(token) = st.next() {
            let Ok(radius) = token.parse::<i32>() else {
                send_sys_message(world, client_id, "Invalid radius.");
                return;
            };
            for oid in super::creatures_in_range(world, named, radius, true, true) {
                if oid != gm && !friendly(world, oid) {
                    kill_creature(world, oid, gm, true);
                }
            }
            send_sys_message(
                world,
                client_id,
                &format!("Killed all characters within a {radius} unit radius."),
            );
            return;
        }
        kill_creature(world, named, gm, true);
        return;
    }
    let Ok(radius) = first.parse::<i32>() else {
        send_sys_message(world, client_id, "Usage: //kill <player_name | radius>");
        return;
    };
    for oid in super::creatures_in_range(world, gm, radius, true, true) {
        if !friendly(world, oid) {
            kill_creature(world, oid, gm, true);
        }
    }
    send_sys_message(
        world,
        client_id,
        &format!("Killed all characters within a {radius} unit radius."),
    );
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
/// Two of Java's clauses have no counterpart here and are left out rather than
/// faked: NPCs carry no invulnerability flag in this port (`AdminFlags` is a
/// player component), so there is nothing to clear and restore around the blow;
/// and a player's own `//invul` **is** honoured by the damage path, which is
/// what Java does too — its `reduceCurrentHp` refuses on `isInvul` and only the
/// non-player branch clears the flag first.
///
/// `strip_effects` is the player branch's `stopAllEffects()`, which
/// `AdminMenu`'s `//kill_menu` copy of this code does not have.
pub(super) fn kill_creature(world: &mut World, target: i32, killer_oid: i32, strip_effects: bool) {
    use crate::game_loop::combat::{DamageHit, apply_physical_damage};

    if world.objects.has_component::<Player>(&target) {
        // `if (!target.isGM()) target.stopAllEffects();` — the invincibility
        // *buff* (not the GM flag) is the one Java names, and stripping it is
        // why the sweep comes before the blow.
        let target_is_gm = world
            .objects
            .get_component::<Player>(&target)
            .is_some_and(|p| p.is_gm(&world.data));
        if strip_effects && !target_is_gm {
            crate::game_loop::skills::effects::dispel_all(world, target);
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
        apply_physical_damage(world, killer_oid, target, lethal, DamageHit::default());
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
        let lethal = if champion {
            f64::from(max_hp) * f64::from(world.cfg.champion.hp) + 1.0
        } else {
            f64::from(max_hp) + 1.0
        };
        apply_physical_damage(world, killer_oid, target, lethal, DamageHit::default());
    }
}
