use super::*;
use crate::game_loop::skills::skill_by_id;
use commons::number::ToNumber;

use data::model::components::combat::Overhit;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::TargetType;

const CASTER: i32 = 2001;
const CID: u32 = 1;
const OVERHIT_SKILL: i32 = 8300;
const PLAIN_SKILL: i32 = 8301;
const WEAK_OVERHIT_SKILL: i32 = 8302;

fn nuke(id: i32, power: f64, over_hit: bool) -> Skill {
    Skill {
        id,
        name: format!("Nuke {id}"),
        target_type: TargetType::Enemy,
        magic_type: 1,
        magic_level: 40,
        effect_point: -100,
        cast_range: 900,
        effect_range: 1000,
        over_hit,
        effects: vec![SkillEffect::MagicalDamage {
            power,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..Default::default()
    }
}

fn overhit_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    world.data.experience = data::ExperienceData::from_table(
        vec![
            0, 0, 1000, 5000, 20_000, 100_000, 500_000, 2_000_000, 10_000_000,
        ],
        8,
    )
    .into();
    world
        .data
        .skill_data
        .insert_for_test(nuke(OVERHIT_SKILL, 5000.0, true));
    world
        .data
        .skill_data
        .insert_for_test(nuke(PLAIN_SKILL, 5000.0, false));
    world
        .data
        .skill_data
        .insert_for_test(nuke(WEAK_OVERHIT_SKILL, 1.0, true));
    (world, db, l)
}

fn wounded_mob(world: &mut World, remaining_hp: f64) -> i32 {
    register_npc_with(world, 20500, "Monster", 5, 1000.0, |t| {
        (t.base_mp_max, t.exp, t.sp) = (100.0, 10_000.0, 100.0);
    });
    add_test_npc(world, NPC_OID, 20500, "Monster", 5, 60, 0, 0);
    {
        // Raise the max before the current HP, or a "healthy" fixture ends up
        // above its max and dies anyway.
        let v = world.vitals_mut(NPC_OID);
        v.max_hp = v.max_hp.max(remaining_hp.ceil().to_i32());
        v.cur_hp = remaining_hp;
    }
    add_hate(world, NPC_OID, CASTER, 100.0, 100.0);
    NPC_OID
}

fn cast(world: &mut World, skill_id: i32, target: i32) {
    let skill = skill_by_id(world, skill_id, 1).expect("registered");
    // Forced rolls: 999 is no magic crit, then 0 lands the magic. A resisted
    // cast would do 1 damage and leave the mob alive.
    world.force_rolls([999, 0]);
    effects::apply_skill_effects(world, CASTER, target, &skill);
}

fn kill_for_exp(skill_id: i32, remaining_hp: f64) -> (i64, Vec<Vec<u8>>) {
    let (mut world, _db, _l) = overhit_world();
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mob = wounded_mob(&mut world, remaining_hp);
    let before = world.player(CASTER).exp;
    drain(&mut out);

    cast(&mut world, skill_id, mob);
    assert!(
        world.vitals(mob).dead,
        "the fixture blow must kill for over-hit to apply"
    );
    let gained = world.player(CASTER).exp - before;
    (gained, drain(&mut out))
}

#[test]
fn overhit_kill_pays_bonus_exp_and_announces() {
    let (plain, _) = kill_for_exp(PLAIN_SKILL, 5.0);
    let (with_overhit, pkts) = kill_for_exp(OVERHIT_SKILL, 5.0);

    assert!(plain > 0, "baseline kill paid exp: {plain}");
    assert!(
        with_overhit > plain,
        "over-hit paid more ({with_overhit} vs {plain})"
    );
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::OVER_HIT),
        "the killer is told it was an over-hit"
    );
    assert!(
        pkts.iter().any(|p| p[0] == 0xFE
            && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_MAGIC_ATTACK_INFO
            && i32::from_le_bytes([p[11], p[12], p[13], p[14]])
                == server_packets::magic_attack_info::OVERHIT),
        "with the OVERHIT popup"
    );
}

#[test]
fn overhit_bonus_is_capped_at_25_percent() {
    let (plain, _) = kill_for_exp(PLAIN_SKILL, 1.0);
    let (with_overhit, _) = kill_for_exp(OVERHIT_SKILL, 1.0);

    assert!(with_overhit > plain, "the bonus was paid");
    assert!(
        with_overhit.to_f64() <= plain.to_f64() * 1.25 + 1.0,
        "capped at +25% ({with_overhit} vs base {plain})"
    );
}

#[test]
fn non_killing_blow_banks_nothing() {
    let (mut world, _db, _l) = overhit_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mob = wounded_mob(&mut world, 100_000.0);

    cast(&mut world, WEAK_OVERHIT_SKILL, mob);
    assert!(!world.vitals(mob).dead, "fixture survives the blow");
    assert!(
        world.objects.get_component::<Overhit>(&mob).is_none(),
        "a blow that didn't kill banks no over-hit"
    );
}

#[test]
fn any_blow_that_leaves_the_mob_standing_disarms_it() {
    let (mut world, _db, _l) = overhit_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mob = wounded_mob(&mut world, 100_000.0);
    world.objects.add_components(
        &mob,
        Overhit {
            damage: 0.0,
            attacker: CASTER,
        },
    );

    combat::npc_receive_damage(&mut world, mob, CASTER, 10.0, combat::DamageHit::default());
    assert!(!world.vitals(mob).dead);
    assert!(
        world.objects.get_component::<Overhit>(&mob).is_none(),
        "the surviving mob is no over-hit"
    );
}
