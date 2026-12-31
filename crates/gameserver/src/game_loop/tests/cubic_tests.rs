//! Cubics — G29 slice 9.
//!
//! Cubics were chosen over agathions by the learnable-skill ranking:
//! `SummonCubic` has 12 learnable skills on this dist, `SummonAgathion` has
//! **zero** (all 166 are off every skill tree). See `PLAN_G29_CUBICS.md`.

use super::*;
use commons::number::ToNumber;

use crate::game_loop::skills::cubic::{
    Cubics, handle_cubic_action, on_owner_leave_world, remove_cubic, summon_cubic,
};
use data::cubic_data::{CubicSkill, CubicTargetType, CubicTemplate};

const OWNER: i32 = 9911;
const CID: u32 = 1;
const FOE: i32 = NPC_OID + 20;
const OTHER: i32 = 9912;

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
            ..Default::default()
        }],
        range: Some(1000),
        ..Default::default()
    }
}

/// The owner in the world, with the cubics of `templates` registered and their
/// skill: Cubic Strike's `ENEMY` as a plain magical hit.
fn cubic_world(
    templates: impl IntoIterator<Item = CubicTemplate>,
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    for t in templates {
        world.data.cubic_data.insert_for_test(t);
    }
    world.data.skill_data.insert_for_test(Skill {
        id: CUBIC_SKILL,
        level: 1,
        target_type: TargetType::Enemy,
        effects: vec![model::skill::effects::SkillEffect::MagicalDamage {
            power: 50.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        ..Default::default()
    });
    (world, rx)
}

/// A monster that outlives every cast, selected by the owner.
fn selected_foe(world: &mut World) {
    add_test_npc(world, FOE, 20001, "Monster", 20, 100, 0, 0);
    set_foe_hp(world, FOE_HP);
    world.comp_mut::<TargetRef>(OWNER).0 = Some(FOE);
}

const FOE_HP: f64 = 100_000.0;

fn set_foe_hp(world: &mut World, cur: f64) {
    set_hp_pool(world, FOE, cur, FOE_HP.to_i32());
}

/// The owner summons the cubic for itself.
fn summon(world: &mut World, cubic_id: i32, level: i32) {
    summon_cubic(world, OWNER, OWNER, cubic_id, level);
}

/// The cubics the owner has out: ids and levels.
fn cubics(world: &World) -> Vec<(i32, i32)> {
    let held = world.objects.get_component::<Cubics>(&OWNER);
    held.map_or(Vec::new(), |c| {
        c.0.iter().map(|c| (c.id, c.level)).collect()
    })
}

/// A cubic is not a world object — it must not appear in the NPC store, or it
/// would be targetable, attackable and visible as a creature.
#[test]
fn a_cubic_is_not_a_world_object() {
    let (mut world, _rx) = cubic_world([attack_template(1)]);
    let count = |w: &mut World| npc_oids_where(w, |_| true).len();
    let before = count(&mut world);

    summon(&mut world, CUBIC_ID, 1);
    assert_eq!(cubics(&world), [(CUBIC_ID, 1)]);
    assert_eq!(count(&mut world), before, "no NPC entity was spawned");
}

/// Re-casting the same cubic replaces it rather than stacking a second copy;
/// Java returns outright when the one that is out outranks the new one.
#[test]
fn recasting_replaces_a_cubic_that_is_no_stronger() {
    let (mut world, _rx) = cubic_world([attack_template(1), attack_template(2)]);
    for (step, cast, out) in [("first", 1, 1), ("stronger", 2, 2), ("weaker", 1, 2)] {
        summon(&mut world, CUBIC_ID, cast);
        assert_eq!(cubics(&world), [(CUBIC_ID, out)], "{step}");
    }
}

/// `SummonCubic` reads `Stat.MAX_CUBIC`: 1 without a mastery, so a second cubic
/// displaces the first. `CubicMastery` raises it, and the second one joins.
#[test]
fn a_second_cubic_needs_cubic_mastery() {
    let second = CubicTemplate {
        id: CUBIC_ID + 1,
        ..attack_template(1)
    };
    let (mut world, _rx) = cubic_world([attack_template(1), second]);
    summon(&mut world, CUBIC_ID, 1);
    summon(&mut world, CUBIC_ID + 1, 1);
    assert_eq!(cubics(&world), [(CUBIC_ID + 1, 1)], "no mastery");

    set_add_modifier(&mut world, OWNER, model::stats::Stat::MaxCubic, 1.0);
    summon(&mut world, CUBIC_ID, 1);
    assert_eq!(
        cubics(&world),
        [(CUBIC_ID + 1, 1), (CUBIC_ID, 1)],
        "mastery"
    );
}

/// The action casts the cubic's skill at the owner's target. `tryToUseSkill`
/// runs that through `skill.getTarget(owner, target, false, false, false)`: an
/// `ENEMY` skill refuses a corpse and a player the owner may not attack.
/// `RangeCondition` is `owner.calculateDistance2D(target) <= range`.
#[test]
fn the_cubic_attacks_the_owners_target_when_it_may() {
    let cases: [(&str, fn(&mut World), bool); 6] = [
        ("a monster in reach", |_| (), true),
        (
            "900 away and 600 below: 1082 in 3D",
            |w| {
                let p = w.position_mut(FOE);
                (p.x, p.z) = (900, -600);
            },
            true,
        ),
        ("out of range", |w| w.position_mut(FOE).x += 5000, false),
        ("a corpse", |w| w.vitals_mut(FOE).dead = true, false),
        (
            "an unflagged player",
            |w| w.comp_mut::<TargetRef>(OWNER).0 = Some(OTHER),
            false,
        ),
        (
            "no target",
            |w| w.comp_mut::<TargetRef>(OWNER).0 = None,
            false,
        ),
    ];
    for (case, arrange, strikes) in cases {
        let (mut world, _rx) = cubic_world([attack_template(1)]);
        let _other = ingame_caster(&mut world, 2, OTHER, 200, 0);
        selected_foe(&mut world);
        summon(&mut world, CUBIC_ID, 1);
        arrange(&mut world);

        let (owner, other) = (hp(&world, OWNER), hp(&world, OTHER));
        handle_cubic_action(&mut world, OWNER, CUBIC_ID);
        assert_eq!(hp(&world, FOE) < FOE_HP, strikes, "{case}");
        assert_eq!(hp(&world, OWNER), owner, "{case}: the owner is unhurt");
        assert_eq!(hp(&world, OTHER), other, "{case}: so is the other player");
        assert_eq!(cubics(&world), [(CUBIC_ID, 1)], "{case}: the cubic stays");
    }
}

/// Java reads `maxCount` into the template and never consults it: the cubic
/// lives out its duration however often it acts.
#[test]
fn a_cubic_outlives_its_max_count() {
    let (mut world, _rx) = cubic_world([CubicTemplate {
        max_count: 2,
        ..attack_template(1)
    }]);
    selected_foe(&mut world);
    summon(&mut world, CUBIC_ID, 1);
    for act in 1..=3 {
        let before = hp(&world, FOE);
        handle_cubic_action(&mut world, OWNER, CUBIC_ID);
        assert!(
            hp(&world, FOE) < before,
            "act {act} hits, past maxCount too"
        );
    }
    assert_eq!(cubics(&world), [(CUBIC_ID, 1)], "and is still out");
}

/// `activateCubicSkill` does nothing while the owner holds the skill's
/// reuse, and stamps it after a cast (`addTimeStamp`).
#[test]
fn a_cubic_skill_on_reuse_is_not_cast_again() {
    let (mut world, _rx) = cubic_world([attack_template(1)]);
    let skill = world.data.skill_data.get(CUBIC_SKILL, 1).unwrap().clone();
    world.data.skill_data.insert_for_test(Skill {
        reuse_delay: 60_000,
        ..skill
    });
    selected_foe(&mut world);
    summon(&mut world, CUBIC_ID, 1);

    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    let after_first = hp(&world, FOE);
    assert!(after_first < FOE_HP, "the first cast lands");
    assert!(
        world.comp::<Reuses>(OWNER).0.contains_key(&CUBIC_SKILL),
        "the owner holds the reuse"
    );
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert_eq!(
        hp(&world, FOE),
        after_first,
        "the second waits out the reuse"
    );
}

/// Java expires the cubic on its own timer at `duration`; the port's next
/// action is pulled forward to the expiry tick rather than running up to
/// one `delay` past it.
#[test]
fn a_cubic_goes_at_its_duration_not_a_delay_later() {
    let (mut world, _rx) = cubic_world([CubicTemplate {
        duration: 15,
        ..attack_template(1)
    }]);
    summon(&mut world, CUBIC_ID, 1);
    // Actions at 0 s and 10 s; the next would be 20 s, past the 15 s life.
    for second in 1..=15 {
        assert_eq!(cubics(&world).len(), 1, "still out before {second} s");
        world.tick += 10;
        apply_due_tasks(&mut world);
    }
    assert!(cubics(&world).is_empty(), "gone at 15 s");
}

/// `<hp type="GREATER" percent="33"/>` is Java's `HpCondition`, which reads
/// the **target**: the cubic holds fire on a target at or below 33 %, however
/// hurt its owner is.
#[test]
fn the_hp_condition_reads_the_target() {
    let (mut world, _rx) = cubic_world([CubicTemplate {
        hp_condition: Some(data::cubic_data::HpCondition {
            percent: 33,
            greater: true,
        }),
        ..attack_template(1)
    }]);
    selected_foe(&mut world);
    summon(&mut world, CUBIC_ID, 1);

    let floor = FOE_HP * 0.33;
    set_foe_hp(&mut world, floor);
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert_eq!(hp(&world, FOE), floor, "a target at the floor is spared");

    // A wounded owner and a healthy target: the cubic fires.
    let v = world.vitals_mut(OWNER);
    v.cur_hp = f64::from(v.max_hp) * 0.10;
    set_foe_hp(&mut world, FOE_HP);
    handle_cubic_action(&mut world, OWNER, CUBIC_ID);
    assert!(hp(&world, FOE) < FOE_HP, "the owner's own HP is not asked");
}

/// Cubics go with their owner, on leaving the world and on death (`Player.doDie`:
/// "Unsummon Cubics"). The caster entity must go with the cubic whichever way
/// it goes, or every summon leaks one.
#[test]
fn a_cubic_that_goes_takes_its_caster_entity() {
    let cases: [(&str, fn(&mut World)); 3] = [
        ("removed", |w| remove_cubic(w, OWNER, CUBIC_ID)),
        ("the owner leaves", |w| on_owner_leave_world(w, OWNER)),
        ("the owner dies", |w| {
            crate::game_loop::death::player_do_die(w, OWNER, FOE);
        }),
    ];
    for (case, end) in cases {
        let (mut world, _rx) = cubic_world([attack_template(1)]);
        selected_foe(&mut world);
        summon(&mut world, CUBIC_ID, 1);
        let caster = world.comp::<Cubics>(OWNER).0[0].caster_oid;
        let has_caster = |w: &World| w.objects.has_component::<CombatStats>(&caster);
        assert!(
            has_caster(&world),
            "{case}: a caster while the cubic is out"
        );

        end(&mut world);
        assert!(cubics(&world).is_empty(), "{case}");
        assert!(!has_caster(&world), "{case}: no caster is left");
    }
}

/// A cubic must reach other players' clients: summoning one sends an onlooker
/// a `CharInfo` whose cubic list holds its id, and losing it one with none.
#[test]
fn char_info_carries_the_cubic_ids() {
    let shown_id = 77;
    let (mut world, _rx) = cubic_world([CubicTemplate {
        id: shown_id,
        ..attack_template(1)
    }]);
    let mut onlooker = ingame_caster(&mut world, 2, OTHER, 50, 0);
    drain(&mut onlooker);
    let mut char_info = || {
        drain(&mut onlooker)
            .into_iter()
            .find(|p| p[0] == server_packets::opcodes::CHAR_INFO && char_info_object_id(p) == OWNER)
            .expect("the onlooker is sent the owner's CharInfo")
    };

    summon(&mut world, shown_id, 1);
    let with = char_info();
    remove_cubic(&mut world, OWNER, shown_id);
    let without = char_info();

    // The two part at the cubic list: a short count, then a short per id.
    let at = with
        .iter()
        .zip(&without)
        .position(|(a, b)| a != b)
        .expect("the packets differ");
    assert_eq!(
        with[at..at + 4],
        [1, 0, u8::try_from(shown_id).unwrap(), 0],
        "one id"
    );
    assert_eq!(without[at..at + 2], [0, 0], "an empty list");
    assert_eq!(with[at + 4..], without[at + 2..], "and nothing else");
}

/// The point of the caster entity: cubic damage must scale off the **cubic's**
/// `power`, not its owner's m.atk.
///
/// Java's `Cubic extends Creature` with `getBasePAtk()/getBaseMAtk()` both
/// returning `power / 10`, and casts with `skill.activateSkill(this, target)`.
/// Passing the owner instead made a levelled mage's cubic hit many times
/// harder than retail, and "it hits" does not catch that.
#[test]
fn cubic_damage_scales_off_the_cubic_not_the_owner() {
    let damage_with_owner_matk = |m_atk: f64| {
        let (mut world, _rx) = cubic_world([attack_template(1)]);
        selected_foe(&mut world);
        world.comp_mut::<CombatStats>(OWNER).m_atk = m_atk;
        summon(&mut world, CUBIC_ID, 1);
        // The skill pick, its success roll, then no magic crit (rolled in
        // the damage handler), so the two runs compare like for like.
        world.force_rolls([0, 0, 999]);
        handle_cubic_action(&mut world, OWNER, CUBIC_ID);
        FOE_HP - hp(&world, FOE)
    };

    let weak_owner = damage_with_owner_matk(10.0);
    assert!(weak_owner > 0.0, "the cubic actually hit ({weak_owner})");
    assert_eq!(weak_owner, damage_with_owner_matk(5_000.0));
}

/// The cubic borrows its owner's **level** even though it uses its own power —
/// Java `Cubic.getLevel()` is `return _owner.getLevel()`. With the caster
/// resolving to level 1 instead, every cast was resisted and the cubic did no
/// damage at all.
#[test]
fn the_cubic_borrows_its_owners_level() {
    let (mut world, _rx) = cubic_world([attack_template(1)]);
    summon(&mut world, CUBIC_ID, 1);
    let caster = world.comp::<Cubics>(OWNER).0[0].caster_oid;
    assert_eq!(
        effects::creature_level_for_test(&world, caster),
        world.player(OWNER).level
    );
}

/// `actionHeal` without a party takes the owner's servitors and pet as
/// candidates: the Life Cubic heals a wounded servitor ahead of its healthy
/// owner.
#[test]
fn a_heal_cubic_tends_the_owners_servitor() {
    const HEAL_SKILL: i32 = 4051;
    let (mut world, _rx) = cubic_world([]);
    world.data.cubic_data.insert_for_test(CubicTemplate {
        id: 3,
        level: 1,
        slot: 3,
        duration: 900,
        delay: 13,
        target_type: CubicTargetType::Heal,
        skills: vec![CubicSkill {
            skill_id: HEAL_SKILL,
            skill_level: 1,
            success_rate: 100,
            trigger_rate: 100,
            ..Default::default()
        }],
        ..Default::default()
    });
    world.data.skill_data.insert_for_test(Skill {
        id: HEAL_SKILL,
        level: 1,
        target_type: TargetType::Target,
        effects: vec![model::skill::effects::SkillEffect::Heal { power: 300.0 }],
        ..Default::default()
    });
    let mut t = data::npc_data::default_template(47391);
    t.type_name = "Servitor".into();
    t.level = 20;
    t.base_hp_max = 400.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    let servitor =
        crate::game_loop::servitor::summon_servitor(&mut world, OWNER, 47391, 1, 1200, 0, 0)
            .expect("summoned");
    let v = world.vitals_mut(servitor);
    v.cur_hp = f64::from(v.max_hp) * 0.2;
    let before = hp(&world, servitor);
    summon(&mut world, 3, 1);
    // `triggerRate` roll, `successRate` roll, then `nextDouble() > 0.2`.
    world.clear_forced_rolls();
    world.force_rolls([0, 0, 900_000]);
    handle_cubic_action(&mut world, OWNER, 3);
    assert!(hp(&world, servitor) > before, "the servitor was healed");
}
