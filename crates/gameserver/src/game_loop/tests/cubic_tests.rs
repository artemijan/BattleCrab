//! Cubics — G29 slice 9.
//!
//! Cubics were chosen over agathions by the learnable-skill ranking:
//! `SummonCubic` has 12 learnable skills on this dist, `SummonAgathion` has
//! **zero** (all 166 are off every skill tree). See `PLAN_G29_CUBICS.md`.

use super::*;

use crate::data::cubic_data::{CubicSkill, CubicTargetType, CubicTemplate};
use crate::game_loop::skills::cubic::{Cubics, handle_cubic_action, summon_cubic};

const OWNER: i32 = 9911;
const CID: u32 = 1;
const FOE: i32 = NPC_OID + 20;

const CUBIC_ID: i32 = 1;
/// The cubic's attack skill, registered as a plain magical hit.
const CUBIC_SKILL: i32 = 4049;

/// A one-skill attack cubic: 900 s life, acts every 10 s, always succeeds.
fn attack_template(level: i32) -> CubicTemplate {
    CubicTemplate {
        id: CUBIC_ID,
        level,
        slot: 1,
        duration: 900,
        delay: 10,
        max_count: 30,
        power: 282.0,
        target_type: CubicTargetType::Target,
        skills: vec![CubicSkill {
            skill_id: CUBIC_SKILL,
            skill_level: 1,
            success_rate: 100,
            trigger_rate: 100,
            can_use_on_static_objects: true,
            target_type: None,
        }],
        hp_condition: None,
        range: Some(1000),
        health_percent: None,
    }
}

fn register(world: &mut World, t: CubicTemplate) {
    world.data.cubic_data.insert_for_test(t);
    let skill = Skill {
        id: CUBIC_SKILL,
        level: 1,
        effects: vec![model::skill::effects::SkillEffect::MagicalDamage {
            power: 50.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
            abnormals: Vec::new(),
            abnormal_modifier: 1.0,
            repeat_count: 1,
            chance_to_repeat: 0,
        }],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(skill);
}

fn cubics(world: &World) -> Vec<i32> {
    world
        .objects
        .get_component::<Cubics>(&OWNER)
        .map(|c| c.ids())
        .unwrap_or_default()
}

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

/// The baseline: summoning attaches a cubic to the player.
#[test]
fn summoning_attaches_a_cubic() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));

    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    assert_eq!(cubics(&world), vec![CUBIC_ID]);
}

/// A cubic is not a world object — it must not appear in the NPC store, or it
/// would be targetable, attackable and visible as a creature.
#[test]
fn a_cubic_is_not_a_world_object() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    let count = |w: &mut World| npc_oids_where(w, |_| true).len();
    let before = count(&mut world);

    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    assert_eq!(count(&mut world), before, "no NPC entity was spawned");
}

/// Re-casting the same cubic replaces it rather than stacking a second copy.
#[test]
fn recasting_replaces_rather_than_stacks() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    register(&mut world, attack_template(2));

    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    summon_cubic(&mut world, OWNER, CUBIC_ID, 2);
    assert_eq!(cubics(&world), vec![CUBIC_ID], "still exactly one");
    assert_eq!(
        world.objects.get_component::<Cubics>(&OWNER).unwrap().0[0].level,
        2,
        "upgraded to the newly cast level"
    );
}

/// Java returns outright when the existing cubic outranks the new one — a
/// weaker cast must not downgrade it.
#[test]
fn a_weaker_recast_does_not_downgrade() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    register(&mut world, attack_template(2));

    summon_cubic(&mut world, OWNER, CUBIC_ID, 2);
    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    assert_eq!(
        world.objects.get_component::<Cubics>(&OWNER).unwrap().0[0].level,
        2,
        "the higher-level cubic survives the weaker cast"
    );
}

/// The action tick casts the cubic's skill at the owner's current target.
#[test]
fn the_cubic_attacks_the_owners_target() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    add_test_npc(&mut world, FOE, 20001, "Monster", 20, 100, 0, 0);
    world
        .objects
        .get_component_mut::<TargetRef>(&OWNER)
        .unwrap()
        .0 = Some(FOE);

    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    let before = hp(&world, FOE);
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert!(
        hp(&world, FOE) < before,
        "the cubic's skill damaged the target"
    );
}

/// With no target there is nothing to hit, and the cubic must not spend a
/// charge on a cast that never happened.
#[test]
fn a_cubic_with_no_target_does_nothing() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));

    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert_eq!(
        world.objects.get_component::<Cubics>(&OWNER).unwrap().0[0].remaining_count,
        30,
        "no charge spent when no skill fired"
    );
}

/// `maxCount` counts *actions*: the cubic goes away once it has acted that
/// many times.
#[test]
fn a_cubic_expires_after_max_count_actions() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut t = attack_template(1);
    t.max_count = 2;
    register(&mut world, t);
    add_test_npc(&mut world, FOE, 20001, "Monster", 20, 100, 0, 0);
    world
        .objects
        .get_component_mut::<TargetRef>(&OWNER)
        .unwrap()
        .0 = Some(FOE);

    // The dummy must survive both casts: a dead target yields no cast, so it
    // would spend no charge and the cubic would never reach zero. (That is
    // correct behaviour — it is what made the first draft of this test fail.)
    {
        let v = world.objects.get_component_mut::<Vitals>(&FOE).unwrap();
        v.max_hp = 100_000;
        v.cur_hp = 100_000.0;
    }

    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert_eq!(cubics(&world), vec![CUBIC_ID], "one charge left");
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert!(
        cubics(&world).is_empty(),
        "spent its last charge and went away"
    );
}

/// The cubic stops when its duration runs out.
#[test]
fn a_cubic_expires_after_its_duration() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));

    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    world.tick += 900 * 10 + 1;
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert!(cubics(&world).is_empty(), "duration elapsed");
}

/// `<hp type="GREATER" percent="33"/>` gates the *owner*: a badly wounded
/// player's attack cubic stops firing.
#[test]
fn the_owner_hp_condition_gates_the_cast() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut t = attack_template(1);
    t.hp_condition = Some(crate::data::cubic_data::HpCondition {
        percent: 33,
        greater: true,
    });
    register(&mut world, t);
    add_test_npc(&mut world, FOE, 20001, "Monster", 20, 100, 0, 0);
    world
        .objects
        .get_component_mut::<TargetRef>(&OWNER)
        .unwrap()
        .0 = Some(FOE);
    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);

    // Drop the owner to 10% — below the 33% floor.
    {
        let v = world.objects.get_component_mut::<Vitals>(&OWNER).unwrap();
        v.cur_hp = v.max_hp as f64 * 0.10;
    }
    let before = hp(&world, FOE);
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert_eq!(hp(&world, FOE), before, "wounded owner's cubic held fire");

    // Back above the floor and it acts again.
    {
        let v = world.objects.get_component_mut::<Vitals>(&OWNER).unwrap();
        v.cur_hp = v.max_hp as f64;
    }
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert!(hp(&world, FOE) < before, "healthy owner's cubic fires");
}

/// A target beyond `<range>` is not cast at.
#[test]
fn a_target_out_of_range_is_skipped() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    add_test_npc(&mut world, FOE, 20001, "Monster", 20, 100, 0, 0);
    world
        .objects
        .get_component_mut::<TargetRef>(&OWNER)
        .unwrap()
        .0 = Some(FOE);
    // Shove the target well past the 1000-unit range.
    world.objects.get_component_mut::<Position>(&FOE).unwrap().x += 5000;

    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    let before = hp(&world, FOE);
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert_eq!(hp(&world, FOE), before, "out of range, no cast");
}

/// Cubics do not survive their owner leaving the world.
#[test]
fn cubics_do_not_outlive_their_owner() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);

    crate::game_loop::skills::cubic::on_owner_leave_world(&mut world, OWNER);
    assert!(cubics(&world).is_empty());
}

/// A cubic must reach other players' clients: `CharInfo` carries the id list,
/// and it was hard-coded to zero before this slice — the same shape as the
/// abnormal-visual bug G19 found.
#[test]
fn char_info_carries_the_cubic_ids() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);

    let v = model::PlayerView::of(&world.objects, OWNER).unwrap();
    let with =
        crate::network::server_packets::ex_char_info(&v, &[], &[CUBIC_ID], &Default::default());
    let without = crate::network::server_packets::ex_char_info(&v, &[], &[], &Default::default());
    assert_eq!(
        with.len(),
        without.len() + 2,
        "one cubic adds exactly one short to the packet"
    );
}

/// `ExCharInfo`'s two length prefixes (each counting itself) cover the whole
/// packet, with a title, a cubic, an abnormal and a team effect in play; the
/// team effect is skipped when the list already shows it.
#[test]
fn ex_char_info_blocks_add_up() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    world
        .objects
        .get_component_mut::<model::Player>(&OWNER)
        .unwrap()
        .title = "Tït".into();
    world
        .objects
        .get_component_mut::<model::Player>(&OWNER)
        .unwrap()
        .team = 2;
    let v = model::PlayerView::of(&world.objects, OWNER).unwrap();
    let state = crate::network::server_packets::CharInfoState {
        team_aves: Some([477, 29]),
        ..Default::default()
    };
    let pkt = crate::network::server_packets::ex_char_info(&v, &[7], &[CUBIC_ID], &state);
    let cached = i16::from_le_bytes([pkt[3], pkt[4]]) as usize;
    let realtime = i16::from_le_bytes([pkt[3 + cached], pkt[4 + cached]]) as usize;
    assert_eq!(3 + cached + realtime, pkt.len());
    let shown = crate::network::server_packets::ex_char_info(&v, &[29], &[CUBIC_ID], &state);
    assert_eq!(shown.len(), pkt.len() - 2, "VP_KEEP is not sent twice");
}

/// The converse of the max-count fix above, pinned so it can't regress: a
/// cubic whose target is already dead does not spend a charge.
#[test]
fn a_dead_target_costs_no_charge() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    add_test_npc(&mut world, FOE, 20001, "Monster", 20, 100, 0, 0);
    world
        .objects
        .get_component_mut::<TargetRef>(&OWNER)
        .unwrap()
        .0 = Some(FOE);
    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);

    world
        .objects
        .get_component_mut::<Vitals>(&FOE)
        .unwrap()
        .dead = true;
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert_eq!(
        world.objects.get_component::<Cubics>(&OWNER).unwrap().0[0].remaining_count,
        30,
        "no charge spent on a corpse"
    );
}

/// The point of the caster entity: cubic damage must scale off the **cubic's**
/// `power`, not its owner's m.atk.
///
/// Java's `Cubic extends Creature` with `getBasePAtk()/getBaseMAtk()` both
/// returning `power / 10`, and casts with `skill.activateSkill(this, target)`.
/// Passing the owner instead made a levelled mage's cubic hit many times
/// harder than retail — a bug that no test would have caught, because damage
/// was still non-zero and still "worked".
#[test]
fn cubic_damage_scales_off_the_cubic_not_the_owner() {
    let damage_with_owner_matk = |m_atk: f64| {
        let (mut world, _db, _l) = combat_test_world();
        let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
        register(&mut world, attack_template(1));
        add_test_npc(&mut world, FOE, 20001, "Monster", 20, 100, 0, 0);
        {
            let v = world.objects.get_component_mut::<Vitals>(&FOE).unwrap();
            v.max_hp = 100_000;
            v.cur_hp = 100_000.0;
        }
        world
            .objects
            .get_component_mut::<TargetRef>(&OWNER)
            .unwrap()
            .0 = Some(FOE);
        // Give the *owner* wildly different magic attack between runs.
        world
            .objects
            .get_component_mut::<CombatStats>(&OWNER)
            .unwrap()
            .m_atk = m_atk;

        summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
        let before = hp(&world, FOE);
        handle_cubic_action(&mut world, OWNER, CUBIC_ID);
        before - hp(&world, FOE)
    };

    let weak_owner = damage_with_owner_matk(10.0);
    let strong_owner = damage_with_owner_matk(5_000.0);
    assert!(weak_owner > 0.0, "the cubic actually hit ({weak_owner})");
    assert_eq!(
        weak_owner, strong_owner,
        "a 500x swing in the owner's m.atk must not change cubic damage \
         ({weak_owner} vs {strong_owner})"
    );
}

/// The cubic borrows its owner's **level** even though it uses its own power —
/// Java `Cubic.getLevel()` is `return _owner.getLevel()`. With the caster
/// resolving to level 1 instead, every cast was resisted and the cubic did no
/// damage at all.
#[test]
fn the_cubic_borrows_its_owners_level() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);

    let caster = world.objects.get_component::<Cubics>(&OWNER).unwrap().0[0].caster_oid;
    let owner_level = world.objects.get_component::<Player>(&OWNER).unwrap().level;
    assert_eq!(
        effects::creature_level_for_test(&world, caster),
        owner_level,
        "the cubic reports its owner's level"
    );
}

/// The caster entity must die with the cubic, or every summon leaks one.
#[test]
fn the_caster_entity_is_cleaned_up() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    let caster = world.objects.get_component::<Cubics>(&OWNER).unwrap().0[0].caster_oid;
    assert!(
        world
            .objects
            .get_component::<CombatStats>(&caster)
            .is_some()
    );

    crate::game_loop::skills::cubic::remove_cubic(&mut world, OWNER, CUBIC_ID);
    assert!(
        world
            .objects
            .get_component::<CombatStats>(&caster)
            .is_none(),
        "caster entity despawned with the cubic"
    );
}

/// Summon Cubic of Secrets (47910): its buff's `<endEffects>` unsummon
/// cubic 29 when it ends.
#[test]
fn the_cubic_buffs_unsummon_their_cubic_at_the_end() {
    let secrets = dist::skills().get(47910, 1).cloned().unwrap();
    assert!(matches!(
        secrets.end_effects.as_slice(),
        [model::skill::effects::SkillEffect::UnsummonCubic { cubic_id: 29 }]
    ));

    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    let carrier = Skill {
        id: 99_300,
        level: 1,
        is_continuous: true,
        abnormal_time: 60,
        abnormal_level: 1,
        abnormal_type: "CUBIC_TEST".into(),
        effects: vec![model::skill::effects::SkillEffect::Lucky],
        start_effects: Vec::new(),
        end_effects: vec![model::skill::effects::SkillEffect::UnsummonCubic { cubic_id: CUBIC_ID }],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(carrier.clone());
    effects::apply_continuous_effects(&mut world, OWNER, OWNER, &carrier, None, false);
    assert_eq!(cubics(&world), vec![CUBIC_ID]);

    effects::handle_buff_expire(&mut world, OWNER, 99_300);
    assert!(cubics(&world).is_empty());
}

/// `UnsummonCubic`: another id leaves the cubic alone; -1 takes them all.
#[test]
fn unsummon_cubic_takes_its_id_or_all() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register(&mut world, attack_template(1));
    summon_cubic(&mut world, OWNER, CUBIC_ID, 1);
    let unsummon = |cubic_id| Skill {
        id: 99_301,
        level: 1,
        effects: vec![model::skill::effects::SkillEffect::UnsummonCubic { cubic_id }],
        ..Default::default()
    };

    effects::apply_skill_effects(&mut world, OWNER, OWNER, &unsummon(CUBIC_ID + 1));
    assert_eq!(cubics(&world), vec![CUBIC_ID]);
    effects::apply_skill_effects(&mut world, OWNER, OWNER, &unsummon(-1));
    assert!(cubics(&world).is_empty());
}
