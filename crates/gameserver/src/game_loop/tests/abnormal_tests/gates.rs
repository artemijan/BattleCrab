//! The refusal flags: debuff, control and buff block, the passive flag, the
//! shield angle, irreplacable buffs, and the abnormal slot cap.

use super::*;

/// `DEBUFF_BLOCK` refuses incoming debuffs outright while leaving buffs alone.
#[test]
fn debuff_block_refuses_incoming_debuffs() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);

    // Baseline: the stun lands.
    land(&mut world, STUN_ID, VICTIM);
    assert!(abnormal::is_blocked_from_actions(&world, VICTIM));
    effects::handle_buff_expire(&mut world, VICTIM, STUN_ID);

    // Under debuff block it does not.
    land(&mut world, DBLOCK_ID, VICTIM);
    land(&mut world, STUN_ID, VICTIM);
    assert!(
        !abnormal::is_blocked_from_actions(&world, VICTIM),
        "a debuff-blocked target refuses the stun entirely"
    );

    // A *buff* still lands (1068 is the Might-like buff, not a debuff).
    let buff = skill_by_id(&world, 1068, 1).expect("might");
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &buff);
    assert!(
        has_buff(&world, VICTIM, 1068),
        "debuff block does not stop buffs"
    );
}

/// `isDebuffBlocked()` is `isInvul() || isAffected(DEBUFF_BLOCK)`: a GM in
/// `//invul` shrugs the stun off without any blocking buff.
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
    land(&mut world, STUN_ID, VICTIM);
    assert!(!abnormal::is_blocked_from_actions(&world, VICTIM));
}

/// `BLOCK_CONTROL` refuses item use (Java's `UseItem` gate), silently.
#[test]
fn control_block_refuses_item_use() {
    use super::skill_shield_tests::gear;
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
    land(&mut world, CBLOCK_ID, CASTER);
    drain(&mut out);

    items::handle_use_item(&mut world, CID, &use_item_body(sword));
    let worn = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&CASTER)
        .unwrap()
        .paperdoll_slot_of(sword);
    assert!(worn.is_none(), "item use is refused while control-blocked");
    assert!(drain(&mut out).is_empty(), "Java answers with nothing");
}

/// `BLOCK_CONTROL` refuses a move click too: `MoveToLocation`'s "Can't move
/// if character is confused" answers with a bare `ActionFailed` and no walk.
#[test]
fn control_block_refuses_a_move_click() {
    let (mut world, _db, _l) = cc2_world();
    let mut out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    land(&mut world, CBLOCK_ID, CASTER);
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

/// `BUFF_BLOCK` is the mirror of `DEBUFF_BLOCK`, and the asymmetry matters:
/// Java's `EffectList.add` refuses on `isBuffBlocked() && !skill.isBad()`, so a
/// **buff** is stopped and a **debuff** still lands. It also has **no
/// self-cast exemption**, unlike the debuff-block gate — Dance of Medusa stops
/// its victim buffing themselves, which is the whole point of it.
#[test]
fn buff_block_refuses_buffs_and_lets_debuffs_through() {
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(cc_skill(
        BUFFBLOCK_ID,
        SkillEffect::BuffBlock,
        "BUFF_BLOCK",
    ));
    // A plain good skill (effectPoint ≥ 0) to be refused, and a bad one to
    // prove debuffs are unaffected.
    let mut good = cc_skill(9324, SkillEffect::SilentMove, "SILENT_MOVE");
    good.effect_point = 100;
    good.is_debuff = false;
    world.data.skill_data.insert_for_test(good);

    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    land(&mut world, BUFFBLOCK_ID, CASTER);
    assert!(abnormal::is_buff_blocked(&world, CASTER), "the flag is up");

    land(&mut world, 9324, CASTER);
    assert!(
        !has_buff(&world, CASTER, 9324),
        "a buff cannot land on a buff-blocked target — not even their own"
    );

    // A debuff is explicitly *not* blocked by this flag.
    land(&mut world, ROOT_ID, CASTER);
    assert!(
        has_buff(&world, CASTER, ROOT_ID),
        "a debuff still lands — `!skill.isBad()` is the gate, not `isDebuff()`"
    );
}

/// `PASSIVE` — Java `Monster.isAggressive()` is
/// `getTemplate().isAggressive() && !isAffected(EffectFlag.PASSIVE)`, so a
/// pacified mob stops aggroing whatever its template says. Veil (106) and
/// Requiem (1049) are the learnable sources. The mob's own aggro scan runs
/// here: a player in its range is let be until the buff drops.
#[test]
fn the_passive_flag_pacifies_an_aggressive_monster() {
    const WATCHER: i32 = 45_000;
    let (mut world, _db, _l) = combat_test_world();
    world
        .data
        .skill_data
        .insert_for_test(cc_skill(PACIFY_ID, SkillEffect::Passive, "PASSIVE"));
    let mut t = data::npc_data::default_template(WATCHER);
    t.type_name = "Monster".into();
    t.level = 20;
    t.base_hp_max = 500.0;
    t.is_aggressive = true;
    t.aggro_range = 450;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, WATCHER, "Monster", 20, 100, 0, 0);
    ai_intention_test(&mut world, NPC_OID, NpcIntention::Active);

    // On itself: the caster of a debuff would be hated for it.
    land_skill_on_target(&mut world, PACIFY_ID, NPC_OID);
    // Past the calm of a struck monster, which would hold it back as well.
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

/// `PHYSICAL_SHIELD_ANGLE_ALL` (Aegis) widens Java's `degreeside` from 120° to
/// 360°, which in practice means the back-attack exemption in `calcShldUse`
/// simply stops applying — a shield can block a backstab. The real check runs
/// here, on a shield that always blocks, with the attacker behind its bearer.
#[test]
fn the_shield_angle_flag_lets_a_shield_block_from_behind() {
    use super::skill_shield_tests::gear;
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
    // Facing +x, away from the attacker.
    world
        .objects
        .get_component_mut::<Position>(&CASTER)
        .unwrap()
        .heading = 0;

    // Two zeros: the block roll, then the perfect-block one, which 0 fails.
    // Java returns before either when the attacker is outside the arc.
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
    land(&mut world, 9327, CASTER);
    assert_eq!(
        attacked(&mut world),
        (SHIELD_SUCCEED, 0),
        "blocked from behind"
    );
}

/// `isStayAfterDeath()` is **one getter over three tags** —
/// `_stayAfterDeath || _irreplaceableBuff || _isNecessaryToggle` — and the port
/// read only the first. On this dist **30 learnable skills** declare
/// `<irreplaceableBuff>` with no `<stayAfterDeath>` of their own (the whole
/// Transform Grail Apostle / Unicorn / Lilim Knight / Golem Guardian family),
/// so every one of them was being stripped on death when Java keeps it.
///
/// Asserted against the real dist and against a skill where the *new* tag is
/// the only source, so the assertion can only pass because of the fold.
#[test]
fn irreplacable_buffs_survive_death_like_stay_after_death_ones() {
    const TRANSFORM_GRAIL_APOSTLE: i32 = 541;
    let sd = dist::skills();
    assert!(
        sd.get(TRANSFORM_GRAIL_APOSTLE, 1)
            .expect("Transform Grail Apostle 1")
            .stay_after_death,
        "declares <irreplaceableBuff> and no <stayAfterDeath>, so it survives \
         death only if the getter's three tags are folded"
    );
}

/// G34 S4 sub-slice 5 — `EnlargeAbnormalSlot` (Divine Inspiration 1405) raises
/// the **good-buff** slot cap, and only that pool: Java's `setMaxBuffCount` is
/// read by `EffectList` for buffs, never for dances.
///
/// Modelled as a `Stat` rather than Java's setter on purpose — `apply_buff`
/// rebuilds `StatModifiers` from the surviving buffs on every change, so the
/// bonus is *derived* and cannot drift the way an add/subtract pair can when a
/// buff leaves by some other path. The expiry case is asserted for exactly
/// that reason.
#[test]
fn enlarge_abnormal_slot_raises_the_buff_cap_and_gives_it_back() {
    use data::model::stats::{Stat, StatModifierType};
    let (mut world, _db, _l) = cc2_world();
    world.data.combat_caps.max_buff_count = 2; // small enough to observe
    world.data.combat_caps.max_dance_count = 1;
    let mut boost = cc_skill(9361, SkillEffect::Root, "SLOT_BOOST");
    boost.effects = vec![SkillEffect::StatModifier(
        model::skill::effects::StatModifierEffect {
            stat: Stat::MaxBuffSlots,
            mode: StatModifierType::Diff,
            amount: 2.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        },
    )];
    boost.effect_point = 100;
    boost.is_debuff = false;
    world.data.skill_data.insert_for_test(boost);
    // Four ordinary buffs, so the cap is what decides how many survive, and
    // two dances, whose cap is their own.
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
            .map(|b| {
                b.0.iter()
                    .filter(|b| b.slot == model::skill::BuffSlot::Buff)
                    .count()
            })
            .unwrap_or(0)
    };

    // Without the boost the cap holds at 2.
    for id in 9371..9374 {
        land(&mut world, id, CASTER);
    }
    assert_eq!(buff_count(&world), 2, "the base cap of 2 holds");

    // With it, four fit (2 base + 2 granted) — the boost itself occupies one.
    land(&mut world, 9361, CASTER);
    for id in 9371..9374 {
        land(&mut world, id, CASTER);
    }
    assert_eq!(
        buff_count(&world),
        4,
        "Divine Inspiration's slots are real, not cosmetic"
    );

    land(&mut world, 9375, CASTER);
    land(&mut world, 9376, CASTER);
    assert!(
        !has_buff(&world, CASTER, 9375) && has_buff(&world, CASTER, 9376),
        "still one dance at a time"
    );
    assert_eq!(buff_count(&world), 4, "and it takes no buff's slot");

    // The slots go with the boost: the next buff finds the cap at 2.
    effects::handle_buff_expire(&mut world, CASTER, 9361);
    land(&mut world, 9374, CASTER);
    assert_eq!(buff_count(&world), 2, "given back");
    assert!(has_buff(&world, CASTER, 9374));
}

/// `DispelBySlotMyself` (Flames of Invincibility 1427) strips the bearer's own
/// buffs of the listed abnormal types — but **spares an `irreplaceableBuff`**,
/// which `DispelBySlot` does not. Both halves asserted, since a version that
/// dispelled everything would look correct against ordinary buffs.
#[test]
fn dispel_by_slot_myself_spares_irreplacable_buffs() {
    let (mut world, _db, _l) = cc2_world();
    let mut stance = cc_skill(9381, SkillEffect::Root, "MAGICAL_STANCE");
    stance.effect_point = 100;
    stance.is_debuff = false;
    world.data.skill_data.insert_for_test(stance);

    // Same abnormal type, but flagged to survive death — Java's
    // `isIrreplacableBuff()`, which the port folds into `stay_after_death`.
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
    land(&mut world, 9381, CASTER);
    land(&mut world, 9382, CASTER);
    land(&mut world, 9383, CASTER);

    let has = |world: &World, id: i32| has_buff(world, CASTER, id);
    assert!(!has(&world, 9381), "the ordinary MAGICAL_STANCE buff goes");
    assert!(
        has(&world, 9382),
        "…but an irreplacable one of the same type stays"
    );
}

/// `AbnormalShield` (Soul Protection 1925): `times` debuffs are resisted
/// outright, one block spent per debuff (`calcEffectSuccess`), and the next
/// lands. The blocks leave with the buff.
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

    land(&mut world, 9340, VICTIM);
    assert_eq!(
        world
            .objects
            .get_component::<AbnormalShieldBlocks>(&VICTIM)
            .map(|b| b.0),
        Some(1)
    );
    land(&mut world, STUN_ID, VICTIM);
    assert!(
        !has_buff(&world, VICTIM, STUN_ID),
        "the shield resists the first debuff"
    );
    land(&mut world, STUN_ID, VICTIM);
    assert!(has_buff(&world, VICTIM, STUN_ID), "and the second lands");

    effects::handle_buff_expire(&mut world, VICTIM, 9340);
    assert!(!world.objects.has_component::<AbnormalShieldBlocks>(&VICTIM));
}

/// `Skill.getBuffType()`'s ladder: triggered skills and debuffs fill pools of
/// their own (`MaxTriggeredBuffAmount`, a fixed 24), and a healing potion
/// (`HP_RECOVER`) takes no slot at all.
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
    // Two ordinary buffs fill the buff pool of 2; the potion is a third.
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
        land(&mut world, id, CASTER);
    }
    assert_eq!(held(&world, 9391..9394), 2, "the triggered pool holds 2");
    assert!(!has_buff(&world, CASTER, 9391), "the oldest proc went");

    for id in 9394..9397 {
        land(&mut world, id, CASTER);
    }
    assert_eq!(
        held(&world, 9394..9397),
        3,
        "the potion takes no buff slot, so both buffs stay"
    );
    assert_eq!(held(&world, 9391..9394), 2, "nor does it touch the procs");

    // 25 debuffs: the 25th pushes the oldest out.
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);
    for id in 9500..9525 {
        world
            .data
            .skill_data
            .insert_for_test(cc_skill(id, SkillEffect::Root, &format!("D{id}")));
    }
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    for id in 9500..9525 {
        land(&mut world, id, VICTIM);
    }
    let debuffs = (9500..9525)
        .filter(|&id| has_buff(&world, VICTIM, id))
        .count();
    assert_eq!(debuffs, 24, "at most 24 debuffs");
    assert!(!has_buff(&world, VICTIM, 9500), "the oldest debuff went");
}
