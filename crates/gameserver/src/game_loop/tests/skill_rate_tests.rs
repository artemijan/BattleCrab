//! `MagicMpCost` / `Reuse` — the per-`magicType` MP-cost and cooldown rates
//! (G16).
//!
//! Java keeps two `magicType → factor` maps on `CreatureStat` (`_mpConsumeStat`
//! / `_reuseStat`), merged multiplicatively by the two effect handlers and read
//! by `getMpConsume(skill)` / `getReuseTime(skill)`. Until this landed, both
//! effects were icon-only markers: Arcane Wisdom cost nothing to *have*.

use super::*;
use crate::game_loop::skills::abnormal::has_buff;

use crate::game_loop::skills::effects::{
    merge_skill_rates, mp_consume_for, remove_skill_rates, reuse_time_for,
};
use data::model::components::stats::SkillRateStats;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::TargetType;

const CASTER: i32 = 7001;
const CID: u32 = 1;

/// A skill of `magic_type` costing `mp_consume` MP with a `reuse_delay` ms
/// cooldown — the *victim* of the rates, not a carrier of them.
fn cost_skill(id: i32, magic_type: i32, mp_consume: i32, reuse_delay: i32) -> Skill {
    Skill {
        id,
        name: format!("Cost{id}"),
        magic_type,
        mp_consume,
        reuse_delay,
        ..Default::default()
    }
}

/// A rate buff: `MagicMpCost`/`Reuse` percentages on one bucket.
fn rate_skill(id: i32, effects: Vec<SkillEffect>) -> Skill {
    Skill {
        id,
        name: format!("Rate{id}"),
        target_type: TargetType::Self_,
        is_continuous: true,
        effect_point: 100,
        abnormal_time: 120,
        effects,
        ..Default::default()
    }
}

fn mp_cost(magic_type: i32, amount: f64) -> SkillEffect {
    SkillEffect::MagicMpCost { magic_type, amount }
}

fn reuse_rate(magic_type: i32, amount: f64) -> SkillEffect {
    SkillEffect::Reuse { magic_type, amount }
}

/// The cooldown actually armed for `skill` on `oid`, in ms. `None` when the
/// reuse map holds no entry — which is itself an outcome here, since Java's
/// `> 10` gate drops a short enough cooldown rather than registering it.
fn armed_reuse_ms(world: &World, oid: i32, skill: &Skill) -> Option<i32> {
    world
        .objects
        .get_component::<Reuses>(&oid)?
        .0
        .get(&skill.reuse_key())
        .map(|x| x.total_ms)
}

/// `mergeMpConsumeTypeValue(magicType, amount/100 + 1, mul)`: every buff is a
/// factor on **its own bucket only**, two of them compound (0.81, not 0.80),
/// and the `div` on exit undoes one in any order. A −100 factor is 0, which no
/// division undoes: the bucket is reset (the port divided by 0, and every
/// skill of that `magicType` was free from then on).
#[test]
fn mp_cost_buffs_multiply_their_bucket_and_come_off_in_any_order() {
    // The base cost, the buffs' amounts, the cost under all of them and under
    // all but the first.
    for (label, cost, amounts, under_all, without_first) in [
        ("a discount", 100, vec![-30.0], 70, 100),
        ("two overlapping", 1000, vec![-10.0, -10.0], 810, 900),
        ("a free cast", 100, vec![-100.0], 0, 100),
        ("a positive amount is a penalty", 50, vec![200.0], 150, 50),
    ] {
        let (mut world, _db, _l) = cast_test_world();
        let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
        let magic = cost_skill(9500, 1, cost, 0);
        let physical = cost_skill(9501, 0, cost, 0);
        let mp = |world: &World, skill| mp_consume_for(world, CASTER, skill);
        assert_eq!(mp(&world, &magic), cost, "{label}: unbuffed");

        let buffs: Vec<Skill> = (9510..)
            .zip(amounts)
            .map(|(id, amount)| rate_skill(id, vec![mp_cost(1, amount)]))
            .collect();
        for buff in &buffs {
            merge_skill_rates(&mut world, CASTER, buff);
        }
        assert_eq!(mp(&world, &magic), under_all, "{label}: under all");
        assert_eq!(mp(&world, &physical), cost, "{label}: the other bucket");

        remove_skill_rates(&mut world, CASTER, &buffs[0]);
        assert_eq!(mp(&world, &magic), without_first, "{label}: one gone");
        for buff in &buffs[1..] {
            remove_skill_rates(&mut world, CASTER, buff);
        }
        // Dropped, rather than left at 0.9999.
        let rates = world.comp::<SkillRateStats>(CASTER);
        assert!(rates.mp_consume.is_empty(), "{label}: no entry left");
    }
}

/// `getReuseTime` scales the delay the same way — but returns **before** the
/// multiply for a static-reuse or static (`isMagic == 2`) skill, which is what
/// keeps Super Haste's −99 % away from fixed cooldowns.
#[test]
fn a_reuse_buff_shortens_cooldowns_except_the_static_ones() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);

    let physical = cost_skill(9502, 0, 0, 10_000);
    let mut static_reuse = cost_skill(9503, 0, 0, 10_000);
    static_reuse.static_reuse = true;
    let static_skill = cost_skill(9504, 2, 0, 10_000);

    // Quick Recovery 3's shape: −20 on magicType 0 — plus the same on bucket 2,
    // so the static skill below is refused by the *bypass* and not merely by
    // having no rate in its bucket.
    let buff = rate_skill(9514, vec![reuse_rate(0, -20.0), reuse_rate(2, -20.0)]);
    merge_skill_rates(&mut world, CASTER, &buff);

    assert_eq!(reuse_time_for(&world, CASTER, &physical), 8_000);
    assert_eq!(
        reuse_time_for(&world, CASTER, &static_reuse),
        10_000,
        "<staticReuse>true</staticReuse> bypasses the rate"
    );
    assert_eq!(
        reuse_time_for(&world, CASTER, &static_skill),
        10_000,
        "so does isMagic == 2"
    );
}

/// The cooldown the port actually *arms* is the scaled one, and Java's `> 10`
/// gate is applied to it — so a −99 % rate can take a short skill out of the
/// reuse map altogether rather than parking it there for 9 ms.
#[test]
fn the_armed_cooldown_is_the_scaled_one() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let skill = cost_skill(9505, 0, 0, 4_000);

    let buff = rate_skill(9515, vec![reuse_rate(0, -75.0)]);
    merge_skill_rates(&mut world, CASTER, &buff);
    set_skill_reuse(&mut world, CASTER, &skill);
    let armed = armed_reuse_ms(&world, CASTER, &skill).expect("a cooldown was armed");
    assert_eq!(armed, 1_000, "4 s x 0.25");

    // Super Haste's -99 on a 1 s skill lands under the 10 ms floor.
    let super_haste = rate_skill(9516, vec![reuse_rate(0, -99.0)]);
    remove_skill_rates(&mut world, CASTER, &buff);
    merge_skill_rates(&mut world, CASTER, &super_haste);
    let short = cost_skill(9506, 0, 0, 1_000);
    set_skill_reuse(&mut world, CASTER, &short);
    assert!(
        armed_reuse_ms(&world, CASTER, &short).is_none(),
        "10 ms is below Java's threshold, so nothing is registered at all"
    );
}

/// The rates ride the *buff*, not the cast: landing the buff merges them and
/// its expiry unmerges them, like `DefenceTrait`. Both carriers are icon-only
/// otherwise, so this also proves they still survive the empty-effects guard.
#[test]
fn the_rates_arrive_and_leave_with_the_buff() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = cost_skill(9500, 1, 200, 6_000);

    let mut song = rate_skill(9517, vec![mp_cost(1, -50.0), reuse_rate(1, -50.0)]);
    song.name = "Test Song".into();
    world.data.skill_data.insert_for_test(song.clone());

    effects::apply_skill_effects(&mut world, CASTER, CASTER, &song);
    assert!(
        has_buff(&world, CASTER, 9517),
        "an effect-less rate buff still lands as a timed buff"
    );
    assert_eq!(mp_consume_for(&world, CASTER, &victim), 100);
    assert_eq!(reuse_time_for(&world, CASTER, &victim), 3_000);

    effects::handle_buff_expire(&mut world, CASTER, 9517);
    assert_eq!(mp_consume_for(&world, CASTER, &victim), 200);
    assert_eq!(reuse_time_for(&world, CASTER, &victim), 6_000);
}

/// **The gate: a real cast spends the discounted MP and arms the shortened
/// cooldown.** Both accessors are exercised above in isolation; this is the
/// proof they are actually wired into `use_magic`'s precheck,
/// `handle_skill_finish`'s consume, and `set_skill_reuse`.
#[test]
fn a_cast_spends_the_discounted_mp_and_arms_the_shortened_cooldown() {
    use data::model::components::skills::SkillBook;

    let (mut world, _db, _l) = cast_test_world();
    let mut nuke = cost_skill(9520, 1, 40, 20_000);
    nuke.hit_time = 100;
    nuke.target_type = TargetType::Self_;
    nuke.effects = vec![SkillEffect::Heal { power: 1.0 }];
    world.data.skill_data.insert_for_test(nuke.clone());

    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world.comp_mut::<SkillBook>(CASTER).0.insert(9520, 1);
    let mp_before = world.vitals(CASTER).cur_mp;

    // Arcane Wisdom's −30 % on magic, plus a −50 % reuse on the same bucket.
    let song = rate_skill(9521, vec![mp_cost(1, -30.0), reuse_rate(1, -50.0)]);
    merge_skill_rates(&mut world, CASTER, &song);
    drain(&mut out);

    use_magic(&mut world, CID, CASTER, 9520, true, false);
    // `startCasting` hands `MagicSkillUse` the reuse it just armed, so the
    // client's cooldown shade matches the server's.
    let msu = drain(&mut out)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
        .expect("MagicSkillUse broadcast");
    assert_eq!(
        i32::from_le_bytes(msu[29..33].try_into().unwrap()),
        10_000,
        "MagicSkillUse carries the scaled reuse"
    );
    advance_ticks(&mut world, 60);

    let spent = mp_before - world.vitals(CASTER).cur_mp;
    assert!(
        (spent - 28.0).abs() < 1e-6,
        "the 40 MP nuke cost 28, spent {spent}"
    );
    let armed = armed_reuse_ms(&world, CASTER, &nuke).expect("a cooldown was armed");
    assert_eq!(armed, 10_000, "20 s halved");
}

/// The **precheck** reads the scaled cost too (Java `checkUseConditions`:
/// `getMpConsume(skill) + getMpInitialConsume(skill)`), so a discount doesn't
/// just refund MP after the fact — it makes an unaffordable skill castable.
#[test]
fn the_discount_makes_an_unaffordable_skill_castable() {
    use data::model::components::combat::Casting;
    use data::model::components::skills::SkillBook;

    let (mut world, _db, _l) = cast_test_world();
    let mut nuke = cost_skill(9522, 1, 60, 0);
    nuke.hit_time = 1_000;
    nuke.target_type = TargetType::Self_;
    nuke.effects = vec![SkillEffect::Heal { power: 1.0 }];
    world.data.skill_data.insert_for_test(nuke);

    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world.comp_mut::<SkillBook>(CASTER).0.insert(9522, 1);
    // The pool is 50 — less than the raw 60.
    assert_eq!(world.vitals(CASTER).cur_mp, 50.0);
    drain(&mut out);

    use_magic(&mut world, CID, CASTER, 9522, true, false);
    assert!(
        world.objects.get_component::<Casting>(&CASTER).is_none(),
        "refused: 60 MP is more than the caster has"
    );

    let song = rate_skill(9523, vec![mp_cost(1, -50.0)]);
    merge_skill_rates(&mut world, CASTER, &song);
    use_magic(&mut world, CID, CASTER, 9522, true, false);
    assert!(
        world.objects.get_component::<Casting>(&CASTER).is_some(),
        "at 30 MP it goes through"
    );
}
