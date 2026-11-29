//! E13.1a — the stat effects the coverage census found unported, their
//! readers, and the `ADDITIONAL_POTION_*` heal bonuses a potion or elixir
//! carries into its skill.

use super::*;
use crate::game_loop::skills::effects::apply_skill_effects;
use crate::model::components::stats::{CombatStats, PlayerVitals};
use crate::model::skill::effects::SkillEffect;
use crate::model::stats::Stat;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 2301;
const MOB: i32 = 0x4000_0310;
const CID: u32 = 1;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    drain(&mut rx);
    (world, rx)
}

fn set_vitals(world: &mut World, hp: f64, mp: f64) {
    let v = world.objects.get_component_mut::<Vitals>(&PLAYER).unwrap();
    v.max_hp = 2000;
    v.cur_hp = hp;
    v.max_mp = 2000;
    v.cur_mp = mp;
}

fn cur_hp(world: &World) -> f64 {
    world
        .objects
        .get_component::<Vitals>(&PLAYER)
        .unwrap()
        .cur_hp
}

fn cur_mp(world: &World) -> f64 {
    world
        .objects
        .get_component::<Vitals>(&PLAYER)
        .unwrap()
        .cur_mp
}

fn instant(id: i32, effects: Vec<SkillEffect>) -> Skill {
    Skill {
        id,
        level: 1,
        target_type: crate::model::skill::target::TargetType::Self_,
        effects,
        ..Default::default()
    }
}

/// Every name the census counted here now parses onto its stat, at the
/// datapack's own carrier.
#[test]
fn census_stat_effects_parse_onto_their_stats() {
    let skills = dist::skills();
    for (name, id, stat) in [
        (
            "AddMaxPhysicalCriticalRate",
            50639,
            Stat::AddMaxPhysicalCriticalRate,
        ),
        ("AdditionalPotionMp", 62211, Stat::AdditionalPotionMp),
        ("AdditionalPotionCp", 47543, Stat::AdditionalPotionCp),
        ("BonusDropRate", 55024, Stat::BonusDropRate),
        ("BonusDropAdena", 40495, Stat::BonusDropAdena),
        ("BonusDropRateLCoin", 51416, Stat::BonusDropRateLcoin),
        ("FishingExpSpBonus", 51157, Stat::FishingExpSpBonus),
        ("ImmobileDamageBonus", 55737, Stat::ImmobileDamageBonus),
        ("ImmobileDamageResist", 55743, Stat::ImmobileDamageResist),
        ("RearDamage", 47342, Stat::RearDamageRate),
        ("RealDamageResist", 83109, Stat::RealDamageResist),
        ("ElixirUsageLimit", 45471, Stat::ElixirUsageLimit),
        ("FeedModify", 50461, Stat::FeedModify),
        ("IgnoreReduceDamage", 50568, Stat::IgnoreReduceDamage),
        ("LimitMp", 45196, Stat::MaxRecoverableMp),
        ("WorldChatPoints", 55025, Stat::WorldChatPoints),
    ] {
        let carried = (1..=30).filter_map(|lvl| skills.get(id, lvl)).any(|s| {
            s.stat_modifier_effects().iter().any(|m| m.stat == stat)
                || s.effects
                    .iter()
                    .any(|e| matches!(e, SkillEffect::StatModifier(m) if m.stat == stat))
        });
        assert!(carried, "{name} on skill {id} maps onto {stat:?}");
    }
}

/// `Hp`: the `ADDITIONAL_POTION_HP` bonus joins only a potion or elixir's
/// skill, and the recipient is told what it got.
#[test]
fn the_potion_hp_bonus_needs_a_potion() {
    let (mut world, mut rx) = world();
    set_vitals(&mut world, 100.0, 100.0);
    set_add_modifier(&mut world, PLAYER, Stat::AdditionalPotionHp, 50.0);
    let skill = instant(
        9601,
        vec![SkillEffect::Hp {
            amount: 100.0,
            percent: false,
        }],
    );

    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert_eq!(cur_hp(&world), 200.0, "no item, no bonus");
    let out = drain(&mut rx);
    assert!(
        has_sm(&out, sm_ids::S1_HP_HAS_BEEN_RESTORED),
        "`Hp` reports the recovery"
    );

    world.skill_item_potion = true;
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    world.skill_item_potion = false;
    assert_eq!(cur_hp(&world), 350.0, "100 + ADDITIONAL_POTION_HP 50");
}

/// `ManaHeal` from a potion: `× (ADDITIONAL_POTION_MP_PER / 100 + 1)`, then
/// `+ ADDITIONAL_POTION_MP`.
#[test]
fn mana_heal_takes_the_per_then_the_flat_potion_bonus() {
    let (mut world, _rx) = world();
    set_vitals(&mut world, 100.0, 100.0);
    set_add_modifier(&mut world, PLAYER, Stat::AdditionalPotionMpPer, 100.0);
    set_add_modifier(&mut world, PLAYER, Stat::AdditionalPotionMp, 10.0);
    let skill = instant(9602, vec![SkillEffect::ManaHeal { power: 100.0 }]);
    world.skill_item_potion = true;
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    world.skill_item_potion = false;
    assert_eq!(cur_mp(&world), 100.0 + 100.0 * 2.0 + 10.0);
}

/// `Cp` from a potion adds `ADDITIONAL_POTION_CP`.
#[test]
fn the_potion_cp_bonus() {
    let (mut world, _rx) = world();
    {
        let pv = world
            .objects
            .get_component_mut::<PlayerVitals>(&PLAYER)
            .unwrap();
        pv.max_cp = 2000;
        pv.cur_cp = 0.0;
    }
    set_add_modifier(&mut world, PLAYER, Stat::AdditionalPotionCp, 30.0);
    let skill = instant(
        9603,
        vec![SkillEffect::Cp {
            amount: 100.0,
            percent: false,
        }],
    );
    world.skill_item_potion = true;
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    world.skill_item_potion = false;
    let cp = world
        .objects
        .get_component::<PlayerVitals>(&PLAYER)
        .unwrap()
        .cur_cp;
    assert_eq!(cp, 130.0);
}

/// The whole item path: a `POTION` item's skill carries the bonus, the same
/// skill from an item of another type does not.
#[test]
fn drinking_a_potion_item_carries_the_bonus() {
    use crate::data::item_data::kinds::{ActionType, EtcItemType, ItemHandler, ItemKind};
    use crate::data::item_data::template::ItemTemplate;
    let (mut world, _rx) = world();
    world.data.skill_data.insert_for_test(instant(
        9604,
        vec![SkillEffect::Hp {
            amount: 100.0,
            percent: false,
        }],
    ));
    for (item_id, etc) in [(9960, EtcItemType::Potion), (9961, EtcItemType::Other)] {
        world.data.item_data.insert_for_test(ItemTemplate {
            item_id,
            name: format!("Test {item_id}"),
            kind: ItemKind::Etc,
            is_stackable: true,
            immediate_effect: true,
            default_action: ActionType::SkillReduce,
            handler: ItemHandler::ItemSkills,
            item_skills: vec![(9604, 1)],
            typed_skills: Vec::new(),
            equip_reuse_delay_ms: 0,
            reuse_delay: 0,
            shared_reuse_group: 0,
            etc_item_type: etc,
            ..Default::default()
        });
    }
    give_item(&mut world, PLAYER, 9101, 9960, 1);
    give_item(&mut world, PLAYER, 9102, 9961, 1);
    set_add_modifier(&mut world, PLAYER, Stat::AdditionalPotionHp, 50.0);

    set_vitals(&mut world, 100.0, 100.0);
    items::handle_use_item(&mut world, CID, &use_item_body(9101));
    assert_eq!(cur_hp(&world), 250.0, "a potion adds the bonus");
    assert!(
        !world.skill_item_potion,
        "the flag is cleared after the apply"
    );

    set_vitals(&mut world, 100.0, 100.0);
    items::handle_use_item(&mut world, CID, &use_item_body(9102));
    assert_eq!(cur_hp(&world), 200.0, "another item type does not");
}

/// `HealOverTime` from a potion: the regeneration bar on landing, and each
/// tick raised by `ADDITIONAL_POTION_HP / ticks`.
#[test]
fn a_potion_regeneration_shows_its_bar_and_ticks_the_bonus() {
    let (mut world, mut rx) = world();
    set_vitals(&mut world, 100.0, 100.0);
    // The bonus has to ride a buff: landing the regeneration recomputes the
    // player's modifiers from their buffs.
    let pump = Skill {
        id: 9609,
        level: 1,
        target_type: crate::model::skill::target::TargetType::Self_,
        is_continuous: true,
        abnormal_time: 600,
        abnormal_level: 1,
        abnormal_type: "POTION_PUMP".into(),
        effects: vec![SkillEffect::StatModifier(
            crate::model::skill::effects::StatModifierEffect {
                stat: Stat::AdditionalPotionHp,
                mode: crate::model::stats::StatModifierType::Diff,
                amount: 50.0,
                ..test_stat_modifier_effect()
            },
        )],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(pump.clone());
    apply_skill_effects(&mut world, PLAYER, PLAYER, &pump);
    drain(&mut rx);
    let hot = Skill {
        id: 9605,
        level: 1,
        target_type: crate::model::skill::target::TargetType::Self_,
        is_continuous: true,
        abnormal_time: 20,
        abnormal_level: 1,
        abnormal_type: "HP_RECOVER".into(),
        effects: vec![SkillEffect::HealOverTime {
            power: 10.0,
            ticks: 5,
        }],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(hot.clone());
    world.skill_item_potion = true;
    apply_skill_effects(&mut world, PLAYER, PLAYER, &hot);
    world.skill_item_potion = false;

    let bar = find_ex_opcode(&mut rx, server_packets::opcodes::EX_REGEN_MAX)
        .expect("ExRegenMax on landing");
    // id byte + ex id, then 1, time, interval, amount per tick.
    let body = &bar[3..];
    let int = |i: usize| i32::from_le_bytes(body[i..i + 4].try_into().unwrap());
    assert_eq!((int(0), int(4), int(8)), (1, 20, 5));
    let per_tick = f64::from_le_bytes(body[12..20].try_into().unwrap());
    assert_eq!(per_tick, 10.0 + 50.0 / 5.0);
    assert!(
        world
            .objects
            .get_component::<crate::model::components::skills::Buffs>(&PLAYER)
            .unwrap()
            .0
            .iter()
            .any(|b| b.skill_id == 9605 && b.item_potion),
        "the buff remembers it came from a potion"
    );

    // The landings recomputed the pools from the template; reopen headroom.
    set_vitals(&mut world, 100.0, 100.0);
    let before = cur_hp(&world);
    advance_ticks(&mut world, 40);
    let healed = cur_hp(&world) - before;
    let ratio_ms = world.cfg.character.effect_tick_ratio_ms;
    let one_tick = (10.0 + 50.0 / 5.0) * (5.0 * ratio_ms as f64) / 1000.0;
    assert!(
        healed > 0.0 && (healed / one_tick).fract().abs() < 1e-9,
        "whole ticks of the raised power: {healed} vs {one_tick} per tick"
    );
}

/// `HealPercent` now honours `HEAL_EFFECT` (above 1 only) and the
/// recoverable-HP cap.
#[test]
fn heal_percent_reads_heal_effect_and_the_recoverable_cap() {
    let (mut world, _rx) = world();
    set_vitals(&mut world, 100.0, 100.0);
    let skill = instant(9606, vec![SkillEffect::HealPercent { power: 10.0 }]);
    set_mul_modifier(&mut world, PLAYER, Stat::HealEffect, 1.5);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert_eq!(cur_hp(&world), 100.0 + 200.0 * 1.5);

    set_vitals(&mut world, 100.0, 100.0);
    set_mul_modifier(&mut world, PLAYER, Stat::HealEffect, 0.5);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert_eq!(cur_hp(&world), 300.0, "a HEAL_EFFECT under 1 is ignored");

    set_vitals(&mut world, 900.0, 100.0);
    set_mul_modifier(&mut world, PLAYER, Stat::MaxRecoverableHp, 0.5);
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert_eq!(cur_hp(&world), 1000.0, "capped at the recoverable half");
}

/// `LimitMp`: an MP restore stops at `MAX_RECOVERABLE_MP`.
#[test]
fn limit_mp_caps_an_mp_restore() {
    let (mut world, _rx) = world();
    set_vitals(&mut world, 100.0, 900.0);
    set_mul_modifier(&mut world, PLAYER, Stat::MaxRecoverableMp, 0.5);
    let skill = instant(
        9607,
        vec![SkillEffect::MpRestore {
            amount: 500.0,
            percent: false,
        }],
    );
    apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert_eq!(cur_mp(&world), 1000.0);
}

/// `getWorldChatPoints`: `(WorldChatPointsPerDay + add) × mul`.
#[test]
fn world_chat_points_take_the_stat() {
    use crate::game_loop::social::chat::world_chat_points;
    let (mut world, _rx) = world();
    world.cfg.general.world_chat_points_per_day = 10;
    assert_eq!(world_chat_points(&world, PLAYER), 10);
    set_add_modifier(&mut world, PLAYER, Stat::WorldChatPoints, 5.0);
    set_mul_modifier(&mut world, PLAYER, Stat::WorldChatPoints, 2.0);
    assert_eq!(world_chat_points(&world, PLAYER), 30);
}

/// `PCriticalRateFinalizer`: a playable's cap is `MaxPCritRate +
/// ADD_MAX_PHYSICAL_CRITICAL_RATE`.
#[test]
fn add_max_physical_critical_rate_raises_the_cap() {
    let (mut world, _rx) = world();
    set_add_modifier(&mut world, PLAYER, Stat::CriticalRate, 10_000.0);
    crate::game_loop::helpers::recalculate_player_stats(&mut world, PLAYER);
    let crit = |w: &World| {
        w.objects
            .get_component::<CombatStats>(&PLAYER)
            .unwrap()
            .crit_hit
    };
    let cap = world.data.combat_caps.max_p_crit_rate;
    assert_eq!(crit(&world), cap);
    set_add_modifier(&mut world, PLAYER, Stat::AddMaxPhysicalCriticalRate, 70.0);
    crate::game_loop::helpers::recalculate_player_stats(&mut world, PLAYER);
    assert_eq!(crit(&world), cap + 70.0);
}

/// `doAttack`'s opening multipliers: the immobile pair (resist floored at
/// 0.22) and the rear bonus, which a DoT skips.
#[test]
fn do_attack_reads_the_immobile_and_rear_multipliers() {
    use crate::game_loop::combat::do_attack_multipliers;
    use crate::model::components::space::Position;
    let (mut world, mut rx) = world();
    spawn_targeted_monster(&mut world, &mut rx, MOB, 50);
    // A fixture mob carries no modifier map until a buff lands on it.
    world.objects.add_components(
        &MOB,
        crate::model::components::stats::StatModifiers::default(),
    );
    // The mob faces +x (heading 0) with the player behind it at x = 0.
    world
        .objects
        .get_component_mut::<Position>(&MOB)
        .unwrap()
        .heading = 0;
    set_mul_modifier(&mut world, PLAYER, Stat::RearDamageRate, 2.0);
    assert_eq!(
        do_attack_multipliers(&world, PLAYER, MOB, 100.0, false),
        200.0
    );
    assert_eq!(
        do_attack_multipliers(&world, PLAYER, MOB, 100.0, true),
        100.0,
        "a DoT tick takes no rear bonus"
    );
    set_mul_modifier(&mut world, PLAYER, Stat::RearDamageRate, 1.0);

    set_mul_modifier(&mut world, PLAYER, Stat::ImmobileDamageBonus, 1.5);
    set_mul_modifier(&mut world, MOB, Stat::ImmobileDamageResist, 0.1);
    assert_eq!(
        do_attack_multipliers(&world, PLAYER, MOB, 100.0, false),
        100.0,
        "only against an immobilized target"
    );
    world
        .objects
        .add_components(&MOB, crate::model::components::combat::Immobilized);
    let dealt = do_attack_multipliers(&world, PLAYER, MOB, 100.0, false);
    assert!((dealt - 100.0 * 1.5 * 0.22).abs() < 1e-9, "{dealt}");
}

/// `Feed` on a pet: `normal × rate + FEED_MODIFY × (normal / 100)`, the last
/// an integer quotient.
#[test]
fn feed_modify_feeds_per_whole_hundred() {
    use crate::model::components::summons::PetOf;
    let (mut world, _rx) = world();
    const PET: i32 = 0x4000_0311;
    world.objects.spawn(
        PET,
        (PetOf {
            collar_object_id: 1,
            fed: 0,
            max_fed: 10_000,
            level: 1,
            exp: 0,
            sp: 0,
            exp_before_death: 0,
        },),
    );
    world.objects.add_components(
        &PET,
        crate::model::components::stats::StatModifiers::default(),
    );
    set_add_modifier(&mut world, PET, Stat::FeedModify, 40.0);
    world.cfg.rates.pet_food_rate = 1;
    crate::game_loop::servitor::apply_feed(&mut world, PET, 250);
    let fed = world.objects.get_component::<PetOf>(&PET).unwrap().fed;
    assert_eq!(fed, 250 + 40 * 2);
}

/// `handlers/items/Elixir`: level 76 and `5 + ELIXIR_USAGE_LIMIT` elixirs.
#[test]
fn the_elixir_handler_counts_and_caps() {
    use crate::data::item_data::kinds::{ActionType, EtcItemType, ItemHandler, ItemKind};
    use crate::data::item_data::template::ItemTemplate;
    use crate::model::components::player::{ELIXIRS_AVAILABLE, PlayerVariables};
    let (mut world, mut rx) = world();
    world.data.skill_data.insert_for_test(instant(
        9608,
        vec![SkillEffect::Hp {
            amount: 1.0,
            percent: false,
        }],
    ));
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id: 9962,
        name: "Test Elixir".into(),
        kind: ItemKind::Etc,
        is_stackable: true,
        immediate_effect: true,
        default_action: ActionType::SkillReduce,
        handler: ItemHandler::Elixir,
        item_skills: vec![(9608, 1)],
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        etc_item_type: EtcItemType::Elixir,
        ..Default::default()
    });
    give_item(&mut world, PLAYER, 9103, 9962, 10);
    world
        .objects
        .add_components(&PLAYER, PlayerVariables::default());
    let elixirs = |w: &World| {
        w.objects
            .get_component::<PlayerVariables>(&PLAYER)
            .unwrap()
            .get_int(ELIXIRS_AVAILABLE, 0)
    };

    items::handle_use_item(&mut world, CID, &use_item_body(9103));
    assert!(has_sm(&drain(&mut rx), sm_ids::THE_ELIXIR_IS_UNAVAILABLE));
    assert_eq!(elixirs(&world), 0, "under level 76");

    set_level(&mut world, PLAYER, 76);
    drain(&mut rx);
    items::handle_use_item(&mut world, CID, &use_item_body(9103));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::DUE_TO_THE_ELIXIR_S_EFFECT_YOUR_STATS_S1
    ));
    assert_eq!(elixirs(&world), 1);

    world
        .objects
        .get_component_mut::<PlayerVariables>(&PLAYER)
        .unwrap()
        .set_int(ELIXIRS_AVAILABLE, 5);
    items::handle_use_item(&mut world, CID, &use_item_body(9103));
    assert_eq!(elixirs(&world), 5, "five is the cap");

    set_add_modifier(&mut world, PLAYER, Stat::ElixirUsageLimit, 1.0);
    items::handle_use_item(&mut world, CID, &use_item_body(9103));
    assert_eq!(elixirs(&world), 6, "ELIXIR_USAGE_LIMIT raises it");
}

/// `ExSetStatusBonus`/`ExResetStatusBonus` and the stat-increase skills.
#[test]
fn status_bonus_points_move_base_stats_and_stat_skills() {
    use crate::game_loop::character::status_bonus;
    use crate::model::components::player::{ELIXIRS_AVAILABLE, PlayerVariables};
    use crate::model::components::skills::OptionSkills;
    use crate::model::components::stats::BaseStats;
    use crate::model::skill::target::OperateType;
    let (mut world, mut rx) = world();
    for level in 1..=3 {
        world.data.skill_data.insert_for_test(Skill {
            id: 45191,
            level,
            operate_type: OperateType::Passive,
            ..Default::default()
        });
    }
    world
        .objects
        .add_components(&PLAYER, PlayerVariables::default());
    let body = |str_: i16| {
        let mut w = PacketWriter::new();
        for v in [0, 0, str_, 0, 0, 0, 0, 0] {
            w.write_i16(v);
        }
        w.into_bytes()
    };
    let str_of = |w: &World| w.objects.get_component::<BaseStats>(&PLAYER).unwrap().str_;
    let skill = |w: &World| {
        w.objects
            .get_component::<OptionSkills>(&PLAYER)
            .and_then(|o| o.0.get(&45191).copied())
    };
    let base = str_of(&world);

    status_bonus::handle_set_status_bonus(&mut world, CID, &body(1));
    assert_eq!(str_of(&world), base, "under level 76 there are no points");

    set_level(&mut world, PLAYER, 76);
    status_bonus::handle_set_status_bonus(&mut world, CID, &body(2));
    assert_eq!(str_of(&world), base, "one point at 76");
    status_bonus::handle_set_status_bonus(&mut world, CID, &body(1));
    assert_eq!(str_of(&world), base + 1);
    status_bonus::handle_set_status_bonus(&mut world, CID, &body(1));
    assert_eq!(
        str_of(&world),
        base + 2,
        "STAT_POINTS is never written, so the allowance comes back"
    );

    world
        .objects
        .get_component_mut::<PlayerVariables>(&PLAYER)
        .unwrap()
        .set_int(ELIXIRS_AVAILABLE, 100);
    let to_sixty = (60 - str_of(&world)) as i16;
    status_bonus::handle_set_status_bonus(&mut world, CID, &body(to_sixty));
    assert_eq!(str_of(&world), 60);
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(1000));
    assert_eq!(skill(&world), Some(1), "STR 60 is the first tier");
    status_bonus::handle_set_status_bonus(&mut world, CID, &body(30));
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(1000));
    assert_eq!(skill(&world), Some(3), "STR 90 is the third");

    drain(&mut rx);
    status_bonus::handle_reset_status_bonus(&mut world, CID);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION
    ));
    give_item(
        &mut world,
        PLAYER,
        9201,
        crate::data::item_data::ADENA_ID,
        10_000_000,
    );
    give_item(
        &mut world,
        PLAYER,
        9202,
        crate::data::item_data::LCOIN_ID,
        700,
    );
    status_bonus::handle_reset_status_bonus(&mut world, CID);
    assert_eq!(str_of(&world), base);
    assert_eq!(
        crate::game_loop::character::inventory::count_of(
            &world,
            PLAYER,
            crate::data::item_data::LCOIN_ID
        ),
        0,
        "over 25 points costs 700 L-Coin"
    );
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(1000));
    assert_eq!(skill(&world), None);
}
