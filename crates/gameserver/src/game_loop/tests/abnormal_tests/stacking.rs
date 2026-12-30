//! `EffectList.addActive`'s stacking rules past plain abnormal-level
//! replacement: herbs (`abnormalInstant`) and `irreplaceableBuff` park the
//! buff they meet hidden, subordinate abnormals from different casters stack,
//! and `removedOnAnyActionExceptMove` buffs end on a cast; plus the fame and
//! clan reputation a skill costs.

use super::*;
use data::model::stats::{Stat, StatModifierType};

const MIGHT: i32 = 9401;
const HERB: i32 = 9402;
const OTHER: i32 = 2003;

/// A self buff of abnormal type `PA_UP` adding `amount` P. Atk.
fn pa_up(id: i32, level: i32, amount: f64) -> Skill {
    let mut s = cc_skill(id, SkillEffect::Root, "PA_UP");
    s.effects = vec![SkillEffect::StatModifier(
        model::skill::effects::StatModifierEffect {
            stat: Stat::PhysicalAttack,
            mode: StatModifierType::Diff,
            amount,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        },
    )];
    s.effect_point = 100;
    s.is_debuff = false;
    s.abnormal_level = level;
    s.abnormal_time = 60;
    s
}

fn entry(world: &World, oid: i32, skill_id: i32) -> Option<model::skill::active_buff::ActiveBuff> {
    world
        .objects
        .get_component::<Buffs>(&oid)
        .and_then(|b| b.0.iter().find(|x| x.skill_id == skill_id).cloned())
}

/// Java: `if ((skill.isAbnormalInstant() || existingSkill.isIrreplaceableBuff())
/// && ids differ) existingInfo.setInUse(false)` — the herb does not erase the
/// buff it overrides, it parks it. While parked the buff adds nothing and shows
/// no icon; once the herb ends, `updateEffectList` puts it back in use.
#[test]
fn an_herb_parks_the_buff_it_overrides_and_gives_it_back() {
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(pa_up(MIGHT, 1, 10.0));
    let mut herb = pa_up(HERB, 2, 100.0);
    herb.abnormal_instant = true;
    world.data.skill_data.insert_for_test(herb);
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    land(&mut world, MIGHT, CASTER);
    land(&mut world, HERB, CASTER);
    let might = entry(&world, CASTER, MIGHT).expect("the overridden buff stays on the list");
    assert!(!might.in_use && !might.on_buff_bar(), "parked: no icon");
    assert!(entry(&world, CASTER, HERB).is_some_and(|h| h.in_use));
    assert_eq!(
        stat_add(&world, CASTER, Stat::PhysicalAttack),
        100.0,
        "only the herb's P. Atk counts while the buff is parked"
    );

    effects::handle_buff_expire(&mut world, CASTER, HERB);
    assert!(
        entry(&world, CASTER, MIGHT).is_some_and(|m| m.in_use),
        "the herb gone, the buff is back in use"
    );
    assert_eq!(stat_add(&world, CASTER, Stat::PhysicalAttack), 10.0);
}

/// The same pair without the herb flag: the higher level simply replaces.
#[test]
fn without_the_herb_flag_the_higher_level_replaces() {
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(pa_up(MIGHT, 1, 10.0));
    world.data.skill_data.insert_for_test(pa_up(HERB, 2, 100.0));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    land(&mut world, MIGHT, CASTER);
    land(&mut world, HERB, CASTER);
    assert!(entry(&world, CASTER, MIGHT).is_none());
}

/// `else if (skill.isIrreplaceableBuff()) info.setInUse(false)`: a lower
/// irreplaceable buff is not refused, it lands hidden behind the higher one
/// and takes over when that one ends.
#[test]
fn a_lower_irreplaceable_buff_lands_hidden() {
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(pa_up(MIGHT, 2, 10.0));
    let mut lower = pa_up(HERB, 1, 100.0);
    lower.irreplaceable_buff = true;
    world.data.skill_data.insert_for_test(lower);
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    land(&mut world, MIGHT, CASTER);
    land(&mut world, HERB, CASTER);
    assert!(
        entry(&world, CASTER, HERB).is_some_and(|b| !b.in_use),
        "landed, but hidden"
    );
    assert!(entry(&world, CASTER, MIGHT).is_some_and(|b| b.in_use));

    effects::handle_buff_expire(&mut world, CASTER, MIGHT);
    assert!(entry(&world, CASTER, HERB).is_some_and(|b| b.in_use));
}

/// `subordinationAbnormalType`: two poisons of one abnormal type stack when
/// different casters landed them, and replace each other when one caster did.
#[test]
fn subordinate_poisons_from_two_casters_stack() {
    const POISON_A: i32 = 9403;
    const POISON_B: i32 = 9404;
    let (mut world, _db, _l) = cc2_world();
    for id in [POISON_A, POISON_B] {
        let mut s = cc_skill(id, SkillEffect::Root, "POISON");
        s.subordination_abnormal_type = "POISON".into();
        world.data.skill_data.insert_for_test(s);
    }
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);
    let _o = ingame_caster(&mut world, 3, OTHER, 0, 50);

    land(&mut world, POISON_A, VICTIM);
    let b = skill_by_id(&world, POISON_B, 1).unwrap();
    effects::apply_skill_effects(&mut world, OTHER, VICTIM, &b);
    assert!(
        has_buff(&world, VICTIM, POISON_A) && has_buff(&world, VICTIM, POISON_B),
        "two casters' poisons sit side by side"
    );

    effects::handle_buff_expire(&mut world, VICTIM, POISON_B);
    land(&mut world, POISON_B, VICTIM);
    assert!(
        !has_buff(&world, VICTIM, POISON_A) && has_buff(&world, VICTIM, POISON_B),
        "one caster's second poison replaces the first"
    );
}

/// `SkillCaster.startCasting` → `stopEffectsOnAction()` unless the skill is
/// `withoutAction`: a `removedOnAnyActionExceptMove` buff ends with the cast.
#[test]
fn a_cast_ends_the_buffs_removed_on_any_action() {
    const STEALTH: i32 = 9405;
    const SPELL: i32 = 9406;
    const QUIET_SPELL: i32 = 9407;
    let (mut world, _db, _l) = cc2_world();
    let mut stealth = pa_up(STEALTH, 1, 0.0);
    stealth.abnormal_type = "HIDE".into();
    stealth.removed_on_any_action_except_move = true;
    world.data.skill_data.insert_for_test(stealth);
    let mut spell = pa_up(SPELL, 1, 0.0);
    spell.abnormal_type = "SPEED_UP".into();
    world.data.skill_data.insert_for_test(spell.clone());
    world.data.skill_data.insert_for_test(Skill {
        id: QUIET_SPELL,
        without_action: true,
        ..spell
    });
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    land(&mut world, STEALTH, CASTER);
    let quiet = skill_by_id(&world, QUIET_SPELL, 1).unwrap();
    crate::game_loop::skills::cast::start_casting(&mut world, CID, CASTER, &quiet, CASTER);
    assert!(
        has_buff(&world, CASTER, STEALTH),
        "a withoutAction skill leaves it"
    );
    crate::game_loop::skills::cast::stop_casting(&mut world, CASTER);

    let spell = skill_by_id(&world, SPELL, 1).unwrap();
    crate::game_loop::skills::cast::start_casting(&mut world, CID, CASTER, &spell, CASTER);
    assert!(!has_buff(&world, CASTER, STEALTH), "any other cast ends it");
}

/// `startCasting` pays `famePointConsume` from the player's fame; short of it,
/// the cast does not start.
#[test]
fn a_cast_pays_its_fame_and_refuses_without_it() {
    const FAMED: i32 = 9408;
    let (mut world, _db, _l) = cc2_world();
    world.cfg.character.max_personal_fame_points = 100_000;
    let mut s = pa_up(FAMED, 1, 0.0);
    s.fame_point_consume = 3000;
    world.data.skill_data.insert_for_test(s);
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let fame = |world: &World| {
        world
            .objects
            .get_component::<model::Player>(&CASTER)
            .unwrap()
            .fame
    };
    world
        .objects
        .get_component_mut::<model::Player>(&CASTER)
        .unwrap()
        .fame = 5000;

    let famed = skill_by_id(&world, FAMED, 1).unwrap();
    crate::game_loop::skills::cast::start_casting(&mut world, CID, CASTER, &famed, CASTER);
    assert_eq!(fame(&world), 2000);
    assert!(world.objects.has_component::<Casting>(&CASTER));
    crate::game_loop::skills::cast::stop_casting(&mut world, CASTER);

    crate::game_loop::skills::cast::start_casting(&mut world, CID, CASTER, &famed, CASTER);
    assert_eq!(fame(&world), 2000, "2000 does not cover 3000");
    assert!(
        !world.objects.has_component::<Casting>(&CASTER),
        "the cast does not start"
    );
}

/// A skill's `clanRepConsume` comes off the clan's score when the cast starts,
/// with its line. A clan short of it is refused at the request, and once more
/// at the start, should the score have dropped in between.
#[test]
fn a_cast_pays_its_clan_reputation_and_refuses_without_it() {
    use network::server_packets::sm_ids;
    const COSTLY: i32 = 9412;
    const CLAN: i32 = 500;
    let (mut world, _db, _l) = cc2_world();
    let mut s = pa_up(COSTLY, 1, 0.0);
    s.target_type = TargetType::Self_;
    s.clan_rep_consume = 300;
    world.data.skill_data.insert_for_test(s);
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world
        .objects
        .get_component_mut::<SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(COSTLY, 1);
    let mut clan = test_clan(CLAN, CASTER);
    clan.reputation_score = 500;
    world.clans.insert(CLAN, clan);
    world
        .objects
        .get_component_mut::<model::Player>(&CASTER)
        .unwrap()
        .clan_id = CLAN;
    drain(&mut out);

    use_magic(&mut world, CID, CASTER, COSTLY, false, false);
    assert!(world.objects.has_component::<Casting>(&CASTER));
    assert_eq!(world.clans[&CLAN].reputation_score, 200, "300 are paid");
    assert!(has_sm(
        &drain(&mut out),
        sm_ids::S1_CLAN_REPUTATION_HAS_BEEN_CONSUMED
    ));
    crate::game_loop::skills::cast::stop_casting(&mut world, CASTER);
    drain(&mut out);

    let costly = skill_by_id(&world, COSTLY, 1).unwrap();
    for at_start in [false, true] {
        if at_start {
            crate::game_loop::skills::cast::start_casting(&mut world, CID, CASTER, &costly, CASTER);
        } else {
            use_magic(&mut world, CID, CASTER, COSTLY, false, false);
        }
        assert!(
            !world.objects.has_component::<Casting>(&CASTER),
            "200 do not cover 300 (at the start: {at_start})"
        );
        assert_eq!(
            sm_count(&drain(&mut out), sm_ids::THE_CLAN_REPUTATION_IS_TOO_LOW),
            1
        );
        assert_eq!(world.clans[&CLAN].reputation_score, 200, "nothing is taken");
    }
}

/// `Player.getSkillList` leaves out `blockActionUseSkill` skills and those
/// with `displayInList` false.
#[test]
fn the_skill_list_leaves_out_blocked_and_unlisted_skills() {
    let (mut world, _db, _l) = cc2_world();
    let mut blocked = pa_up(9409, 1, 0.0);
    blocked.block_action_use_skill = true;
    let mut unlisted = pa_up(9410, 1, 0.0);
    unlisted.display_in_list = false;
    world.data.skill_data.insert_for_test(blocked);
    world.data.skill_data.insert_for_test(unlisted);
    world.data.skill_data.insert_for_test(pa_up(9411, 1, 0.0));
    let book = model::components::skills::SkillBook(rustc_hash::FxHashMap::from_iter([
        (9409, 1),
        (9410, 1),
        (9411, 1),
    ]));
    let packet = network::enter_world::skill_list(
        &book,
        &Default::default(),
        &Default::default(),
        &Default::default(),
        false,
        &world.data,
    );
    assert_eq!(packet[0], 0x5F);
    assert_eq!(i32::from_le_bytes(packet[1..5].try_into().unwrap()), 1);
    assert_eq!(i32::from_le_bytes(packet[13..17].try_into().unwrap()), 9411);
}

/// How many `SystemMessage`s with `id` are in `out`.
fn sm_count(out: &[Vec<u8>], id: i16) -> usize {
    out.iter()
        .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE && sm_id(p) == id)
        .count()
}

/// `BuffInfo`'s lines to the bearer: "S1's effect can be felt." when a buff
/// lands, "The effect of S1 has been removed." for the copy a re-cast
/// replaces and for any removal, "S1 has worn off." when one runs out, and
/// nothing at all for a skill that hides its messages.
#[test]
fn buff_messages_follow_buff_info() {
    use network::server_packets::sm_ids::{
        S1_HAS_WORN_OFF, S1_S_EFFECT_CAN_BE_FELT, THE_EFFECT_OF_S1_HAS_BEEN_REMOVED,
    };
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(pa_up(MIGHT, 1, 10.0));
    let mut quiet = pa_up(9412, 1, 5.0);
    quiet.abnormal_type = "PD_UP".into();
    quiet.hiding_messages = true;
    world.data.skill_data.insert_for_test(quiet);
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    drain(&mut out);

    land(&mut world, MIGHT, CASTER);
    let pkts = drain(&mut out);
    assert_eq!(
        sm_count(&pkts, S1_S_EFFECT_CAN_BE_FELT),
        1,
        "felt on landing"
    );
    assert_eq!(sm_count(&pkts, THE_EFFECT_OF_S1_HAS_BEEN_REMOVED), 0);

    land(&mut world, MIGHT, CASTER);
    let pkts = drain(&mut out);
    assert_eq!(
        sm_count(&pkts, THE_EFFECT_OF_S1_HAS_BEEN_REMOVED),
        1,
        "the re-cast takes the old copy off"
    );
    assert_eq!(sm_count(&pkts, S1_S_EFFECT_CAN_BE_FELT), 1);

    effects::handle_buff_finish(&mut world, CASTER, MIGHT, effects::FinishType::Normal);
    let pkts = drain(&mut out);
    assert_eq!(sm_count(&pkts, S1_HAS_WORN_OFF), 1, "ran its course");
    assert_eq!(sm_count(&pkts, THE_EFFECT_OF_S1_HAS_BEEN_REMOVED), 0);

    land(&mut world, MIGHT, CASTER);
    drain(&mut out);
    effects::handle_buff_expire(&mut world, CASTER, MIGHT);
    let pkts = drain(&mut out);
    assert_eq!(
        sm_count(&pkts, THE_EFFECT_OF_S1_HAS_BEEN_REMOVED),
        1,
        "taken off"
    );
    assert_eq!(sm_count(&pkts, S1_HAS_WORN_OFF), 0);

    land(&mut world, MIGHT, CASTER);
    drain(&mut out);
    effects::handle_buff_finish(&mut world, CASTER, MIGHT, effects::FinishType::Silent);
    let pkts = drain(&mut out);
    assert_eq!(
        sm_count(&pkts, THE_EFFECT_OF_S1_HAS_BEEN_REMOVED),
        0,
        "silent"
    );
    assert_eq!(sm_count(&pkts, S1_HAS_WORN_OFF), 0, "silent");

    land(&mut world, 9412, CASTER);
    effects::handle_buff_expire(&mut world, CASTER, 9412);
    let pkts = drain(&mut out);
    assert_eq!(
        sm_count(&pkts, S1_S_EFFECT_CAN_BE_FELT),
        0,
        "isHidingMessages"
    );
    assert_eq!(
        sm_count(&pkts, THE_EFFECT_OF_S1_HAS_BEEN_REMOVED),
        0,
        "isHidingMessages"
    );
}

/// `BuffInfo.setInUse`: the buff an herb parks reads as removed, and when the
/// herb ends it can be felt again.
#[test]
fn a_parked_buff_reads_removed_then_felt_again() {
    use network::server_packets::sm_ids::{
        S1_S_EFFECT_CAN_BE_FELT, THE_EFFECT_OF_S1_HAS_BEEN_REMOVED,
    };
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(pa_up(MIGHT, 1, 10.0));
    let mut herb = pa_up(HERB, 2, 100.0);
    herb.abnormal_instant = true;
    world.data.skill_data.insert_for_test(herb);
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    land(&mut world, MIGHT, CASTER);
    drain(&mut out);

    land(&mut world, HERB, CASTER);
    let pkts = drain(&mut out);
    assert_eq!(
        sm_count(&pkts, THE_EFFECT_OF_S1_HAS_BEEN_REMOVED),
        1,
        "the parked buff"
    );
    assert_eq!(sm_count(&pkts, S1_S_EFFECT_CAN_BE_FELT), 1, "the herb");

    effects::handle_buff_expire(&mut world, CASTER, HERB);
    let pkts = drain(&mut out);
    assert_eq!(
        sm_count(&pkts, THE_EFFECT_OF_S1_HAS_BEEN_REMOVED),
        1,
        "the herb"
    );
    assert_eq!(
        sm_count(&pkts, S1_S_EFFECT_CAN_BE_FELT),
        1,
        "the buff, back"
    );
}

/// `EffectList.addActive`'s "fix for stacking trigger skills": a triggered
/// skill already on at the same level or higher is left alone — its clock is
/// not restarted.
#[test]
fn a_triggered_buff_already_on_is_not_refreshed() {
    let (mut world, _db, _l) = cc2_world();
    let mut proc_buff = pa_up(9413, 1, 10.0);
    proc_buff.is_triggered_skill = true;
    world.data.skill_data.insert_for_test(proc_buff);
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    land(&mut world, 9413, CASTER);
    let first = entry(&world, CASTER, 9413).expect("landed").expires_at_tick;
    world.tick += 50;
    land(&mut world, 9413, CASTER);
    assert_eq!(
        entry(&world, CASTER, 9413)
            .expect("still on")
            .expires_at_tick,
        first,
        "the second proc did not restart the clock"
    );
}

/// `SkillOperateType.isAura()` in `applyEffects`: an aura the target already
/// holds has its abnormal time reset in place, not re-added.
#[test]
fn an_aura_already_on_has_its_clock_reset() {
    let (mut world, _db, _l) = cc2_world();
    let mut aura = pa_up(9414, 1, 10.0);
    aura.operate_code = "A5".into();
    world.data.skill_data.insert_for_test(aura);
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    land(&mut world, 9414, CASTER);
    let first = entry(&world, CASTER, 9414).expect("landed").expires_at_tick;
    drain(&mut out);
    world.tick += 50;
    land(&mut world, 9414, CASTER);
    assert_eq!(
        entry(&world, CASTER, 9414)
            .expect("still on")
            .expires_at_tick,
        first + 50,
        "the clock starts over"
    );
    let pkts = drain(&mut out);
    assert_eq!(
        sm_count(
            &pkts,
            server_packets::sm_ids::THE_EFFECT_OF_S1_HAS_BEEN_REMOVED
        ),
        0,
        "not taken off and put back"
    );
}

/// `EffectList.add`: nothing lands on the dead but a skill that stays after
/// death.
#[test]
fn a_buff_does_not_land_on_the_dead_unless_it_stays_after_death() {
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(pa_up(MIGHT, 1, 10.0));
    let mut lasting = pa_up(9415, 1, 10.0);
    lasting.abnormal_type = "PD_UP".into();
    lasting.stay_after_death = true;
    world.data.skill_data.insert_for_test(lasting);
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&CASTER)
        .unwrap()
        .dead = true;

    land(&mut world, MIGHT, CASTER);
    land(&mut world, 9415, CASTER);
    assert!(
        entry(&world, CASTER, MIGHT).is_none(),
        "refused on the dead"
    );
    assert!(
        entry(&world, CASTER, 9415).is_some(),
        "stayAfterDeath lands"
    );
}
