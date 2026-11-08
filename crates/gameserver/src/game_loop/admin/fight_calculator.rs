//! `AdminFightCalculator` — `//fight_calculator` picks two NPC templates by
//! level, and `//fight_calculator_show` / `//fcs` simulates 10 000 swings
//! each way between them (or between the GM and their target) and tabulates
//! the averages.
//!
//! Java quirks kept:
//! - The pickers' `Integer.parseInt` and `nextToken` failures are not caught
//!   (only `StringIndexOutOfBounds` is), so `lvl1 x` or a trailing `lvl1`
//!   reaches the handler's exception line; an unknown keyword is skipped.
//! - Two NPC ids build two `new Monster(template)` that are never spawned:
//!   at (0, 0, 0), no champion roll, deleted afterwards (`deleteMe` still runs
//!   their despawn listeners). An unknown id is `Template is null!`.
//! - Each round rolls miss, shield and crit independently, then sums the
//!   attacker's pAtk with its random-damage multiplier — **added** for the
//!   first side and **multiplied** for the second — and only a hit that did
//!   not miss is damaged.
//! - After every damaged round the attacker's `abortAttack()` runs, so a GM
//!   (or player target) caught mid-swing loses the swing and is sent an
//!   `ActionFailed` for each of those rounds.
//! - The `shld` row prints the second side's rate in the first column.
//! - HP regen is `REGENERATE_HP_RATE × 100000 / period`, the period 3000 ms
//!   (a door's ×100); a door or static object has no regen.
//!
//! Gaps: a door's attack speed is not modelled (the port's door combatant
//! has none, so it makes 0 hits where Java uses the template's); the level
//! picker's order uses `HashMap` sizing for Java's `ConcurrentHashMap`.

use crate::game_loop::combat::{self, Combatant, attack};
use crate::model::formulas;
use crate::network::server_packets as sp;
use crate::world::World;

const BUTTON: &str = "width=100 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"";

/// `StringTokenizer` with the default delimiters.
fn tokens(s: &str) -> impl Iterator<Item = &str> {
    s.split([' ', '\t', '\n', '\r', '\x0c'])
        .filter(|t| !t.is_empty())
}

pub(super) fn admin_fight_calculator(world: &mut World, client_id: u32, gm: i32, full: &str) {
    if let Some(params) = full.strip_prefix("admin_fight_calculator_show") {
        handle_show(world, client_id, gm, full, params);
    } else if let Some(params) = full.strip_prefix("admin_fcs") {
        handle_show(world, client_id, gm, full, params);
    } else if let Some(params) = full.strip_prefix("admin_fight_calculator") {
        handle_start(world, client_id, full, params);
    }
}

fn handle_start(world: &mut World, client_id: u32, full: &str, params: &str) {
    let (mut lvl1, mut lvl2, mut mid1, mut mid2) = (0, 0, 0, 0);
    let mut st = tokens(params);
    while let Some(s) = st.next() {
        let slot = match s {
            "lvl1" => &mut lvl1,
            "lvl2" => &mut lvl2,
            "mid1" => &mut mid1,
            "mid2" => &mut mid2,
            _ => continue,
        };
        let Some(v) = st.next() else {
            super::handler_exception(world, client_id, full, "java.util.NoSuchElementException");
            return;
        };
        let Ok(n) = v.parse::<i32>() else {
            super::handler_nfe(world, client_id, full, v);
            return;
        };
        *slot = n;
    }

    let npcs = &world.data.npc_data;
    let npc1 = if mid1 != 0 { npcs.get(mid1) } else { None };
    let npc2 = if mid2 != 0 { npcs.get(mid2) } else { None };
    let html = if let (Some(n1), Some(n2)) = (npc1, npc2) {
        format!(
            "<html><title>Selected mobs to fight</title><body><table><tr><td>First</td><td>Second</td></tr><tr><td>level {lvl1}</td><td>level {lvl2}</td></tr><tr><td>id {}</td><td>id {}</td></tr><tr><td>{}</td><td>{}</td></tr></table><center><br><br><br><button value=\"OK\" action=\"bypass -h admin_fight_calculator_show {} {}\"  {BUTTON}></center></body></html>",
            n1.id, n2.id, n1.name, n2.name, n1.id, n2.id
        )
    } else if lvl1 != 0 && npc1.is_none() {
        let mut sb = String::from("<html><title>Select first mob to fight</title><body><table>");
        for n in npcs.all_of_level(lvl1) {
            sb.push_str(&format!(
                "<tr><td><a action=\"bypass -h admin_fight_calculator lvl1 {lvl1} lvl2 {lvl2} mid1 {} mid2 {mid2}\">{}</a></td></tr>",
                n.id, n.name
            ));
        }
        sb.push_str("</table></body></html>");
        sb
    } else if lvl2 != 0 && npc2.is_none() {
        let mut sb = String::from("<html><title>Select second mob to fight</title><body><table>");
        for n in npcs.all_of_level(lvl2) {
            sb.push_str(&format!(
                "<tr><td><a action=\"bypass -h admin_fight_calculator lvl1 {lvl1} lvl2 {lvl2} mid1 {mid1} mid2 {}\">{}</a></td></tr>",
                n.id, n.name
            ));
        }
        sb.push_str("</table></body></html>");
        sb
    } else {
        format!(
            "<html><title>Select mobs to fight</title><body><table><tr><td>First</td><td>Second</td></tr><tr><td><edit var=\"lvl1\" width=80></td><td><edit var=\"lvl2\" width=80></td></tr></table><center><br><br><br><button value=\"OK\" action=\"bypass -h admin_fight_calculator lvl1 $lvl1 lvl2 $lvl2\"  {BUTTON}></center></body></html>"
        )
    };
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// One side's 10 000 rounds against the other: the hit/shield/crit counts,
/// the pAtk/pDef sums and the damage sum.
struct Rounds {
    miss: i32,
    shld: i32,
    crit: i32,
    patk: f64,
    pdef: f64,
    dmg: f64,
}

fn simulate(
    world: &mut World,
    (a_oid, a): (i32, &Combatant),
    (t_oid, t): (i32, &Combatant),
    patk_multiplies: bool,
) -> Rounds {
    let mut r = Rounds {
        miss: 0,
        shld: 0,
        crit: 0,
        patk: 0.0,
        pdef: 0.0,
        dmg: 0.0,
    };
    let position = crate::model::movement::get_position(a.x, a.y, t.x, t.y, t.heading);
    let ranged = crate::data::item_data::kinds::WeaponType::is_ranged(
        combat::ranged::equipped_weapon_type(world, a_oid).unwrap_or_default(),
    );
    for _ in 0..10_000 {
        let condition = attack::condition_bonus(world, a, t, position);
        let miss = attack::roll_hit_miss(world, a, t, condition);
        if miss {
            r.miss += 1;
        }
        let shld = attack::roll_shield_use(world, t_oid, t, position, ranged);
        if shld > 0 {
            r.shld += 1;
        }
        let crit = attack::roll_auto_attack_crit(world, a_oid, t_oid, (a, t), position);
        if crit {
            r.crit += 1;
        }
        let random_mul =
            crate::game_loop::skills::effects::random_damage_multiplier_of(world, a_oid);
        r.patk += if patk_multiplies {
            a.p_atk * random_mul
        } else {
            a.p_atk + random_mul
        };
        r.pdef += a.p_def;
        if !miss {
            r.dmg += attack::auto_attack_damage(
                world,
                (a_oid, a),
                (t_oid, t),
                position,
                shld,
                crit,
                (formulas::physical::Soulshot::None, 1.0),
                ranged,
            );
            abort_attack(world, a_oid);
        }
    }
    r
}

/// `Creature.abortAttack()`: only while attacking now — the pending hit is
/// dropped and the creature told `ActionFailed`.
fn abort_attack(world: &mut World, oid: i32) {
    let attacking = world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&oid)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if !attacking {
        return;
    }
    attack::abort_attack(world, oid);
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, oid) {
        crate::game_loop::helpers::send_action_failed(world, client_id);
    }
}

/// `getMaxHp()` — a door's from its template, a static object's 0.
fn max_hp(world: &World, oid: i32) -> f64 {
    if let Some(v) = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&oid)
    {
        return f64::from(v.max_hp);
    }
    world
        .objects
        .get_component::<crate::model::door::Door>(&oid)
        .and_then(|d| world.data.door_data.get(d.door_id))
        .map_or(0.0, |t| f64::from(t.hp_max))
}

/// `REGENERATE_HP_RATE × 100000 / Formulas.getRegeneratePeriod` — HP restored
/// per 100 seconds.
fn regen_per_100s(world: &World, oid: i32) -> i32 {
    use crate::game_loop::stats::regen;
    let rate = if let Some((hp, _, _)) = regen::player_regen(world, oid) {
        hp
    } else if let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, oid) {
        regen::npc_regen(world, oid, npc_id).map_or(0.0, |(hp, _)| hp)
    } else {
        0.0
    };
    let period = if world
        .objects
        .has_component::<crate::model::door::Door>(&oid)
    {
        3000 * 100
    } else {
        3000
    };
    (rate * 100_000.0 / f64::from(period)) as i32
}

fn handle_show(world: &mut World, client_id: u32, gm: i32, full: &str, params: &str) {
    let trimmed = params.trim();
    let (npc1, npc2, detached) = if trimmed.is_empty() {
        let Some(target) =
            combat::target::current(world, gm).filter(|&t| combat::combatant(world, t).is_some())
        else {
            crate::game_loop::helpers::send_sm_bare_to_client(
                world,
                client_id,
                sp::sm_ids::INVALID_TARGET,
            );
            return;
        };
        (gm, target, false)
    } else {
        let mut st = tokens(trimmed);
        let mut mids = [0; 2];
        for mid in &mut mids {
            let Some(v) = st.next() else {
                super::handler_exception(
                    world,
                    client_id,
                    full,
                    "java.util.NoSuchElementException",
                );
                return;
            };
            let Ok(n) = v.parse::<i32>() else {
                super::handler_nfe(world, client_id, full, v);
                return;
            };
            *mid = n;
        }
        let Some(npc1) = crate::game_loop::npc::new_detached_monster(world, mids[0]) else {
            super::handler_exception(
                world,
                client_id,
                full,
                "java.lang.NullPointerException: Template is null!",
            );
            return;
        };
        let Some(npc2) = crate::game_loop::npc::new_detached_monster(world, mids[1]) else {
            // Java leaves the first one built and never deleted.
            world.objects.despawn(&npc1);
            super::handler_exception(
                world,
                client_id,
                full,
                "java.lang.NullPointerException: Template is null!",
            );
            return;
        };
        (npc1, npc2, true)
    };
    let (Some(c1), Some(c2)) = (
        combat::combatant(world, npc1),
        combat::combatant(world, npc2),
    ) else {
        return;
    };

    // Attacks per 100 seconds.
    let s_atk1 = 100_000 / formulas::timing::calculate_time_between_attacks(c1.p_atk_spd);
    let s_atk2 = 100_000 / formulas::timing::calculate_time_between_attacks(c2.p_atk_spd);
    let r1 = simulate(world, (npc1, &c1), (npc2, &c2), false);
    let r2 = simulate(world, (npc2, &c2), (npc1, &c1), true);
    let (miss1, miss2) = (r1.miss / 100, r2.miss / 100);
    let (shld1, shld2) = (r1.shld / 100, r2.shld / 100);
    let (crit1, crit2) = (r1.crit / 100, r2.crit / 100);
    let (patk1, patk2) = (r1.patk / 10000.0, r2.patk / 10000.0);
    let (pdef1, pdef2) = (r1.pdef / 10000.0, r2.pdef / 10000.0);
    let (dmg1, dmg2) = (r1.dmg / 10000.0, r2.dmg / 10000.0);

    // Total damage per 100 seconds.
    let tdmg1 = (f64::from(s_atk1) * dmg1) as i32;
    let tdmg2 = (f64::from(s_atk2) * dmg2) as i32;
    let max_hp1 = max_hp(world, npc1);
    let hp1 = regen_per_100s(world, npc1);
    let max_hp2 = max_hp(world, npc2);
    let hp2 = regen_per_100s(world, npc2);

    let template = |oid: i32| {
        crate::game_loop::npc::npc_id_of(world, oid)
            .and_then(|id| world.data.npc_data.get(id))
            .map(|t| (t.id, t.name.clone()))
            .unwrap_or_default()
    };
    let (t1, t2) = (template(npc1), template(npc2));
    let mut html = String::from("<html><title>Selected mobs to fight</title><body><table>");
    if detached {
        html.push_str(&format!(
            "<tr><td width=140>Parameter</td><td width=70>{}</td><td width=70>{}</td></tr>",
            t1.1, t2.1
        ));
    } else {
        html.push_str(
            "<tr><td width=140>Parameter</td><td width=70>me</td><td width=70>target</td></tr>",
        );
    }
    html.push_str(&format!(
        "<tr><td>miss</td><td>{miss1}%</td><td>{miss2}%</td></tr><tr><td>shld</td><td>{shld2}%</td><td>{shld1}%</td></tr><tr><td>crit</td><td>{crit1}%</td><td>{crit2}%</td></tr><tr><td>pAtk / pDef</td><td>{} / {}</td><td>{} / {}</td></tr><tr><td>made hits</td><td>{s_atk1}</td><td>{s_atk2}</td></tr><tr><td>dmg per hit</td><td>{}</td><td>{}</td></tr><tr><td>got dmg</td><td>{tdmg2}</td><td>{tdmg1}</td></tr><tr><td>got regen</td><td>{hp1}</td><td>{hp2}</td></tr><tr><td>had HP</td><td>{}</td><td>{}</td></tr><tr><td>die</td>",
        patk1 as i32, pdef1 as i32, patk2 as i32, pdef2 as i32, dmg1 as i32, dmg2 as i32, max_hp1 as i32, max_hp2 as i32
    ));
    for (taken, regen, hp) in [(tdmg2, hp1, max_hp1), (tdmg1, hp2, max_hp2)] {
        if taken - regen > 1 {
            html.push_str(&format!(
                "<td>{} sec</td>",
                (100.0 * hp / f64::from(taken - regen)) as i32
            ));
        } else {
            html.push_str("<td>never</td>");
        }
    }
    html.push_str("</tr></table><center><br>");
    if detached {
        html.push_str(&format!(
            "<button value=\"Retry\" action=\"bypass -h admin_fight_calculator_show {} {}\"  {BUTTON}>",
            t1.0, t2.0
        ));
    } else {
        html.push_str(&format!(
            "<button value=\"Retry\" action=\"bypass -h admin_fight_calculator_show\"  {BUTTON}>"
        ));
    }
    html.push_str("</center></body></html>");
    super::menu::send_admin_html_content(world, client_id, &html);

    if detached {
        crate::game_loop::npc::delete_detached_npc(world, npc1);
        crate::game_loop::npc::delete_detached_npc(world, npc2);
    }
}
