//! E13.1b — the instant player-reward effects: exp/SP and XP scrolls, pet
//! XP crystals, clan reputation, PK scrolls, Sayha's Grace items and the
//! instance entry reset.

use super::*;
use crate::game_loop::skills::effects::apply_skill_effects;
use crate::model::skill::effects::SkillEffect;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 2301;
const CID: u32 = 1;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    drain(&mut rx);
    (world, rx)
}

fn instant(effects: Vec<SkillEffect>) -> Skill {
    Skill {
        id: 9602,
        level: 1,
        target_type: crate::model::skill::target::TargetType::Self_,
        effects,
        ..Default::default()
    }
}

fn player(world: &World) -> &crate::model::Player {
    world
        .objects
        .get_component::<crate::model::Player>(&PLAYER)
        .unwrap()
}

/// Every census name parses at the datapack's own carrier.
#[test]
fn reward_effects_parse_at_their_carriers() {
    let skills = dist::skills();
    let effects = |id: i32| skills.get(id, 1).unwrap().effects.clone();
    let has = |id: i32, f: &dyn Fn(&SkillEffect) -> bool| effects(id).iter().any(f);
    assert!(has(51400, &|e| matches!(
        e,
        SkillEffect::GiveExpAndSp {
            xp: 300_000,
            sp: 8100
        }
    )));
    assert!(has(59680, &|e| matches!(
        e,
        SkillEffect::GiveXp {
            xp: 200,
            level: 0,
            ..
        }
    )));
    assert!(has(40238, &|e| matches!(e, SkillEffect::GivePetXp { .. })));
    assert!(has(55362, &|e| matches!(
        e,
        SkillEffect::GiveClanReputation { reputation: 10 }
    )));
    assert!(has(39020, &|e| matches!(e, SkillEffect::PkCount { .. })));
    assert!(has(40289, &|e| matches!(e, SkillEffect::SayhaGraceSupport)));
    assert!(has(40289, &|e| matches!(
        e,
        SkillEffect::VitalityPointUp { .. }
    )));
    assert!(effects(40107).iter().any(|e| matches!(
        e,
        SkillEffect::ResetInstanceEntry { instance_ids } if instance_ids.windows(2).all(|w| w[0] < w[1])
    )));
}

/// `GiveExpAndSp`: nothing unless both amounts are set; then the bare exp and
/// SP with the zero-bonus acquisition line.
#[test]
fn give_exp_and_sp_needs_both_amounts() {
    let (mut world, mut rx) = world();
    let (exp0, sp0) = (player(&world).exp, player(&world).sp);

    apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &instant(vec![SkillEffect::GiveExpAndSp { xp: 100, sp: 0 }]),
    );
    assert_eq!((player(&world).exp, player(&world).sp), (exp0, sp0));
    assert!(!has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_ACQUIRED_S1_XP_BONUS_S2_AND_S3_SP_BONUS_S4
    ));

    apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &instant(vec![SkillEffect::GiveExpAndSp { xp: 100, sp: 30 }]),
    );
    assert_eq!(
        (player(&world).exp, player(&world).sp),
        (exp0 + 100, sp0 + 30)
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_ACQUIRED_S1_XP_BONUS_S2_AND_S3_SP_BONUS_S4
    ));
}

/// `GiveXp`: under the level the scroll pays `xp / 100 · percentage`.
#[test]
fn give_xp_scales_below_the_level() {
    let (mut world, _rx) = world();
    let exp0 = player(&world).exp;
    let scroll = |lvl: i32| {
        instant(vec![SkillEffect::GiveXp {
            xp: 1000,
            level: lvl,
            percentage: 10.0,
        }])
    };
    let level = player(&world).level;
    apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll(level));
    assert_eq!(
        player(&world).exp,
        exp0 + 1000,
        "at the level: the full 1000"
    );
    let level = player(&world).level;
    apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll(level + 1));
    assert_eq!(player(&world).exp, exp0 + 1100, "below it: 1000 / 100 · 10");
}

/// `PkCount`: floored at 0; a clean record stays clean.
#[test]
fn pk_count_moves_only_a_pker() {
    let (mut world, _rx) = world();
    let scroll = |amount| instant(vec![SkillEffect::PkCount { amount }]);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll(5));
    assert_eq!(player(&world).pk_kills, 0, "no PKs, nothing moves");

    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .pk_kills = 3;
    apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll(-1));
    assert_eq!(player(&world).pk_kills, 2);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll(-10));
    assert_eq!(player(&world).pk_kills, 0, "floored at 0");
}

/// `GiveClanReputation`: the effector's clan gains it and its online members
/// hear `CLAN_REPUTATION_POINTS_S1`; clanless, nothing.
#[test]
fn give_clan_reputation_pays_the_clan() {
    let (mut world, mut rx) = world();
    let skill = instant(vec![SkillEffect::GiveClanReputation { reputation: 150 }]);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert!(!has_sm(&drain(&mut rx), sm_ids::CLAN_REPUTATION_POINTS_S1));

    world.clans.insert(
        77,
        Clan {
            members: vec![clan_member(PLAYER, "Rewarded")],
            ..test_clan(77, PLAYER)
        },
    );
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .clan_id = 77;
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert_eq!(world.clans[&77].reputation_score, 150);
    assert!(has_sm(&drain(&mut rx), sm_ids::CLAN_REPUTATION_POINTS_S1));
}

/// `ResetInstanceEntry`: each listed penalty goes, each with its line.
#[test]
fn reset_instance_entry_clears_the_penalties() {
    let (mut world, mut rx) = world();
    let far = commons::util::now_millis() + 3_600_000;
    world.instances.set_reenter_penalty(PLAYER, 208, far);
    world.instances.set_reenter_penalty(PLAYER, 300, far);
    let skill = instant(vec![SkillEffect::ResetInstanceEntry {
        instance_ids: vec![208, 209],
    }]);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert_eq!(world.instances.reenter_penalties(PLAYER), vec![(300, far)]);
    let lines = drain(&mut rx)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE && sm_id(p) == sm_ids::S1_TEXT)
        .count();
    assert_eq!(lines, 2, "one line per listed id");
}

/// `SayhaGraceSupport` (called directly, so the forced roll is its own):
/// the roll picks the hours; a running support is not
/// extended; a miss sets nothing.
#[test]
fn sayha_grace_support_rolls_its_hours() {
    use crate::model::components::player::{PlayerVariables, SAYHA_GRACE_SUPPORT_ENDTIME};
    let (mut world, mut rx) = world();
    use crate::game_loop::skills::effects::sayha_grace_support;
    let end = |world: &World| {
        world
            .objects
            .get_component::<PlayerVariables>(&PLAYER)
            .unwrap()
            .get_long(SAYHA_GRACE_SUPPORT_ENDTIME, 0)
    };

    world.force_roll(20_000); // 2.0 — past 1.1
    sayha_grace_support(&mut world, PLAYER);
    assert_eq!(end(&world), 0);

    let before = commons::util::now_millis();
    world.force_roll(5_000); // 0.5 → 2 h
    sayha_grace_support(&mut world, PLAYER);
    let two_hours = end(&world) - before;
    assert!((7_200_000..7_210_000).contains(&two_hours), "{two_hours}");
    assert!(
        drain(&mut rx).iter().any(|p| is_ex(p, 0x24E)),
        "ExUserBoostStat"
    );

    world.force_roll(500); // 0.05 → 4 h, but one is running
    sayha_grace_support(&mut world, PLAYER);
    assert_eq!(end(&world) - before, two_hours);
}

/// `VitalityPointUp`: the pool grows without the gain rate, and the item
/// refresh is armed for 1 s on.
#[test]
fn vitality_point_up_fills_the_pool() {
    let (mut world, _rx) = world();
    world.cfg.character.enable_vitality = true;
    world.cfg.rates.rate_vitality_gain = 5.0;
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .vitality_points = 1000;
    apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &instant(vec![SkillEffect::VitalityPointUp { value: 500 }]),
    );
    assert_eq!(player(&world).vitality_points, 1500, "no rate applied");
    advance_ticks(&mut world, 10);
}
