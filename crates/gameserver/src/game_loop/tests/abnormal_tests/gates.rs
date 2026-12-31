use super::super::stealth_tests::register_watcher;
use super::*;

#[test]
fn debuff_block_refuses_incoming_debuffs() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);

    land(&mut world, CASTER, VICTIM, STUN_ID);
    assert!(abnormal::is_blocked_from_actions(&world, VICTIM));
    effects::handle_buff_expire(&mut world, VICTIM, STUN_ID);

    land(&mut world, CASTER, VICTIM, DBLOCK_ID);
    land(&mut world, CASTER, VICTIM, STUN_ID);
    assert!(
        !abnormal::is_blocked_from_actions(&world, VICTIM),
        "a debuff-blocked target refuses the stun entirely"
    );

    let buff = skill_by_id(&world, 1068, 1).expect("might");
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &buff);
    assert!(
        has_buff(&world, VICTIM, 1068),
        "debuff block does not stop buffs"
    );
}

#[test]
fn an_invulnerable_target_is_debuff_blocked() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);
    world.objects.add_components(
        &VICTIM,
        data::model::components::player::AdminFlags {
            invul: true,
            ..Default::default()
        },
    );
    assert!(abnormal::is_debuff_blocked(&world, VICTIM));
    land(&mut world, CASTER, VICTIM, STUN_ID);
    assert!(!abnormal::is_blocked_from_actions(&world, VICTIM));
}

#[test]
fn control_block_refuses_item_use() {
    use data::item_data::SLOT_R_HAND;
    use data::item_data::kinds::ItemKind;
    let (mut world, _db, _l) = cc2_world();
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world
        .data
        .item_data
        .insert_for_test(gear(7701, ItemKind::Weapon, SLOT_R_HAND));
    let sword = 50_001;
    give_item(&mut world, CASTER, sword, 7701, 1);
    land(&mut world, CASTER, CASTER, CBLOCK_ID);
    drain(&mut out);

    items::handle_use_item(&mut world, CID, &use_item_body(sword));
    let worn = world.bag(CASTER).paperdoll_slot_of(sword);
    assert!(worn.is_none(), "item use is refused while control-blocked");
    assert!(drain(&mut out).is_empty(), "Java answers with nothing");
}

#[test]
fn control_block_refuses_a_move_click() {
    let (mut world, _db, _l) = cc2_world();
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    land(&mut world, CASTER, CASTER, CBLOCK_ID);
    drain(&mut out);

    handle_move_to_location(&mut world, CID, &move_body((500, 0, 0), (0, 0, 0), 1));

    assert!(
        !world
            .objects
            .has_component::<data::model::components::space::Movement>(&CASTER)
            && !world
                .objects
                .has_component::<data::model::components::space::PathWait>(&CASTER),
        "no walk starts while control-blocked"
    );
    assert!(
        drain(&mut out)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "the click is answered with ActionFailed"
    );
}

const BUFFBLOCK_ID: i32 = 9321;

const PACIFY_ID: i32 = 9322;

#[test]
fn buff_block_refuses_buffs_and_lets_debuffs_through() {
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(cc_skill(
        BUFFBLOCK_ID,
        SkillEffect::BuffBlock,
        "BUFF_BLOCK",
    ));
    let mut good = cc_skill(9324, SkillEffect::SilentMove, "SILENT_MOVE");
    good.effect_point = 100;
    good.is_debuff = false;
    world.data.skill_data.insert_for_test(good);

    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    land(&mut world, CASTER, CASTER, BUFFBLOCK_ID);
    assert!(abnormal::is_buff_blocked(&world, CASTER), "the flag is up");

    land(&mut world, CASTER, CASTER, 9324);
    assert!(
        !has_buff(&world, CASTER, 9324),
        "a buff cannot land on a buff-blocked target — not even their own"
    );

    land(&mut world, CASTER, CASTER, ROOT_ID);
    assert!(
        has_buff(&world, CASTER, ROOT_ID),
        "a debuff still lands — `!skill.isBad()` is the gate, not `isDebuff()`"
    );
}

#[test]
fn the_passive_flag_pacifies_an_aggressive_monster() {
    const WATCHER: i32 = 45_000;
    let (mut world, _db, _l) = combat_test_world();
    world
        .data
        .skill_data
        .insert_for_test(cc_skill(PACIFY_ID, SkillEffect::Passive, "PASSIVE"));
    register_watcher(&mut world, WATCHER, "Monster");
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, WATCHER, "Monster", 20, 100, 0, 0);
    ai_intention_test(&mut world, NPC_OID, NpcIntention::Active);

    land_skill_on_target(&mut world, PACIFY_ID, NPC_OID);
    world
        .objects
        .get_component_mut::<NpcAi>(&NPC_OID)
        .unwrap()
        .global_aggro = 0;
    advance_world(&mut world, 60);
    assert!(has_buff(&world, NPC_OID, PACIFY_ID), "still up");
    assert_eq!(hate_on(&world, NPC_OID, CASTER), 0.0, "pacified");

    effects::handle_buff_expire(&mut world, NPC_OID, PACIFY_ID);
    advance_world(&mut world, 20);
    assert!(
        hate_on(&world, NPC_OID, CASTER) > 0.0,
        "and aggressive again when it drops"
    );
}

#[test]
fn the_shield_angle_flag_lets_a_shield_block_from_behind() {
    use data::item_data::{SLOT_L_HAND, kinds::ItemKind, template::ItemStats};
    use data::model::formulas::physical::{SHIELD_NONE, SHIELD_SUCCEED};
    const SHIELD: i32 = 7700;
    let (mut world, _db, _l) = cc2_world();
    world.id_pool = 0x3000_0000..0x3000_0100;
    world.data.skill_data.insert_for_test(cc_skill(
        9327,
        SkillEffect::PhysicalShieldAngleAll,
        "SHIELD_ANGLE",
    ));
    world
        .data
        .item_data
        .insert_for_test(gear(SHIELD, ItemKind::Armor, SLOT_L_HAND));
    world.data.item_data.set_item_stats_for_test(
        SHIELD,
        ItemStats {
            shield_def: Some(128),
            shield_rate: Some(100),
            ..Default::default()
        },
    );
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _behind = ingame_caster(&mut world, VICTIM_CID, VICTIM, -50, 0);
    grant_and_equip(&mut world, CASTER, CID, SHIELD);
    world
        .objects
        .get_component_mut::<Position>(&CASTER)
        .unwrap()
        .heading = 0;

    // Two zeros: the block roll, then the perfect-block roll, which 0 fails;
    // outside the arc neither is drawn.
    let attacked = |world: &mut World| {
        world.clear_forced_rolls();
        world.force_rolls([0, 0]);
        let shield = combat::roll_shield_use(world, VICTIM, CASTER);
        (shield, world.forced_rolls_len())
    };
    assert_eq!(
        attacked(&mut world),
        (SHIELD_NONE, 2),
        "from behind, no block"
    );
    world.clear_forced_rolls();
    land(&mut world, CASTER, CASTER, 9327);
    assert_eq!(
        attacked(&mut world),
        (SHIELD_SUCCEED, 0),
        "blocked from behind"
    );
}

#[test]
fn enlarge_abnormal_slot_raises_the_buff_cap_and_gives_it_back() {
    use data::model::stats::{Stat, StatModifierType};
    let (mut world, _db, _l) = cc2_world();
    world.data.combat_caps.max_buff_count = 2;
    world.data.combat_caps.max_dance_count = 1;
    let mut boost = cc_skill(9361, SkillEffect::Root, "SLOT_BOOST");
    boost.effects = vec![SkillEffect::StatModifier(stat_modifier(
        Stat::MaxBuffSlots,
        StatModifierType::Diff,
        2.0,
    ))];
    boost.effect_point = 100;
    boost.is_debuff = false;
    world.data.skill_data.insert_for_test(boost);
    for id in 9371..9377 {
        let mut b = cc_skill(id, SkillEffect::Root, &format!("B{id}"));
        b.effect_point = 100;
        b.is_debuff = false;
        if id >= 9375 {
            b.magic_type = 3;
        }
        world.data.skill_data.insert_for_test(b);
    }
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    let buff_count = |world: &World| {
        world
            .objects
            .get_component::<Buffs>(&CASTER)
            .map_or(0, |b| {
                b.0.iter()
                    .filter(|b| b.slot == model::skill::BuffSlot::Buff)
                    .count()
            })
    };

    let land_three = |world: &mut World| {
        for id in 9371..9374 {
            land(world, CASTER, CASTER, id);
        }
    };

    land_three(&mut world);
    assert_eq!(buff_count(&world), 2, "the base cap of 2 holds");

    land(&mut world, CASTER, CASTER, 9361);
    land_three(&mut world);
    assert_eq!(
        buff_count(&world),
        4,
        "Divine Inspiration's slots are real, not cosmetic"
    );

    land(&mut world, CASTER, CASTER, 9375);
    land(&mut world, CASTER, CASTER, 9376);
    assert!(
        !has_buff(&world, CASTER, 9375) && has_buff(&world, CASTER, 9376),
        "still one dance at a time"
    );
    assert_eq!(buff_count(&world), 4, "and it takes no buff's slot");

    effects::handle_buff_expire(&mut world, CASTER, 9361);
    land(&mut world, CASTER, CASTER, 9374);
    assert_eq!(buff_count(&world), 2, "given back");
    assert!(has_buff(&world, CASTER, 9374));
}

#[test]
fn dispel_by_slot_myself_spares_irreplacable_buffs() {
    let (mut world, _db, _l) = cc2_world();
    let mut stance = cc_skill(9381, SkillEffect::Root, "MAGICAL_STANCE");
    stance.effect_point = 100;
    stance.is_debuff = false;
    world.data.skill_data.insert_for_test(stance);

    let mut protected = cc_skill(9382, SkillEffect::Root, "MAGICAL_STANCE");
    protected.effect_point = 100;
    protected.is_debuff = false;
    protected.stay_after_death = true;
    world.data.skill_data.insert_for_test(protected);

    let mut dispeller = cc_skill(
        9383,
        SkillEffect::DispelBySlotMyself {
            dispel: vec!["MAGICAL_STANCE".into()],
        },
        "NONE",
    );
    dispeller.effect_point = 100;
    dispeller.is_debuff = false;
    world.data.skill_data.insert_for_test(dispeller);

    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    land(&mut world, CASTER, CASTER, 9381);
    land(&mut world, CASTER, CASTER, 9382);
    land(&mut world, CASTER, CASTER, 9383);

    let has = |world: &World, id: i32| has_buff(world, CASTER, id);
    assert!(!has(&world, 9381), "the ordinary MAGICAL_STANCE buff goes");
    assert!(
        has(&world, 9382),
        "…but an irreplacable one of the same type stays"
    );
}

#[test]
fn an_abnormal_shield_spends_one_block_per_debuff() {
    use data::model::components::combat::AbnormalShieldBlocks;
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(cc_skill(
        9340,
        SkillEffect::AbnormalShield { times: 1 },
        "ABNORMAL_SHIELD_TEST",
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);

    land(&mut world, CASTER, VICTIM, 9340);
    assert_eq!(
        world
            .objects
            .get_component::<AbnormalShieldBlocks>(&VICTIM)
            .map(|b| b.0),
        Some(1)
    );
    land(&mut world, CASTER, VICTIM, STUN_ID);
    assert!(
        !has_buff(&world, VICTIM, STUN_ID),
        "the shield resists the first debuff"
    );
    land(&mut world, CASTER, VICTIM, STUN_ID);
    assert!(has_buff(&world, VICTIM, STUN_ID), "and the second lands");

    effects::handle_buff_expire(&mut world, VICTIM, 9340);
    assert!(!world.objects.has_component::<AbnormalShieldBlocks>(&VICTIM));
}

#[test]
fn trigger_and_debuff_pools_are_capped_and_a_healing_potion_is_not() {
    let (mut world, _db, _l) = cc2_world();
    world.data.combat_caps.max_buff_count = 2;
    world.data.combat_caps.max_triggered_buff_count = 2;
    for id in 9391..9394 {
        let mut b = cc_skill(id, SkillEffect::Root, &format!("T{id}"));
        b.effect_point = 100;
        b.is_debuff = false;
        b.is_triggered_skill = true;
        world.data.skill_data.insert_for_test(b);
    }
    for (id, abnormal) in [(9394, "B9394"), (9395, "B9395"), (9396, "HP_RECOVER")] {
        let mut b = cc_skill(id, SkillEffect::Root, abnormal);
        b.effect_point = 100;
        b.is_debuff = false;
        world.data.skill_data.insert_for_test(b);
    }
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let held = |world: &World, ids: std::ops::Range<i32>| {
        ids.filter(|&id| has_buff(world, CASTER, id)).count()
    };

    for id in 9391..9394 {
        land(&mut world, CASTER, CASTER, id);
    }
    assert_eq!(held(&world, 9391..9394), 2, "the triggered pool holds 2");
    assert!(!has_buff(&world, CASTER, 9391), "the oldest proc went");

    for id in 9394..9397 {
        land(&mut world, CASTER, CASTER, id);
    }
    assert_eq!(
        held(&world, 9394..9397),
        3,
        "the potion takes no buff slot, so both buffs stay"
    );
    assert_eq!(held(&world, 9391..9394), 2, "nor does it touch the procs");

    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);
    for id in 9500..9525 {
        world
            .data
            .skill_data
            .insert_for_test(cc_skill(id, SkillEffect::Root, &format!("D{id}")));
    }
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    for id in 9500..9525 {
        land(&mut world, CASTER, VICTIM, id);
    }
    let debuffs = (9500..9525)
        .filter(|&id| has_buff(&world, VICTIM, id))
        .count();
    assert_eq!(debuffs, 24, "at most 24 debuffs");
    assert!(!has_buff(&world, VICTIM, 9500), "the oldest debuff went");
}
