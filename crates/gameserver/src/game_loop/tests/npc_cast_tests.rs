//! NPC skill casting (G21): the `AttackableAI` cast ladder and the AI skill
//! scope buckets it walks.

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

/// A plain magic skill an NPC casts at its enemy, with no cast time.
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

/// A buff the mob casts on itself.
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

/// A world with one MAGE-type mob that knows `skills`, engaged on the player.
/// MAGE is used for the behaviour tests because it casts on every think
/// without the `hasSkillChance()` roll — otherwise the assertions would be
/// probabilistic.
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

/// The index is normally built once at `GameData::load_from`; tests register
/// templates afterwards, so rebuild it explicitly.
fn rebuild_ai_index(world: &mut World) {
    world.data.npc_ai_skills =
        NpcAiSkillIndex::build(&world.data.npc_data, &world.data.skill_data).into();
}

/// Put the mob in range and make it hate the player, so `think_attack` runs
/// with a live target.
pub(super) fn engage(world: &mut World) -> i32 {
    add_test_npc(world, NPC_OID, MAGE_NPC, "Monster", 5, 100, 0, 0);
    add_hate(world, NPC_OID, PLAYER, 100.0, 0.0);
    ai_intention_test(world, NPC_OID, NpcIntention::Attack);
    NPC_OID
}

/// Change the mob's template.
fn edit_template(world: &mut World, edit: impl FnOnce(&mut data::npc_data::NpcTemplate)) {
    let mut t = world.data.npc_data.get(MAGE_NPC).unwrap().clone();
    edit(&mut t);
    world.data.npc_data.insert_for_test(t);
}

/// Make `Npc.hasSkillChance` certain.
fn certain_skill_chance(world: &mut World) {
    edit_template(world, |t| {
        (t.min_skill_chance, t.max_skill_chance) = (100, 100)
    });
}

fn set_hp_share(world: &mut World, oid: i32, share: f64) {
    let v = world.vitals_mut(oid);
    v.cur_hp = v.max_hp as f64 * share;
}

// ---------------------------------------------------------------------------
// Bucketing (`NpcData.parse`'s AISkillScope ladder).

/// `NpcData.parse`'s ladder: the first arm that fits decides, `castRange` 150
/// parts the short from the long range, and everything castable is GENERAL.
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
            // Continuous comes before the attack arm.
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

    // The passive stat holders every mob carries are no AI skills.
    let passive = Skill {
        operate_type: OperateType::Passive,
        ..npc_skill(NUKE, "HP Increase", vec![])
    };
    let (world, _db, _l) = mob_world(&[passive]);
    assert!(world.data.npc_ai_skills.get(MAGE_NPC).is_none());
}

// ---------------------------------------------------------------------------
// The cast ladder.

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
    let packets = drain(&mut out);
    assert!(
        packets
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::MAGIC_SKILL_USE)),
        "the client must see MagicSkillUse so the mob plays its cast animation"
    );
}
fn set_moving(world: &mut World, oid: i32) {
    world.objects.add_components(
        &oid,
        Movement(model::movement::MoveData {
            start_x: 100,
            start_y: 0,
            start_z: 0,
            dest_x: 900,
            dest_y: 0,
            dest_z: 0,
            start_tick: world.tick,
            total_ticks: 100,
            speed: 0.0,
            geo_path: None,
            progress: None,
            last_broadcast_tick: None,
        }),
    );
}
fn set_casting(world: &mut World, oid: i32) {
    world
        .objects
        .add_components(&oid, Casting(cast_of(NUKE, PLAYER)));
}
#[test]
fn a_fighter_mob_does_not_cast_while_moving() {
    // A non-MAGE only casts when standing still. Its skill chance is certain,
    // so the movement alone decides.
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    edit_template(&mut world, |t| t.ai_type = AiType::Fighter);
    certain_skill_chance(&mut world);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    set_moving(&mut world, NPC_OID);

    let cast_started = try_cast(&mut world, NPC_OID, PLAYER);

    assert!(!cast_started, "a moving non-mage must not cast");

    world.objects.remove_component::<Movement>(&NPC_OID);
    assert!(
        try_cast(&mut world, NPC_OID, PLAYER),
        "standing still, the same mob casts"
    );
}

/// `thinkAttack`'s two situational rungs, ahead of the range-matched skills:
/// an IMMOBILIZE skill for a target on the move, a COT one (a mute) for a
/// target in the middle of a cast. Otherwise the mob uses the skill its range
/// calls for.
#[test]
fn a_mob_immobilizes_a_moving_target_and_mutes_a_casting_one() {
    const HOLD: i32 = 8403;
    const SILENCE: i32 = 8404;
    // The player stands 100 off: the short-range nuke's rung comes first.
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
        chosen(|world| set_moving(world, PLAYER)),
        HOLD,
        "a running target is held"
    );
    assert_eq!(
        chosen(|world| set_casting(world, PLAYER)),
        SILENCE,
        "a casting target is muted"
    );
}

/// A running MAGE must not cast either. The ladder guard in `try_cast` is
/// `(!npc.isMoving() && npc.hasSkillChance()) || (aiType == MAGE)` — the mage
/// arm deliberately skips the `isMoving()` test (its job is to skip the
/// skill-chance roll), so the thing that actually stops a running mage is
/// `Creature.doCast`'s first statement, "Attackables cannot cast while
/// moving". Without it every one of this dist's 402 MAGE templates nuked
/// mid-sprint.
#[test]
fn mage_mob_does_not_cast_while_running() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    set_moving(&mut world, NPC_OID);

    try_cast(&mut world, NPC_OID, PLAYER);

    assert!(
        !world.objects.has_component::<Casting>(&NPC_OID),
        "a mage with move data in flight must not have started a cast"
    );
    assert!(
        world.objects.has_component::<Movement>(&NPC_OID),
        "and the refusal must leave the chase alone — Java's doCast just returns"
    );

    // The zero case, so the assertion above is not passing for some unrelated
    // reason (no MP, target out of range, bucket empty): the same mob standing
    // still casts on the very next call.
    world.objects.remove_component::<Movement>(&NPC_OID);

    try_cast(&mut world, NPC_OID, PLAYER);

    assert!(
        world.objects.has_component::<Casting>(&NPC_OID),
        "standing still, the same mage casts the same nuke at the same target"
    );
}

/// `thinkAttack`'s very first line is `if (npc.isCastingNow()) return;`. Before
/// that guard the think fell straight past `try_cast` — which refuses a
/// *second*, concurrent cast and so reports `false` — into the range tail and
/// re-issued `chase()` every second. That is the reported bug: mobs sprinting
/// at the player with the cast bar still up.
#[test]
fn a_mob_with_a_cast_in_flight_does_not_chase() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    // Well outside the 40-unit attack range, so the range tail would order a
    // chase — but still inside the leash from its (100, 0) spawn.
    if let Some(p) = world.objects.get_component_mut::<Position>(&NPC_OID) {
        p.x = 1000;
    }

    // A cast in flight, exactly as `start_cast` leaves it.
    set_casting(&mut world, NPC_OID);

    ai::npc_ai_tick(&mut world);

    assert!(
        !world.objects.has_component::<Movement>(&NPC_OID),
        "a mob mid-cast must not have been given a chase to run"
    );

    // The zero case: drop the cast and the identical think does order the
    // chase, so the assertion above is testing the guard and not a mob that
    // was never going to move.
    world.objects.remove_component::<Casting>(&NPC_OID);

    ai::npc_ai_tick(&mut world);

    assert!(
        world.objects.has_component::<Movement>(&NPC_OID),
        "with no cast in flight the same setup chases"
    );
}

/// What keeps a mob from casting, each with the same mob casting once the
/// obstacle is gone.
#[test]
fn a_mob_does_not_cast_what_it_cannot_or_need_not() {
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
    type Step = fn(&mut World);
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
            // `Enemy.java`: not auto-attackable between two monsters.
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
    let mut heal = npc_skill(
        MOB_HEAL,
        "Mob Heal",
        vec![SkillEffect::Heal { power: 100.0 }],
    );
    heal.effect_point = 100;
    heal.is_debuff = false;
    heal.target_type = TargetType::Self_;
    heal.cast_range = -1;
    let (mut world, _db, _l) = mob_world(&[heal]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);

    // Full HP: `checkSkillTarget` rejects a heal on an undamaged target.
    assert!(
        !try_cast(&mut world, NPC_OID, PLAYER),
        "a healthy mob must not waste its heal"
    );

    // Below 33 % the heal chance `(100 - hp%) * 1.5` exceeds 100, so it is
    // certain — no flake.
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

// ---------------------------------------------------------------------------
// `Skill.getTarget` for an NPC caster (`checkSkillTarget`'s first line, and
// the re-resolve inside `SkillCaster.castSkill`).

/// The Catherok bug. Skill 4072 "Stun" is `targetType=SELF` /
/// `affectScope=POINT_BLANK` / `affectRange=150`: a shockwave centred on the
/// mob. The AI thinks about the hated player, but `doCast` resolves the target
/// through `Self.java`, so the cast lands on the **mob** and the ring decides
/// who is caught.
///
/// Casting it *at the player* instead made the player the primary affected
/// target, and the stun connected from however far away the mob happened to be
/// — which is how a monster standing on its spawn point stunned someone across
/// the field.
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
    engage(&mut world); // mob at x=100, player at the origin

    assert!(try_cast(&mut world, NPC_OID, PLAYER));

    let cast = world.comp::<Casting>(NPC_OID);
    assert_eq!(
        cast.0.target_object_id, NPC_OID,
        "SELF resolves to the caster; the hated player is only who the AI was \
         thinking about"
    );
}

/// The control: an `ENEMY` skill still goes where the AI aimed it. Without
/// this, "resolve every NPC cast through the handlers" could silently turn
/// every mob nuke into a self-cast and the test above would still pass.
#[test]
fn an_enemy_skill_is_still_cast_at_the_hated_player() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);

    assert!(try_cast(&mut world, NPC_OID, PLAYER));
    assert_eq!(world.comp::<Casting>(NPC_OID).0.target_object_id, PLAYER);
}

/// Porta's (20213) signature move, skill 4161 "Summon": `CallPc` on an `ENEMY`
/// target from a **monster** caster drags the victim onto the caster —
/// `stopMove`, `FlyToLocation(DUMMY)`, `setLocation(effector)`.
///
/// The effect had no handler, so the skill cast, animated for two seconds, and
/// did nothing; Porta read as a plain melee mob.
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
    engage(&mut world); // mob at x=100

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
    // `stopMove(null)` ends with `broadcastPacket(new StopMove(this))` — the
    // component drop alone leaves the client animating the old run.
    assert!(
        packets
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::STOP_MOVE)),
        "the drag must broadcast StopMove for the victim"
    );
    // Java sends no `MagicSkillCanceled` for the caster: its cast completes
    // normally and the client is left to end the summoning FX on its own
    // (skillgrp) timing. Cancelling from the caster would cut that leftover
    // short, but it is a packet Java never sends — pinned here so the
    // deviation is not reintroduced without a decision.
    let cancels = subject_ids(&packets, server_packets::opcodes::MAGIC_SKILL_CANCELED);
    assert!(
        !cancels.contains(&NPC_OID),
        "the drag must not cancel the caster's own cast; got {cancels:?}"
    );
}

// ---------------------------------------------------------------------------
// `thinkAttack`'s swing/cast interleave. Java gates the *swing* on
// `isAttackDisabled()` inside `Creature.doAutoAttack`, and gates the whole
// think on `npc.isCastingNow()` — two separate rules that the port had
// collapsed into one "busy swinging, come back later" return at the top of
// `think_attack`.

/// A mob whose swing is still winding down keeps thinking, and keeps casting.
///
/// This is what made Porta (20213) look like a plain melee mob. The AI thinks
/// once a second plus once at each swing's end, but the mid-swing return meant
/// only the swing-end think ever reached the cast ladder — one
/// `hasSkillChance()` roll per swing instead of one per second. At Porta's 253
/// atk. spd. that is half the rolls, and since its Stun (4073) cools down in
/// 6 s while rolls came ~18 s apart, the SHORT_RANGE rung always had Stun ready
/// and the GENERAL rung holding Summon (4161) was never reached: 300 s of
/// melee produced 11 stuns and 0 summons.
#[test]
fn a_mob_mid_swing_still_casts() {
    let mut nuke = nuke();
    // A reuse delay is what the cast leaves behind to assert on.
    nuke.reuse_delay = 5000;
    let (mut world, _db, _l) = mob_world(&[nuke]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engage(&mut world);
    // Swing in flight, ending well past the next think.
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

/// The other half: the swing itself is still refused while one is in flight,
/// so lifting the gate off the ladder must not let a mob double-swing.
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

/// `thinkAttack`'s first line — `if ((npc == null) || npc.isCastingNow())
/// return;`. A 1 s think landing inside a 2 s cast used to fall through to the
/// swing tail, so a casting mob also punched.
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

/// `AttackableAI.checkSkillTarget` gates the cast on
/// `Util.checkIfInRange(skill.getCastRange(), npc, target, true)` — and that
/// trailing `true` is `includeZAxis`. A mob measures its cast range in **3D**,
/// unlike the player's `SkillCaster.castSkill` gate (2D), so it will not open
/// fire on something far above or below it even when the flat map distance
/// looks fine. The port measured 2D here and would have nuked up a cliff.
///
/// `engage` puts the mob at x=100 (radius 8); the player sits at x=500
/// (radius 9). Reach is `castRange 600 + 8 + 9 = 617` against a flat distance
/// of 400 — comfortably inside. Lift the player 700 units and the 3D distance
/// is `hypot(400, 700) ≈ 806`, well outside, while the 2D distance never moves.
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

/// The SUICIDE bucket (`isSuicideAttack`): exclusive in the classify ladder,
/// and cast only below 30 % HP — a healthy bomber never detonates, a wounded
/// one opens with it before the ordinary ladder.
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

    // Pin `hasSkillChance()` (default 7-15 %) so the assertions aren't
    // probabilistic — Java rolls it for the suicide block too.
    certain_skill_chance(&mut world);
    let _rx = ingame_caster(&mut world, CID, PLAYER, 60, 0);
    let npc = engage(&mut world);

    // Full HP: the suicide block is skipped.
    assert!(!try_suicide(&mut world, npc, PLAYER));
    assert!(!world.objects.has_component::<Casting>(&npc));

    // Below 30 %: it detonates.
    set_hp_share(&mut world, npc, 0.2);
    assert!(try_suicide(&mut world, npc, PLAYER));
    assert!(
        world.objects.has_component::<Casting>(&npc),
        "the bomber opened with its suicide skill"
    );
}

/// Name `NUKE` in the mob's `Skill01_ID` parameter slot, with `params` as
/// that slot's scalar rows (replacing any earlier ones).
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

/// `AttackableAI.allowsParameterizedCast`: a skill in a `Skill0N_ID` slot with
/// no probability, no distance check, no high-HP gate and no attack hint is
/// never an AI pick (1705 templates on this dist name skills this way).
#[test]
fn a_slotted_skill_without_a_probability_is_never_cast() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    put_nuke_in_slot_one(&mut world, &[]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let npc = engage(&mut world);

    assert!(!try_cast(&mut world, npc, PLAYER));
    assert!(!world.objects.has_component::<Casting>(&npc));

    // An attack hint alone lets it through.
    put_nuke_in_slot_one(&mut world, &[("MainAttack", "1")]);
    assert!(try_cast(&mut world, npc, PLAYER));
}

/// `Skill01_Probablity` is out of 10000: `Rnd.get(10000) < probability`.
/// The nuke sits in both LONG_RANGE and GENERAL, so a refusal rolls twice.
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

/// `Check_Dist` with `Dist_Min`/`Dist_Max` (2D): out of the band, no cast.
#[test]
fn a_slot_distance_band_gates_the_cast() {
    let (mut world, _db, _l) = mob_world(&[nuke()]);
    put_nuke_in_slot_one(&mut world, &[("Check_Dist", "1"), ("Dist_Min", "300")]);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let npc = engage(&mut world);

    // The mob stands 100 from the player: inside Dist_Min.
    assert!(!try_cast(&mut world, npc, PLAYER));

    put_nuke_in_slot_one(&mut world, &[("Check_Dist", "1"), ("Dist_Max", "300")]);
    assert!(try_cast(&mut world, npc, PLAYER));
}

/// `HighHP` with `HPTarget 1`: the caster must stay above the threshold.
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

/// The SUICIDE block runs straight after the geodata gate, ahead of the crowd
/// shuffle: a crowded bomber below 30 % detonates instead of stepping aside.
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
    // A second mob in the same spot: the shuffle's trigger.
    add_test_npc(&mut world, NPC_OID + 1, 40001, "Monster", 5, 100, 0, 0);
    set_hp_share(&mut world, npc, 0.2);
    // Would fire the 3-in-100 shuffle if it were reached first.
    world.force_roll(0);

    ai::npc_ai_tick(&mut world);

    assert!(
        world.objects.has_component::<Casting>(&npc),
        "the bomber detonated"
    );
}

/// `thinkActive`'s random walk first offers the mob its buffs: the 1-in-30
/// roll casts the self-buff instead of wandering.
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

/// `NpcData.parse`: a `<skillList>` row whose skill SkillData lacks is skipped
/// (`skill not found`), so a repeated id keeps the level that exists. Without
/// the skills to check against, the last row wins and the unknown one stays.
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
