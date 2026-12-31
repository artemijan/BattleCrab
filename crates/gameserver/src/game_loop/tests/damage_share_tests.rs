//! `MpShield` and `TransferDamageToPlayer` — the two shares
//! `PlayerStatus.reduceHp` takes off a hit before the CP/HP pools.
//!
//! Arcane Shield pays part of the hit from MP; Shield of Faith sends part of it
//! to the party mate whose buff set it. Both are made-up skills here, so the
//! percentages are this file's own.

use super::*;
use data::model::components::combat::TransferDamageTo;
use data::model::components::stats::PlayerVitals;
use data::model::party::LootRule;
use data::model::skill::effects::{SkillEffect, StatModifierEffect};

const PLAYER: i32 = 3001;
const OTHER: i32 = 3002;
const RIVAL: i32 = 3003;
const MOB: i32 = NPC_OID;
/// The id `PlayerStatus.reduceHp` stops when the shield drains the last MP.
const ARCANE_SHIELD: i32 = 1556;
const SHIELD_OF_FAITH: i32 = 90_528;

/// A minute-long buff that adds `amount` to `stat`, beside `effects`.
fn share_buff(id: i32, stat: Stat, amount: f64, mut effects: Vec<SkillEffect>) -> Skill {
    effects.push(SkillEffect::StatModifier(StatModifierEffect {
        stat,
        amount,
        ..Default::default()
    }));
    Skill {
        id,
        is_continuous: true,
        abnormal_time: 60,
        abnormal_level: 1,
        abnormal_type: format!("SHARE_{id}"),
        effects,
        ..Default::default()
    }
}

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cast_test_world();
    for buff in [
        share_buff(ARCANE_SHIELD, Stat::ManaShieldPercent, 60.0, vec![]),
        share_buff(
            SHIELD_OF_FAITH,
            Stat::TransferDamageToPlayer,
            80.0,
            vec![SkillEffect::TransferDamageToPlayer],
        ),
    ] {
        world.data.skill_data.insert_for_test(buff);
    }
    let rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    add_test_npc(&mut world, MOB, 20001, "Monster", 5, 50, 0, 0);
    (world, rx)
}

fn set_pools(world: &mut World, oid: i32, hp: f64, mp: f64) {
    let v = world.vitals_mut(oid);
    (v.max_hp, v.cur_hp, v.max_mp, v.cur_mp) = (5000, hp, 5000, mp);
}

fn pools(world: &World, oid: i32) -> (f64, f64) {
    let v = world.vitals(oid);
    (v.cur_hp, v.cur_mp)
}

/// [`PLAYER`] under Arcane Shield with 5000 HP and `mp` MP; nothing waits in
/// the queue.
fn shielded_with_mp(mp: f64) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, mut rx) = world();
    land(&mut world, PLAYER, PLAYER, ARCANE_SHIELD);
    set_pools(&mut world, PLAYER, 5000.0, mp);
    drain(&mut rx);
    (world, rx)
}

/// Arcane Shield (`MpShield 60`): MP pays `amount − 60 %` of the hit, Java's
/// own arithmetic, and HP takes nothing.
#[test]
fn arcane_shield_pays_the_hit_from_mp() {
    let (mut world, mut rx) = shielded_with_mp(1000.0);
    combat::player_receive_damage(&mut world, PLAYER, MOB, 100.0);
    assert_eq!(pools(&world, PLAYER), (5000.0, 960.0));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::ARCANE_SHIELD_DECREASED_YOUR_MP_BY_S1_INSTEAD_OF_HP
    ));
}

/// When MP cannot cover its part, MP empties, the shield drops, and HP takes
/// what MP lacked.
#[test]
fn arcane_shield_breaks_when_mp_runs_out() {
    let (mut world, mut rx) = shielded_with_mp(10.0);
    combat::player_receive_damage(&mut world, PLAYER, MOB, 100.0);
    // Dropping the shield recomputes the max pools, so read HP off the
    // recomputed max rather than the hand-set one.
    let max_hp = f64::from(world.vitals(PLAYER).max_hp);
    assert_eq!(pools(&world, PLAYER), (max_hp.min(5000.0) - 30.0, 0.0));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::MP_BECAME_0_AND_THE_ARCANE_SHIELD_IS_DISAPPEARING
    ));
    assert!(
        !world
            .comp::<data::model::components::skills::Buffs>(PLAYER)
            .0
            .iter()
            .any(|b| b.skill_id == ARCANE_SHIELD)
    );
}

/// Shield of Faith (`TransferDamageToPlayer 80`), cast by a party mate: 80 %
/// of the hit goes to the caster, and the link ends with the buff.
#[test]
fn shield_of_faith_sends_its_share_to_the_caster() {
    let (mut world, _rx) = world();
    let _other = ingame_caster(&mut world, 2, OTHER, 50, 0);
    make_party(&mut world, &[PLAYER, OTHER], LootRule::FindersKeepers);
    land(&mut world, OTHER, PLAYER, SHIELD_OF_FAITH);
    assert_eq!(
        world
            .objects
            .get_component::<TransferDamageTo>(&PLAYER)
            .map(|t| t.0),
        Some(OTHER)
    );
    set_pools(&mut world, PLAYER, 5000.0, 0.0);
    set_pools(&mut world, OTHER, 5000.0, 0.0);
    combat::player_receive_damage(&mut world, PLAYER, MOB, 100.0);
    assert_eq!(pools(&world, PLAYER).0, 4980.0);
    assert_eq!(pools(&world, OTHER).0, 4920.0);

    effects::handle_buff_expire(&mut world, PLAYER, SHIELD_OF_FAITH);
    assert!(!world.objects.has_component::<TransferDamageTo>(&PLAYER));
    // The buff's end recomputes the max pools, so measure from here.
    let (hp, other_hp) = (pools(&world, PLAYER).0, pools(&world, OTHER).0);
    combat::player_receive_damage(&mut world, PLAYER, MOB, 40.0);
    assert_eq!(hp - pools(&world, PLAYER).0, 40.0);
    assert_eq!(pools(&world, OTHER).0, other_hp);
}

/// F26: against a playable attacker the caster's CP pays first, and HP
/// takes only what CP did not — Salvation charged the whole share to both.
#[test]
fn the_casters_cp_pays_first_and_only_once() {
    let (mut world, _rx) = world();
    let _other = ingame_caster(&mut world, 2, OTHER, 50, 0);
    let _rival = ingame_caster(&mut world, 3, RIVAL, 0, 80);
    make_party(&mut world, &[PLAYER, OTHER], LootRule::FindersKeepers);
    land(&mut world, OTHER, PLAYER, SHIELD_OF_FAITH);
    set_pools(&mut world, PLAYER, 5000.0, 0.0);
    set_pools(&mut world, OTHER, 5000.0, 0.0);
    {
        let pv = world.comp_mut::<PlayerVitals>(OTHER);
        (pv.max_cp, pv.cur_cp) = (1000, 50.0);
    }
    {
        let pv = world.comp_mut::<PlayerVitals>(PLAYER);
        (pv.max_cp, pv.cur_cp) = (1000, 0.0);
    }
    combat::player_receive_damage(&mut world, PLAYER, RIVAL, 100.0);
    assert_eq!(world.comp::<PlayerVitals>(OTHER).cur_cp, 0.0);
    assert_eq!(pools(&world, OTHER).0, 4970.0, "80 − 50 CP");
    assert_eq!(pools(&world, PLAYER).0, 4980.0);
}

/// Round 9: `if ((fullValue > 0) && !isDOT)` — a `DoT` tick says nothing, a
/// plain hit announces itself with the damage line.
#[test]
fn a_dot_tick_sends_no_damage_line() {
    let (mut world, mut rx) = world();
    set_pools(&mut world, PLAYER, 5000.0, 0.0);
    drain(&mut rx);
    combat::player_receive_damage_ex(
        &mut world,
        PLAYER,
        MOB,
        10.0,
        combat::DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    assert_eq!(pools(&world, PLAYER).0, 4990.0, "the tick still landed");
    assert!(!has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2
    ));

    combat::player_receive_damage(&mut world, PLAYER, MOB, 10.0);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2
    ));
}

/// 60 % of this hit does not fit an `i32` before the division: the share
/// turned negative and the shield stood aside.
#[test]
fn arcane_shield_takes_its_part_of_a_huge_hit() {
    let (mut world, mut rx) = shielded_with_mp(10.0);
    combat::player_receive_damage(&mut world, PLAYER, MOB, 40_000_000.0);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::MP_BECAME_0_AND_THE_ARCANE_SHIELD_IS_DISAPPEARING
    ));
}
