use super::*;

use crate::game_loop::npc::cast::{try_cast, try_suicide};
use data::model::components::combat::Casting;
use data::model::components::skills::Buffs;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};
use data::npc_ai_skills::{AiSkillScope, NpcAiSkillIndex};
use data::npc_data::AiType;

pub(super) const PLAYER: i32 = 2001;
pub(super) const CID: u32 = 1;
pub(super) const MAGE_NPC: i32 = 41001;
const NUKE: i32 = 8400;
const SELF_BUFF: i32 = 8401;
const MOB_HEAL: i32 = 8402;

fn npc_skill(id: i32, name: &str, effects: Vec<SkillEffect>) -> Skill {
    Skill {
        id,
        name: name.into(),
        target_type: TargetType::Enemy,
        magic_type: 1,
        magic_level: 1,
        effect_point: -100,
        cast_range: 600,
        effect_range: 900,
        can_be_dispelled: true,
        effects,
        ..Default::default()
    }
}

fn magic_damage() -> SkillEffect {
    SkillEffect::MagicalDamage {
        power: 50.0,
        debuff_modifier: 1.0,
        races: Vec::new(),
        race_modifier: 1.0,
    }
}

pub(super) fn nuke() -> Skill {
    npc_skill(NUKE, "Nuke", vec![magic_damage()])
}

pub(super) fn self_heal() -> Skill {
    Skill {
        effect_point: 100,
        target_type: TargetType::Self_,
        cast_range: -1,
        ..npc_skill(
            MOB_HEAL,
            "Mob Heal",
            vec![SkillEffect::Heal { power: 100.0 }],
        )
    }
}

fn might() -> Skill {
    Skill {
        is_continuous: true,
        abnormal_type: "MIGHT".into(),
        abnormal_level: 1,
        effect_point: 100,
        target_type: TargetType::Self_,
        ..npc_skill(SELF_BUFF, "Might", vec![])
    }
}

/// A MAGE mob casts on every think without the skill-chance roll, which keeps
/// the tests deterministic.
pub(super) fn mob_world(
    skills: &[Skill],
) -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let mut t = data::npc_data::default_template(MAGE_NPC);
    t.type_name = "Monster".into();
    t.name = "Test Caster".into();
    t.level = 5;
    t.base_hp_max = 500.0;
    t.base_mp_max = 500.0;
    t.base_m_atk = 100.0;
    t.base_atk_range = 40;
    t.collision_radius = 10.0;
    t.ai_type = AiType::Mage;
    t.skill_list = skills.iter().map(|s| (s.id, s.level)).collect();
    world.data.npc_data.insert_for_test(t);
    for s in skills {
        world.data.skill_data.insert_for_test(s.clone());
    }
    rebuild_ai_index(&mut world);
    (world, db, l)
}

/// The index is built at `GameData` load, so it must be rebuilt after a test
/// registers templates.
fn rebuild_ai_index(world: &mut World) {
    world.data.npc_ai_skills =
        NpcAiSkillIndex::build(&world.data.npc_data, &world.data.skill_data).into();
}

pub(super) fn engage(world: &mut World) -> i32 {
    add_test_npc(world, NPC_OID, MAGE_NPC, "Monster", 5, 100, 0, 0);
    add_hate(world, NPC_OID, PLAYER, 100.0, 0.0);
    ai_intention_test(world, NPC_OID, NpcIntention::Attack);
    NPC_OID
}

fn edit_template(world: &mut World, edit: impl FnOnce(&mut data::npc_data::NpcTemplate)) {
    let mut t = world.data.npc_data.get(MAGE_NPC).unwrap().clone();
    edit(&mut t);
    world.data.npc_data.insert_for_test(t);
}

fn certain_skill_chance(world: &mut World) {
    edit_template(world, |t| {
        (t.min_skill_chance, t.max_skill_chance) = (100, 100);
    });
}

fn set_hp_share(world: &mut World, oid: i32, share: f64) {
    let v = world.vitals_mut(oid);
    v.cur_hp = f64::from(v.max_hp) * share;
}

#[test]
fn a_template_skill_is_filed_by_the_first_arm_that_fits() {
    use AiSkillScope as S;
    let jab = SkillEffect::PhysicalDamage {
        power: 20.0,
        p_atk_mod: 1.0,
        p_def_mod: 1.0,
        critical_chance: 0.0,
        ignore_shield_defence: false,
        abnormals: Vec::new(),
        abnormal_damage_mod: 1.0,
        abnormal_power_mod: 1.0,
        races: Vec::new(),
        race_modifier: 1.0,
    };
    let poison = SkillEffect::DamOverTime {
        power: 5.0,
        ticks: 5,
        can_kill: false,
    };
    let rows: [(&str, Skill, &[S], &[S]); 3] = [
        (
            "a nuke",
            nuke(),
            &[S::Attack, S::LongRange, S::General],
            &[S::ShortRange],
        ),
        (
            "a jab",
            Skill {
                cast_range: 40,
                ..npc_skill(NUKE, "Jab", vec![jab])
            },
            &[S::ShortRange],
            &[S::LongRange],
        ),
        (
            "a debuff that also damages",
            Skill {
                is_continuous: true,
                is_debuff: true,
                abnormal_type: "POISON".into(),
                ..npc_skill(NUKE, "Curse", vec![magic_damage(), poison])
            },
            &[S::Debuff, S::Cot],
            &[S::Attack],
        ),
    ];
    for (label, skill, filed, not_filed) in rows {
        let (world, _db, _l) = mob_world(&[skill]);
        let ai = world.data.npc_ai_skills.get(MAGE_NPC).expect(label);
        for &scope in filed {
            assert_eq!(ai.get(scope), &[(NUKE, 1)], "{label}: {scope:?}");
        }
        for &scope in not_filed {
            assert!(ai.get(scope).is_empty(), "{label}: not {scope:?}");
        }
    }

    let passive = Skill {
        operate_type: OperateType::Passive,
        ..npc_skill(NUKE, "HP Increase", vec![])
    };
    let (world, _db, _l) = mob_world(&[passive]);
    assert!(world.data.npc_ai_skills.get(MAGE_NPC).is_none());
}

#[test]
fn mage_mob_casts_at_its_target_and_deals_damage() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    let hp_before = world.vitals(PLAYER).cur_hp;

    advance_world(&mut world, 30);

    let hp_after = world.vitals(PLAYER).cur_hp;
    assert!(
        hp_after < hp_before,
        "mob's nuke should have damaged the player ({hp_before} → {hp_after})"
    );
    assert!(
        has_opcode(&drain(&mut out), server_packets::opcodes::MAGIC_SKILL_USE),
        "the client must see MagicSkillUse so the mob plays its cast animation"
    );
}
fn set_casting(world: &mut World, oid: i32) {
    world
        .objects
        .add_components(&oid, Casting(cast_of(NUKE, PLAYER)));
}
#[test]
fn a_fighter_mob_does_not_cast_while_moving() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    edit_template(&mut world, |t| t.ai_type = AiType::Fighter);
    certain_skill_chance(&mut world);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    set_walking(&mut world, NPC_OID, 100, 900, 100);

    let cast_started = try_cast(&mut world, NPC_OID, PLAYER);

    assert!(!cast_started, "a moving non-mage must not cast");

    world.objects.remove_component::<Movement>(&NPC_OID);
    assert!(
        try_cast(&mut world, NPC_OID, PLAYER),
        "standing still, the same mob casts"
    );
}

#[test]
fn a_mob_immobilizes_a_moving_target_and_mutes_a_casting_one() {
    const HOLD: i32 = 8403;
    const SILENCE: i32 = 8404;
    let jab = Skill {
        cast_range: 140,
        ..nuke()
    };
    let hold = npc_skill(
        HOLD,
        "Hold",
        vec![SkillEffect::BlockActions {
            allowed_skills: Vec::new(),
        }],
    );
    let silence = npc_skill(SILENCE, "Silence", vec![SkillEffect::Mute]);
    let chosen = |prepare: fn(&mut World)| {
        let (mut world, _db, _l) = mob_world(&[jab.clone(), hold.clone(), silence.clone()]);
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        engage(&mut world);
        prepare(&mut world);
        assert!(try_cast(&mut world, NPC_OID, PLAYER));
        world.comp::<Casting>(NPC_OID).0.skill_id
    };

    assert_eq!(chosen(|_| {}), NUKE, "an idle target: by range");
    assert_eq!(
        chosen(|world| set_walking(world, PLAYER, 100, 900, 100)),
        HOLD,
        "a running target is held"
    );
    assert_eq!(
        chosen(|world| set_casting(world, PLAYER)),
        SILENCE,
        "a casting target is muted"
    );
}

/// A MAGE skips the skill-chance ladder's `isMoving` test; what stops a running
/// mage is that attackables cannot cast while moving.
#[test]
fn mage_mob_does_not_cast_while_running() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    set_walking(&mut world, NPC_OID, 100, 900, 100);

    try_cast(&mut world, NPC_OID, PLAYER);

    assert!(
        !world.objects.has_component::<Casting>(&NPC_OID),
        "a mage with move data in flight must not have started a cast"
    );
    assert!(
        world.objects.has_component::<Movement>(&NPC_OID),
        "and the refusal must leave the chase alone — Java's doCast just returns"
    );

    world.objects.remove_component::<Movement>(&NPC_OID);

    try_cast(&mut world, NPC_OID, PLAYER);

    assert!(
        world.objects.has_component::<Casting>(&NPC_OID),
        "standing still, the same mage casts the same nuke at the same target"
    );
}

#[test]
fn a_mob_with_a_cast_in_flight_does_not_chase() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    if let Some(p) = world.objects.get_component_mut::<Position>(&NPC_OID) {
        p.x = 1000;
    }

    set_casting(&mut world, NPC_OID);

    ai::npc_ai_tick(&mut world);

    assert!(
        !world.objects.has_component::<Movement>(&NPC_OID),
        "a mob mid-cast must not have been given a chase to run"
    );

    world.objects.remove_component::<Casting>(&NPC_OID);

    ai::npc_ai_tick(&mut world);

    assert!(
        world.objects.has_component::<Movement>(&NPC_OID),
        "with no cast in flight the same setup chases"
    );
}

#[test]
fn a_mob_does_not_cast_what_it_cannot_or_need_not() {
    type Step = fn(&mut World);
    const FELLOW: i32 = NPC_OID + 7;
    fn carry_might(world: &mut World) {
        let buff = model::skill::active_buff::ActiveBuff {
            skill_id: SELF_BUFF,
            abnormal_type: "MIGHT".into(),
            abnormal_level: 1,
            ..test_buff()
        };
        world.objects.add_components(&NPC_OID, Buffs(vec![buff]));
    }
    let costly = Skill {
        mp_consume: 400,
        ..nuke()
    };
    let rows: [(&str, Skill, i32, Step, i32, Step); 3] = [
        (
            "a buff of this level is on already",
            might(),
            PLAYER,
            carry_might,
            PLAYER,
            |world| world.objects.add_components(&NPC_OID, Buffs::default()),
        ),
        (
            "not enough MP",
            costly,
            PLAYER,
            |world| world.vitals_mut(NPC_OID).cur_mp = 10.0,
            PLAYER,
            |world| world.vitals_mut(NPC_OID).cur_mp = 500.0,
        ),
        (
            "an enemy skill at a fellow monster",
            nuke(),
            FELLOW,
            |world| add_test_npc(world, FELLOW, MAGE_NPC, "Monster", 5, 140, 0, 0),
            PLAYER,
            |_| {},
        ),
    ];
    for (label, skill, target, obstacle, then_target, clear) in rows {
        let (mut world, _db, _l) = mob_world(&[skill]);
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        engage(&mut world);
        obstacle(&mut world);
        assert!(!try_cast(&mut world, NPC_OID, target), "{label}");
        clear(&mut world);
        assert!(try_cast(&mut world, NPC_OID, then_target), "{label}: gone");
    }
}

#[test]
fn heal_is_skipped_at_full_hp_and_taken_when_wounded() {
    let (mut world, _db, _l) = mob_world(&[self_heal()]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);

    assert!(
        !try_cast(&mut world, NPC_OID, PLAYER),
        "a healthy mob must not waste its heal"
    );

    // Below 33 % HP the heal chance `(100 - hp%) * 1.5` exceeds 100, so it is
    // certain.
    set_hp_share(&mut world, NPC_OID, 0.1);
    assert!(
        try_cast(&mut world, NPC_OID, PLAYER),
        "at 10 % HP the heal chance is 135 % — the mob must heal itself"
    );
    assert!(
        world.objects.has_component::<Casting>(&NPC_OID),
        "the heal cast should be in flight"
    );
}

#[test]
fn a_mob_mid_cast_does_not_start_a_second_one() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);

    assert!(try_cast(&mut world, NPC_OID, PLAYER), "first cast starts");
    assert!(
        !try_cast(&mut world, NPC_OID, PLAYER),
        "a mob already casting must not start another spell"
    );
}

/// A `SELF` / `POINT_BLANK` skill is cast on the mob itself, not on the hated
/// player, so only those within its radius are hit.
#[test]
fn a_self_target_skill_is_cast_at_the_caster_not_the_hated_player() {
    let mut stun = npc_skill(NUKE, "Stun", vec![]);
    stun.target_type = TargetType::Self_;
    stun.affect_scope = AffectScope::PointBlank;
    stun.affect_range = 150;
    stun.affect_object = AffectObject::NotFriend;
    stun.is_continuous = true;
    stun.is_debuff = true;
    stun.abnormal_type = "STUN".into();
    stun.abnormal_level = 1;
    stun.cast_range = -1;
    let (mut world, _db, _l) = mob_world(&[stun]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);

    assert!(try_cast(&mut world, NPC_OID, PLAYER));

    let cast = world.comp::<Casting>(NPC_OID);
    assert_eq!(
        cast.0.target_object_id, NPC_OID,
        "SELF resolves to the caster; the hated player is only who the AI was \
         thinking about"
    );
}

#[test]
fn an_enemy_skill_is_still_cast_at_the_hated_player() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);

    assert!(try_cast(&mut world, NPC_OID, PLAYER));
    assert_eq!(world.comp::<Casting>(NPC_OID).0.target_object_id, PLAYER);
}

#[test]
fn a_monsters_call_pc_drags_the_player_onto_it() {
    let (mut world, _db, _l) = mob_world(&[npc_skill(
        NUKE,
        "Summon",
        vec![SkillEffect::CallPc {
            item_id: 0,
            item_count: 0,
        }],
    )]);
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);

    advance_world(&mut world, 30);

    let pos = world.position(PLAYER);
    assert_eq!(
        (pos.x, pos.y),
        (100, 0),
        "the player is yanked onto the caster"
    );
    let packets = drain(&mut out);
    assert!(
        packets
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::FLY_TO_LOCATION)),
        "FlyToLocation is what animates the drag; without it the client keeps \
         drawing the player where they were"
    );
    // `StopMove` must be broadcast: dropping the component alone leaves the
    // client animating the old run.
    assert!(
        packets
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::STOP_MOVE)),
        "the drag must broadcast StopMove for the victim"
    );
    // No `MagicSkillCanceled` is sent for the caster: its cast completes
    // normally.
    let cancels = subject_ids(&packets, server_packets::opcodes::MAGIC_SKILL_CANCELED);
    assert!(
        !cancels.contains(&NPC_OID),
        "the drag must not cancel the caster's own cast; got {cancels:?}"
    );
}

#[test]
fn a_mob_mid_swing_still_casts() {
    let mut nuke = nuke();
    nuke.reuse_delay = 5000;
    let (mut world, _db, _l) = mob_world(&[nuke]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    world.objects.add_components(
        &NPC_OID,
        model::components::combat::AttackState {
            attack_end_tick: world.tick + 100,
            stance_until_tick: world.tick + 200,
            swing_seq: 0,
            finish_cancelled: false,
            auto_attacking: true,
        },
    );

    advance_world(&mut world, 30);

    assert!(
        world
            .objects
            .get_component::<Reuses>(&NPC_OID)
            .is_some_and(|r| !r.0.is_empty()),
        "the cast ladder must run while the swing winds down — Java's only \
         mid-swing refusal is `doAutoAttack`'s"
    );
}

#[test]
fn a_mob_mid_swing_does_not_start_a_second_swing() {
    let (mut world, _db, _l) = mob_world(&[]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    let end = world.tick + 100;
    world.objects.add_components(
        &NPC_OID,
        model::components::combat::AttackState {
            attack_end_tick: end,
            stance_until_tick: world.tick + 200,
            swing_seq: 0,
            finish_cancelled: false,
            auto_attacking: true,
        },
    );

    advance_world(&mut world, 30);

    assert_eq!(
        world
            .objects
            .get_component::<model::components::combat::AttackState>(&NPC_OID)
            .map(|st| st.attack_end_tick),
        Some(end),
        "`doAutoAttack` refuses while `isAttackingNow()`, so the in-flight \
         swing's end tick must not be pushed out by a fresh one"
    );
}

#[test]
fn a_casting_mob_does_not_swing() {
    let (mut world, _db, _l) = mob_world(&[]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    set_casting(&mut world, NPC_OID);

    advance_world(&mut world, 30);

    assert_eq!(
        world
            .objects
            .get_component::<model::components::combat::AttackState>(&NPC_OID)
            .map(|st| st.attack_end_tick),
        Some(0),
        "a mob mid-cast neither swings nor moves until the cast resolves"
    );
}

/// A mob measures its cast range in 3D, unlike a player's cast, which is
/// checked in 2D.
#[test]
fn a_mob_measures_its_cast_range_in_3d() {
    fn casts_at_height(target_z: i32) -> bool {
        let nuke = nuke();
        let (mut world, _db, _l) = mob_world(&[nuke]);
        let _out = ingame_caster(&mut world, CID, PLAYER, 500, 0);
        if let Some(pos) = world.objects.get_component_mut::<Position>(&PLAYER) {
            pos.z = target_z;
        }
        engage(&mut world);
        try_cast(&mut world, NPC_OID, PLAYER)
    }

    assert!(
        casts_at_height(0),
        "flat 400 units is inside the 617-unit reach"
    );
    assert!(
        !casts_at_height(700),
        "same 400 units on the map, but 806 in 3D — out of cast range"
    );
}

#[test]
fn suicide_skill_detonates_only_below_thirty_percent() {
    let bomb = Skill {
        is_suicide_attack: true,
        ..nuke()
    };
    let (mut world, _db, _l) = mob_world(&[bomb]);
    assert_eq!(
        world
            .data
            .npc_ai_skills
            .get(MAGE_NPC)
            .unwrap()
            .get(AiSkillScope::Suicide),
        &[(NUKE, 1)],
        "a suicide skill lands in the SUICIDE bucket…"
    );
    assert!(
        world
            .data
            .npc_ai_skills
            .get(MAGE_NPC)
            .unwrap()
            .get(AiSkillScope::Attack)
            .is_empty(),
        "…and nowhere else (Java's ladder is exclusive)"
    );

    certain_skill_chance(&mut world);
    let _rx = ingame_caster(&mut world, CID, PLAYER, 60, 0);
    let npc = engage(&mut world);

    assert!(!try_suicide(&mut world, npc, PLAYER));
    assert!(!world.objects.has_component::<Casting>(&npc));

    set_hp_share(&mut world, npc, 0.2);
    assert!(try_suicide(&mut world, npc, PLAYER));
    assert!(
        world.objects.has_component::<Casting>(&npc),
        "the bomber opened with its suicide skill"
    );
}

fn put_nuke_in_slot_one(world: &mut World, params: &[(&str, &str)]) {
    edit_template(world, |t| {
        t.ai_skill_params.insert("Skill01_ID".into(), (NUKE, 1));
        t.ai_params.retain(|name, _| !name.starts_with("Skill01_"));
        for (name, value) in params {
            t.ai_params
                .insert(format!("Skill01_{name}"), (*value).into());
        }
    });
}

/// A `Skill0N_ID` skill with no probability, distance check, high-HP gate or
/// attack hint is never picked by the AI.
#[test]
fn a_slotted_skill_without_a_probability_is_never_cast() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    put_nuke_in_slot_one(&mut world, &[]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let npc = engage(&mut world);

    assert!(!try_cast(&mut world, npc, PLAYER));
    assert!(!world.objects.has_component::<Casting>(&npc));

    put_nuke_in_slot_one(&mut world, &[("MainAttack", "1")]);
    assert!(try_cast(&mut world, npc, PLAYER));
}

/// `Skill01_Probablity` is out of 10000. The nuke is in both `LONG_RANGE` and
/// GENERAL, so a refusal rolls twice.
#[test]
fn a_slot_probability_gates_the_cast() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    put_nuke_in_slot_one(&mut world, &[("Probablity", "3000")]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let npc = engage(&mut world);

    world.force_rolls([3000, 3000]);
    assert!(!try_cast(&mut world, npc, PLAYER));
    assert_eq!(world.forced_rolls_len(), 0, "both rungs rolled");

    world.force_roll(2999);
    assert!(try_cast(&mut world, npc, PLAYER));
}

#[test]
fn a_slot_distance_band_gates_the_cast() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    put_nuke_in_slot_one(&mut world, &[("Check_Dist", "1"), ("Dist_Min", "300")]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let npc = engage(&mut world);

    assert!(!try_cast(&mut world, npc, PLAYER));

    put_nuke_in_slot_one(&mut world, &[("Check_Dist", "1"), ("Dist_Max", "300")]);
    assert!(try_cast(&mut world, npc, PLAYER));
}

#[test]
fn a_slot_high_hp_gate_reads_the_caster() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    put_nuke_in_slot_one(&mut world, &[("HighHP", "50"), ("HPTarget", "1")]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let npc = engage(&mut world);
    set_hp_share(&mut world, npc, 0.5);
    assert!(
        !try_cast(&mut world, npc, PLAYER),
        "at exactly 50 % it is not above HighHP"
    );
    set_hp_share(&mut world, npc, 0.8);
    assert!(try_cast(&mut world, npc, PLAYER));
}

#[test]
fn a_crowded_bomber_detonates_before_it_shuffles() {
    let bomb = Skill {
        is_suicide_attack: true,
        ..nuke()
    };
    let (mut world, _db, _l) = mob_world(&[bomb]);
    certain_skill_chance(&mut world);
    let _out = ingame_caster(&mut world, CID, PLAYER, 60, 0);
    let npc = engage(&mut world);
    add_test_npc(&mut world, NPC_OID + 1, 40001, "Monster", 5, 100, 0, 0);
    set_hp_share(&mut world, npc, 0.2);
    world.force_roll(0);

    ai::npc_ai_tick(&mut world);

    assert!(
        world.objects.has_component::<Casting>(&npc),
        "the bomber detonated"
    );
}

#[test]
fn the_random_walk_roll_casts_a_buff_first() {
    let (mut world, _db, _l) = mob_world(&[might()]);
    edit_template(&mut world, |t| t.random_walk = true);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, NPC_OID, MAGE_NPC, "Monster", 5, 100, 0, 0);
    world.force_roll(0);

    ai::npc_ai_tick(&mut world);

    assert_eq!(
        world
            .objects
            .get_component::<Casting>(&NPC_OID)
            .map(|c| c.0.skill_id),
        Some(SELF_BUFF),
        "the idle mob buffed itself"
    );
    assert!(
        !world.objects.has_component::<Movement>(&NPC_OID),
        "and did not wander"
    );
}

#[test]
fn an_npc_skill_row_without_its_skill_is_skipped() {
    use data::npc_data::{NPCS_DIR, NpcData};
    const NPC: i32 = 41_240;
    let mut skills = data::skill_data::SkillData::empty();
    skills.insert_for_test(Skill {
        id: 9_242,
        level: 2,
        ..Default::default()
    });
    let xml = format!(
        r#"<list><npc id="{NPC}" level="1" type="Monster" name="Caster"><skillList>
            <skill id="9242" level="2" />
            <skill id="9242" level="1" />
            <skill id="9243" level="1" />
        </skillList></npc></list>"#
    );
    let (checked, unchecked) = with_datapack_file(NPCS_DIR, &xml, |root| {
        (
            NpcData::load_with_skills(root, false, &skills, false),
            NpcData::load_from_with(root, false),
        )
    });
    assert_eq!(checked.get(NPC).unwrap().skill_list, [(9_242, 2)]);
    assert_eq!(
        unchecked.get(NPC).unwrap().skill_list,
        [(9_242, 1), (9_243, 1)]
    );
}
