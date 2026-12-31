//! `AdminFightCalculator`: `//fight_calculator` picks two NPC templates by
//! level, and `//fight_calculator_show <id> <id>` (alias `//fcs`) rolls 10 000
//! auto-attacks each way between them, or with no ids between the GM and the
//! target, and tabulates miss, shield, crit, damage, regen and time to die.
//!
//! The `shld` and `got dmg` rows read crosswise on purpose: each column is
//! what happened *to* that side (its own blocks, the damage it took).
//!
//! **F165:** two Java slips, fixed here. The first side's average pAtk *adds*
//! the random damage multiplier where the second side multiplies by it; here
//! both multiply. A template id that doesn't exist throws on
//! `new Monster(null)`; here nothing is shown.

use crate::game_loop::combat::attack::roll_landed_hit;
use crate::game_loop::combat::{combatant, target};
use crate::game_loop::helpers::send_sm_bare_to_client;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::formulas;
use data::model::movement::get_position;
use network::server_packets::sm_ids;
use std::fmt::Write as _;

const ROUNDS: i32 = 10_000;

/// `onCommand`: `_show`/`fcs` first, as Java tests them.
pub(super) fn admin_fight_calculator(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
    args: &[&str],
) {
    if command == "admin_fight_calculator" {
        handle_start(world, client_id, args);
    } else {
        handle_show(world, client_id, object_id, args);
    }
}

/// The page of all mobs of `level`, each a link back to the command with that
/// mob picked; `picks` gives the two ids the link carries.
fn mob_choice(
    npc_data: &data::npc_data::NpcData,
    level: i32,
    which: &str,
    (lvl1, lvl2): (i32, i32),
    picks: impl Fn(i32) -> (i32, i32),
) -> String {
    let mut sb = format!("<html><title>Select {which} mob to fight</title><body><table>");
    for n in npc_data.all_of_level(level) {
        let (mid1, mid2) = picks(n.id);
        let _ = write!(
            sb,
            "<tr><td><a action=\"bypass -h admin_fight_calculator lvl1 {lvl1} lvl2 {lvl2} mid1 {mid1} mid2 {mid2}\">{}</a></td></tr>",
            n.name
        );
    }
    sb.push_str("</table></body></html>");
    sb
}

/// `handleStart`: `lvl1 <n> lvl2 <n> mid1 <id> mid2 <id>` pairs, in any order;
/// a value that isn't a number counts as 0.
fn handle_start(world: &World, client_id: u32, args: &[&str]) {
    let (mut lvl1, mut lvl2, mut mid1, mut mid2) = (0, 0, 0, 0);
    let mut it = args.iter();
    while let Some(&key) = it.next() {
        let slot = match key {
            "lvl1" => &mut lvl1,
            "lvl2" => &mut lvl2,
            "mid1" => &mut mid1,
            "mid2" => &mut mid2,
            _ => continue,
        };
        *slot = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    }
    let npc_data = &world.data.npc_data;
    let npc1 = (mid1 != 0).then(|| npc_data.get(mid1)).flatten();
    let npc2 = (mid2 != 0).then(|| npc_data.get(mid2)).flatten();
    let html = if let (Some(n1), Some(n2)) = (npc1, npc2) {
        format!(
            "<html><title>Selected mobs to fight</title><body><table><tr><td>First</td><td>Second</td></tr>\
             <tr><td>level {lvl1}</td><td>level {lvl2}</td></tr><tr><td>id {}</td><td>id {}</td></tr>\
             <tr><td>{}</td><td>{}</td></tr></table><center><br><br><br>\
             <button value=\"OK\" action=\"bypass -h admin_fight_calculator_show {} {}\"  width=100 height=15 \
             back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></body></html>",
            n1.id, n2.id, n1.name, n2.name, n1.id, n2.id
        )
    } else if lvl1 != 0 && npc1.is_none() {
        mob_choice(npc_data, lvl1, "first", (lvl1, lvl2), |id| (id, mid2))
    } else if lvl2 != 0 && npc2.is_none() {
        mob_choice(npc_data, lvl2, "second", (lvl1, lvl2), |id| (mid1, id))
    } else {
        "<html><title>Select mobs to fight</title><body><table><tr><td>First</td><td>Second</td></tr>\
         <tr><td><edit var=\"lvl1\" width=80></td><td><edit var=\"lvl2\" width=80></td></tr></table>\
         <center><br><br><br><button value=\"OK\" action=\"bypass -h admin_fight_calculator lvl1 $lvl1 lvl2 $lvl2\"  \
         width=100 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></body></html>"
            .to_string()
    };
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// One side's 10 000 swings at the other.
#[derive(Default)]
struct Tally {
    miss: i32,
    shield: i32,
    crit: i32,
    patk: f64,
    pdef: f64,
    dmg: f64,
}

/// Roll `ROUNDS` auto-attacks of `a` at `b`, as Java's loop does: miss,
/// shield and crit counted on every round, damage only on a hit, no
/// soulshot. `shield` counts the *defender's* blocks.
fn simulate(world: &mut World, a: i32, b: i32) -> Option<Tally> {
    let att = combatant(world, a)?;
    let def = combatant(world, b)?;
    let weapon_type =
        crate::game_loop::combat::ranged::equipped_weapon_type(world, a).unwrap_or_default();
    let position = get_position(att.x, att.y, def.x, def.y, def.heading);
    let condition = crate::game_loop::combat::hit_condition(world, &att, &def, position);
    let mut t = Tally::default();
    for _ in 0..ROUNDS {
        let miss = formulas::physical::calc_hit_miss(
            att.accuracy,
            def.evasion,
            condition,
            world.roll(1000),
        );
        let (crit, dmg, shield) = roll_landed_hit(
            world,
            (a, &att),
            (b, &def),
            weapon_type,
            crate::game_loop::combat::ranged::is_ranged(weapon_type),
            position,
            false,
            1.0,
        );
        t.miss += i32::from(miss);
        t.shield += i32::from(shield > formulas::physical::SHIELD_NONE);
        t.crit += i32::from(crit);
        let r = att.random_dmg;
        let rand_roll = if r > 0 { world.roll(2 * r + 1) - r } else { 0 };
        t.patk += att.p_atk * formulas::physical::random_damage_multiplier(rand_roll);
        t.pdef += att.p_def;
        if !miss {
            t.dmg += dmg;
        }
    }
    Some(t)
}

/// `handleShow`.
fn handle_show(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let ids: Option<(i32, i32)> = match args {
        [] => None,
        [a, b, ..] => match (a.parse(), b.parse()) {
            (Ok(a), Ok(b)) => Some((a, b)),
            _ => return,
        },
        [_] => return,
    };
    let (oid1, oid2, names) = match ids {
        None => {
            // `target.asCreature()`: a door is a `Creature` too.
            let Some(t) = target::current(world, object_id).filter(|&t| {
                crate::game_loop::npc::is_creature(world, t)
                    || world.objects.has_component::<data::model::door::Door>(&t)
            }) else {
                send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
                return;
            };
            (object_id, t, None)
        }
        Some((mid1, mid2)) => {
            let (Some(n1), Some(n2)) = (
                world.data.npc_data.get(mid1).map(|t| t.name.clone()),
                world.data.npc_data.get(mid2).map(|t| t.name.clone()),
            ) else {
                return;
            };
            let (Some(a), Some(b)) = (
                crate::game_loop::npc::spawn::detached_npc(world, mid1),
                crate::game_loop::npc::spawn::detached_npc(world, mid2),
            ) else {
                return;
            };
            (a, b, Some((mid1, mid2, n1, n2)))
        }
    };
    let html = report(world, oid1, oid2, names.as_ref());
    if names.is_some() {
        world.objects.despawn(&oid1);
        world.objects.despawn(&oid2);
    }
    if let Some(html) = html {
        super::menu::send_admin_html_content(world, client_id, &html);
    }
}

fn report(
    world: &mut World,
    oid1: i32,
    oid2: i32,
    names: Option<&(i32, i32, String, String)>,
) -> Option<String> {
    let side1 = simulate(world, oid1, oid2)?;
    let side2 = simulate(world, oid2, oid1)?;
    let spd = |oid: i32| {
        combatant(world, oid).map_or(0, |c| {
            100_000 / formulas::timing::calculate_time_between_attacks(c.p_atk_spd).max(1)
        })
    };
    // Attacks per 100 seconds.
    let (s_atk1, s_atk2) = (spd(oid1), spd(oid2));
    let pct = |n: i32| n / 100;
    let avg = |v: f64| v / f64::from(ROUNDS);
    let (dmg1, dmg2) = (avg(side1.dmg), avg(side2.dmg));
    // Damage dealt per 100 seconds.
    let tdmg1 = (f64::from(s_atk1) * dmg1).to_i32();
    let tdmg2 = (f64::from(s_atk2) * dmg2).to_i32();
    // HP regenerated per 100 seconds: rate × 100000 / the 3000 ms period.
    let regen = |oid: i32| {
        (crate::game_loop::stats::regen::hp_regen_rate(world, oid) * 100_000.0 / 3000.0).to_i32()
    };
    let (hp1, hp2) = (regen(oid1), regen(oid2));
    // A door's `getMaxHp()` is its template HP times the castle's upgrade
    // ratio; its HP regen is 0 (`baseHpReg` unset), which `hp_regen_rate`
    // already answers for an object that is neither player nor NPC.
    let max_hp = |oid: i32| {
        if world.objects.has_component::<data::model::door::Door>(&oid) {
            return f64::from(crate::game_loop::npc::doors::door_max_hp_of(world, oid));
        }
        world
            .objects
            .get_component::<data::model::components::stats::Vitals>(&oid)
            .map_or(0.0, |v| f64::from(v.max_hp))
    };
    let (max_hp1, max_hp2) = (max_hp(oid1), max_hp(oid2));
    let mut sb = String::from("<html><title>Selected mobs to fight</title><body><table>");
    match names {
        None => sb.push_str(
            "<tr><td width=140>Parameter</td><td width=70>me</td><td width=70>target</td></tr>",
        ),
        Some((_, _, n1, n2)) => {
            let _ = write!(
                sb,
                "<tr><td width=140>Parameter</td><td width=70>{n1}</td><td width=70>{n2}</td></tr>"
            );
        }
    }
    let _ = write!(
        sb,
        "<tr><td>miss</td><td>{}%</td><td>{}%</td></tr>\
         <tr><td>shld</td><td>{}%</td><td>{}%</td></tr>\
         <tr><td>crit</td><td>{}%</td><td>{}%</td></tr>\
         <tr><td>pAtk / pDef</td><td>{} / {}</td><td>{} / {}</td></tr>\
         <tr><td>made hits</td><td>{s_atk1}</td><td>{s_atk2}</td></tr>\
         <tr><td>dmg per hit</td><td>{}</td><td>{}</td></tr>\
         <tr><td>got dmg</td><td>{tdmg2}</td><td>{tdmg1}</td></tr>\
         <tr><td>got regen</td><td>{hp1}</td><td>{hp2}</td></tr>\
         <tr><td>had HP</td><td>{}</td><td>{}</td></tr><tr><td>die</td>",
        pct(side1.miss),
        pct(side2.miss),
        // Each column is how often that side's own shield blocked: side 2's
        // swings are the ones side 1 blocks.
        pct(side2.shield),
        pct(side1.shield),
        pct(side1.crit),
        pct(side2.crit),
        avg(side1.patk).to_i32(),
        avg(side1.pdef).to_i32(),
        avg(side2.patk).to_i32(),
        avg(side2.pdef).to_i32(),
        dmg1.to_i32(),
        dmg2.to_i32(),
        max_hp1.to_i32(),
        max_hp2.to_i32()
    );
    for (taken, regen, max_hp) in [(tdmg2, hp1, max_hp1), (tdmg1, hp2, max_hp2)] {
        if taken - regen > 1 {
            let _ = write!(
                sb,
                "<td>{} sec</td>",
                ((100.0 * max_hp) / f64::from(taken - regen)).to_i32()
            );
        } else {
            sb.push_str("<td>never</td>");
        }
    }
    sb.push_str("</tr></table><center><br>");
    let retry = match names {
        None => "admin_fight_calculator_show".to_string(),
        Some((id1, id2, _, _)) => format!("admin_fight_calculator_show {id1} {id2}"),
    };
    let _ = write!(
        sb,
        "<button value=\"Retry\" action=\"bypass -h {retry}\"  width=100 height=15 \
         back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">"
    );
    sb.push_str("</center></body></html>");
    Some(sb)
}
