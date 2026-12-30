//! Cancels suppress instead of removing: up to five buffs go off for
//! thirty seconds and come back with the time they have left (not Java).

use super::*;
use crate::game_loop::skills::effects;
use data::model::components::stats::StatModifiers;
use data::model::skill::Skill;
use data::model::skill::effects::{DispelSlot, SkillEffect, StatModifierEffect};
use data::model::skill::target::{OperateType, TargetType};
use data::model::stats::{Stat, StatModifierType};

const CASTER: i32 = 3001;
const VICTIM: i32 = 3002;
const FIRST: i32 = 9601;

fn buff(id: i32) -> Skill {
    Skill {
        id,
        level: 1,
        name: format!("Buff {id}"),
        operate_type: OperateType::Active,
        is_continuous: true,
        target_type: TargetType::Self_,
        magic_type: 1,
        effect_point: 100,
        abnormal_time: 600,
        abnormal_level: 1,
        abnormal_type: format!("T{id}"),
        can_be_dispelled: true,
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalAttack,
            mode: StatModifierType::Diff,
            amount: 10.0,
            ..Default::default()
        })],
        ..Default::default()
    }
}

fn hostile(id: i32, effect: SkillEffect) -> Skill {
    Skill {
        id,
        level: 1,
        operate_type: OperateType::Active,
        target_type: TargetType::EnemyOnly,
        magic_type: 1,
        magic_level: 80,
        effect_point: -100,
        effects: vec![effect],
        ..Default::default()
    }
}

fn cancellation(max: i32) -> Skill {
    hostile(
        1056,
        SkillEffect::DispelByCategory {
            slot: DispelSlot::Buff,
            rate: 100,
            max,
        },
    )
}

type Fixture = (
    World,
    [UnboundedReceiver<bytes::Bytes>; 2],
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
);

/// A victim under `count` buffs of 10 P. Atk. each.
fn buffed(count: i32) -> Fixture {
    let (mut world, db, link) = combat_test_world();
    let a = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let b = ingame_caster(&mut world, 2, VICTIM, 50, 0);
    for id in FIRST..FIRST + count {
        world.data.skill_data.insert_for_test(buff(id));
        cast_buff(&mut world, id);
    }
    assert_eq!(p_atk_bonus(&world), 10.0 * f64::from(count));
    (world, [a, b], db, link)
}

fn cast_buff(world: &mut World, id: i32) {
    let skill = world.data.skill_data.get(id, 1).unwrap().clone();
    effects::apply_continuous_effects(world, VICTIM, VICTIM, &skill, None);
}

fn p_atk_bonus(world: &World) -> f64 {
    world
        .objects
        .get_component::<StatModifiers>(&VICTIM)
        .and_then(|m| m.add.get(&Stat::PhysicalAttack).copied())
        .unwrap_or(0.0)
}

fn expiry(world: &World, id: i32) -> Option<u64> {
    let buffs = world.objects.get_component::<Buffs>(&VICTIM)?;
    let buff = buffs.0.iter().find(|b| b.skill_id == id)?;
    Some(buff.expires_at_tick)
}

#[test]
fn a_cancelled_buff_is_off_for_thirty_seconds_and_keeps_its_clock() {
    let (mut world, ..) = buffed(1);
    let ends = expiry(&world, FIRST).unwrap();
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &cancellation(5));
    assert_eq!(p_atk_bonus(&world), 0.0, "off at once");
    advance_ticks(&mut world, 299);
    assert_eq!(p_atk_bonus(&world), 0.0, "off until the thirtieth second");
    advance_ticks(&mut world, 2);
    assert_eq!(p_atk_bonus(&world), 10.0, "back");
    let now_ends = expiry(&world, FIRST).unwrap();
    assert!(
        ends.abs_diff(now_ends) <= 10,
        "with the time it had left: {ends} {now_ends}"
    );
}

#[test]
fn one_cancel_suppresses_five_at_most() {
    let (mut world, ..) = buffed(8);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &cancellation(20));
    assert_eq!(live_buffs(&world, VICTIM).len(), 3);
    advance_ticks(&mut world, 301);
    assert_eq!(live_buffs(&world, VICTIM).len(), 8);
    assert_eq!(p_atk_bonus(&world), 80.0);

    // The raid bosses' Cancellation has no count of its own.
    let sweep = hostile(4177, SkillEffect::DispelAll);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &sweep);
    assert_eq!(live_buffs(&world, VICTIM).len(), 3);
    advance_ticks(&mut world, 301);
    assert_eq!(live_buffs(&world, VICTIM).len(), 8);
}

#[test]
fn a_bane_suppresses_the_types_it_lists() {
    let (mut world, ..) = buffed(2);
    let bane = hostile(
        1350,
        SkillEffect::DispelBySlotProbability {
            dispel: vec![format!("T{FIRST}")],
            rate: 100,
        },
    );
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &bane);
    assert_eq!(live_buffs(&world, VICTIM), vec![FIRST + 1]);
    advance_ticks(&mut world, 301);
    assert_eq!(live_buffs(&world, VICTIM).len(), 2);
}

/// A re-cast is no way around the suppression, but its longer time counts.
#[test]
fn a_recast_waits_with_the_suppressed_buff() {
    let (mut world, ..) = buffed(1);
    advance_ticks(&mut world, 1000);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &cancellation(5));
    advance_ticks(&mut world, 200);
    cast_buff(&mut world, FIRST);
    let recast_ends = world.tick + 6000;
    assert_eq!(p_atk_bonus(&world), 0.0, "still off");
    advance_ticks(&mut world, 99);
    assert_eq!(p_atk_bonus(&world), 0.0, "off for the whole time");
    advance_ticks(&mut world, 2);
    assert_eq!(p_atk_bonus(&world), 10.0);
    assert!(expiry(&world, FIRST).unwrap().abs_diff(recast_ends) <= 10);
}

#[test]
fn a_suppressed_buff_that_runs_out_or_dies_does_not_return() {
    let (mut world, ..) = buffed(1);
    advance_ticks(&mut world, 5950);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &cancellation(5));
    advance_ticks(&mut world, 301);
    assert!(live_buffs(&world, VICTIM).is_empty(), "its time was up");

    cast_buff(&mut world, FIRST);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &cancellation(5));
    effects::stop_effects_on_death(&mut world, VICTIM, 0);
    advance_ticks(&mut world, 301);
    assert!(live_buffs(&world, VICTIM).is_empty(), "death took it");
}

/// The buffs of the last `AbnormalStatusUpdate`, as `(skill, seconds)`: the
/// working ones and, after them, those a cancel keeps off.
type Bar = (Vec<(i32, i32)>, Vec<(i32, i32)>);

fn last_buff_bar(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<Bar> {
    let mut last = None;
    while let Ok(pkt) = rx.try_recv() {
        if pkt[0] == 0x85 {
            last = Some(pkt);
        }
    }
    let pkt = last?;
    let mut at = 1;
    let mut list = || {
        if at == pkt.len() {
            return Vec::new();
        }
        let count = i16::from_le_bytes([pkt[at], pkt[at + 1]]);
        at += 2;
        let mut rows = Vec::new();
        for _ in 0..count {
            let id = i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap());
            let secs = i16::from_le_bytes([pkt[at + 12], pkt[at + 13]]);
            rows.push((id, i32::from(secs)));
            at += 14;
        }
        rows
    };
    let bar = (list(), list());
    assert_eq!(at, pkt.len(), "nothing else in the packet");
    Some(bar)
}

/// The owner's buff bar keeps a cancelled buff, apart from the working ones,
/// with the time until it works again. A re-cast changes neither.
#[test]
fn a_cancelled_buff_stays_on_the_bar_with_its_countdown() {
    let (mut world, [_a, mut victim], ..) = buffed(2);
    let bane = hostile(
        1350,
        SkillEffect::DispelBySlotProbability {
            dispel: vec![format!("T{FIRST}")],
            rate: 100,
        },
    );
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &bane);
    let works = (FIRST + 1, 600);
    assert_eq!(
        last_buff_bar(&mut victim),
        Some((vec![works], vec![(FIRST, 30)]))
    );

    advance_ticks(&mut world, 100);
    cast_buff(&mut world, FIRST);
    assert_eq!(
        last_buff_bar(&mut victim),
        Some((vec![(FIRST + 1, 590)], vec![(FIRST, 20)])),
        "a re-cast leaves the countdown alone"
    );

    advance_ticks(&mut world, 201);
    let (working, off) = last_buff_bar(&mut victim).unwrap();
    assert_eq!(working.len(), 2);
    assert!(off.is_empty(), "back to normal");
}

/// The case it is about, on the real skill: a cancelled Blessed Body gives no
/// HP for thirty seconds, however often it is cast again meanwhile.
#[test]
fn recasting_blessed_body_does_not_lift_the_cancel() {
    const BLESSED_BODY: i32 = 1045;
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let _b = ingame_caster(&mut world, 2, VICTIM, 50, 0);
    let body = dist::skills().get(BLESSED_BODY, 6).unwrap();
    world.data.skill_data.insert_for_test(body.clone());
    let max_hp = |world: &World| {
        world
            .objects
            .get_component::<model::components::stats::Vitals>(&VICTIM)
            .unwrap()
            .max_hp
    };
    let cast = |world: &mut World| {
        effects::apply_continuous_effects(world, VICTIM, VICTIM, body, None);
    };
    // Land and lift it once: the bare value as the server works it out.
    cast(&mut world);
    effects::handle_buff_expire(&mut world, VICTIM, BLESSED_BODY);
    let bare = max_hp(&world);
    cast(&mut world);
    let blessed = max_hp(&world);
    assert!(blessed > bare, "the buff works: {bare} -> {blessed}");

    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &cancellation(5));
    assert_eq!(max_hp(&world), bare, "cancelled");
    for second in 1..30 {
        advance_ticks(&mut world, 10);
        cast(&mut world);
        assert_eq!(max_hp(&world), bare, "cast again after {second} s");
        assert!(live_buffs(&world, VICTIM).is_empty());
    }
    advance_ticks(&mut world, 10);
    assert_eq!(max_hp(&world), blessed, "works again after 30 s");
    assert_eq!(live_buffs(&world, VICTIM), vec![BLESSED_BODY]);
}

/// A buff with little time left is no way around it either: the thirty seconds
/// run on after its own end, and a buff cast meanwhile waits for them.
#[test]
fn the_cancel_outlasts_the_buff_it_hit() {
    let (mut world, [_a, mut victim], ..) = buffed(1);
    advance_ticks(&mut world, 5900);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &cancellation(5));
    advance_ticks(&mut world, 150);
    cast_buff(&mut world, FIRST);
    assert_eq!(p_atk_bonus(&world), 0.0);
    assert_eq!(
        last_buff_bar(&mut victim),
        Some((vec![], vec![(FIRST, 15)]))
    );
    advance_ticks(&mut world, 151);
    assert_eq!(p_atk_bonus(&world), 10.0);
}

/// A cancelled buff can't be dismissed (Alt + click): it stays on the bar, and
/// casting it again does not help. Once it works again it can be.
#[test]
fn a_cancelled_buff_cannot_be_dismissed_until_its_time_is_over() {
    let (mut world, [_a, mut victim], ..) = buffed(1);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &cancellation(5));
    let off = Some((vec![], vec![(FIRST, 30)]));
    assert_eq!(last_buff_bar(&mut victim), off);
    let mut dismiss = VICTIM.to_le_bytes().to_vec();
    dismiss.extend(FIRST.to_le_bytes());
    dismiss.extend(1i16.to_le_bytes());
    dismiss.extend(0i16.to_le_bytes());
    crate::game_loop::skills::handle_request_dispel(&mut world, 2, &dismiss);
    assert_eq!(last_buff_bar(&mut victim), None, "nothing changed");
    advance_ticks(&mut world, 301);
    assert_eq!(p_atk_bonus(&world), 10.0, "the buff was still there");

    crate::game_loop::skills::handle_request_dispel(&mut world, 2, &dismiss);
    assert_eq!(p_atk_bonus(&world), 0.0, "a working buff can be dismissed");
    assert_eq!(last_buff_bar(&mut victim), Some((vec![], vec![])));
}

/// Save the victim, let `offline` ticks pass and log a new session in with
/// what was stored.
fn relog(world: &mut World, offline: u64) -> UnboundedReceiver<bytes::Bytes> {
    let rows = build_save_data(world, VICTIM).unwrap().skill_buffs;
    advance_ticks(world, offline);
    effects::expire_active_buffs(world, VICTIM);
    let mut rx = ingame_caster(world, 2, VICTIM, 50, 0);
    while rx.try_recv().is_ok() {}
    effects::restore_persisted_buffs(world, VICTIM, &rows);
    rx
}

/// Logging out does not lift the cancel: the countdown stands still meanwhile,
/// as the buffs' own time does, and goes on from there at login.
#[test]
fn the_countdown_survives_a_relog() {
    let (mut world, ..) = buffed(2);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &cancellation(1));
    let off = FIRST + 1; // the latest buff goes first
    advance_ticks(&mut world, 100);
    let mut rx = relog(&mut world, 5000);
    assert_eq!(p_atk_bonus(&world), 10.0, "only the other one works");
    assert_eq!(
        last_buff_bar(&mut rx),
        Some((vec![(FIRST, 590)], vec![(off, 20)]))
    );
    cast_buff(&mut world, off);
    advance_ticks(&mut world, 199);
    assert_eq!(p_atk_bonus(&world), 10.0, "a re-cast does not help either");
    advance_ticks(&mut world, 2);
    assert_eq!(p_atk_bonus(&world), 20.0, "back after the 20 s left");
}

/// The same for a buff whose own time ran out while it was off: nothing comes
/// back, but its kind stays off until the countdown ends.
#[test]
fn a_relog_keeps_the_countdown_of_a_buff_that_ran_out() {
    let (mut world, ..) = buffed(1);
    advance_ticks(&mut world, 5950);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &cancellation(5));
    advance_ticks(&mut world, 100);
    let mut rx = relog(&mut world, 0);
    assert_eq!(last_buff_bar(&mut rx), Some((vec![], vec![(FIRST, 20)])));
    advance_ticks(&mut world, 201);
    assert_eq!(p_atk_bonus(&world), 0.0, "its time was up");
    cast_buff(&mut world, FIRST);
    assert_eq!(p_atk_bonus(&world), 10.0);
}
