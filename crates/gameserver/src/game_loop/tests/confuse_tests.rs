use super::*;

use data::model::formulas;
use data::model::npc::AggroList;
use data::model::skill::effects::SkillEffect;

const CASTER: i32 = 7001;
const CID: u32 = 1;
const MOB_ID: i32 = 47000;
const ORC_A: i32 = 47001;
const ORC_B: i32 = 47002;
const VICTIM_OID: i32 = NPC_OID;
const BYSTANDER_OID: i32 = NPC_OID + 1;

fn register_mob(world: &mut World, id: i32, type_name: &str, clans: &[&str]) {
    register_npc_with(world, id, type_name, 5, 500.0, |t| {
        t.collision_radius = 10.0;
        t.clans = clans.iter().map(std::string::ToString::to_string).collect();
    });
}

fn confuse_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    register_mob(&mut world, MOB_ID, "Monster", &[]);
    register_mob(&mut world, ORC_A, "Monster", &["ORC"]);
    register_mob(&mut world, ORC_B, "Monster", &["ORC"]);
    (world, db, l)
}

pub(crate) fn set_hate(world: &mut World, npc: i32, target: i32, hate: f64) {
    world
        .comp_mut::<AggroList>(npc)
        .0
        .entry(target)
        .or_default()
        .hate = hate;
}

/// The chance is `(magicLevel + chance - targetLevel - abnormalResist) *
/// attribute * trait`, unclamped, so it can be zero or below and never land.
#[test]
fn calc_probability_reads_levels_resistance_attribute_and_trait() {
    for (levels, resist, attribute, trait_mod, roll, lands, why) in [
        (
            (40, 80, 20),
            0.0,
            1.0,
            1.0,
            99,
            true,
            "threshold 100: every roll",
        ),
        (
            (40, 80, 120),
            0.0,
            1.0,
            1.0,
            0,
            false,
            "threshold 0: not even roll 0",
        ),
        (
            (30, 40, 20),
            0.0,
            1.0,
            1.0,
            49,
            true,
            "threshold 50, strict `<`",
        ),
        (
            (30, 40, 20),
            0.0,
            1.0,
            1.0,
            50,
            false,
            "threshold 50, strict `<`",
        ),
        (
            (30, 40, 20),
            0.0,
            1.25,
            1.0,
            62,
            true,
            "attribute 1.25: 62.5",
        ),
        (
            (30, 40, 20),
            0.0,
            1.25,
            1.0,
            63,
            false,
            "attribute 1.25: 62.5",
        ),
        ((30, 40, 20), 0.0, 1.0, 0.5, 24, true, "trait 0.5: 25"),
        ((30, 40, 20), 0.0, 1.0, 0.5, 25, false, "trait 0.5: 25"),
        (
            (30, 40, 20),
            0.0,
            1.25,
            0.0,
            0,
            false,
            "an invulnerable trait",
        ),
        ((30, 40, 20), 20.0, 1.0, 1.0, 29, true, "resistance 20: 30"),
        ((30, 40, 20), 20.0, 1.0, 1.0, 30, false, "resistance 20: 30"),
        // The resistance is inside the parenthesis: (50 - 20) * 2, not 50 * 2 -
        // 20.
        (
            (30, 40, 20),
            20.0,
            2.0,
            1.0,
            59,
            true,
            "resistance, then attribute",
        ),
        (
            (30, 40, 20),
            20.0,
            2.0,
            1.0,
            60,
            false,
            "resistance, then attribute",
        ),
    ] {
        let (magic_level, chance, target_level) = levels;
        assert_eq!(
            formulas::magic::calc_probability(
                magic_level,
                chance,
                target_level,
                resist,
                attribute,
                trait_mod,
                roll,
            ),
            lands,
            "{why}: roll {roll}"
        );
    }
}

#[test]
fn a_far_higher_level_target_is_never_confused() {
    let (mut world, _db, _l) = confuse_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, VICTIM_OID, MOB_ID, "Monster", 5, 100, 0, 0);
    add_test_npc(&mut world, BYSTANDER_OID, MOB_ID, "Monster", 5, 150, 0, 0);
    // Magic level 1, chance 1, victim level 5: the threshold is -3.
    land_effects(
        &mut world,
        CASTER,
        (9800, 1),
        vec![SkillEffect::Confuse { chance: 1 }],
        TargetType::Enemy,
        VICTIM_OID,
    );
    assert_eq!(
        hate_on(&world, VICTIM_OID, BYSTANDER_OID),
        0.0,
        "the gate refused it"
    );
}

/// `Confuse` adds a target and keeps the old hate, unlike `RandomizeHate`;
/// candidates are sorted by object id, so roll 1 picks the bystander.
#[test]
fn a_confused_mob_turns_on_a_bystander_and_keeps_its_old_hate() {
    let (mut world, _db, _l) = confuse_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, VICTIM_OID, MOB_ID, "Monster", 5, 100, 0, 0);
    add_test_npc(&mut world, BYSTANDER_OID, MOB_ID, "Monster", 5, 150, 0, 0);
    set_hate(&mut world, VICTIM_OID, CASTER, 500.0);

    // Rolls in order: the chance gate, then the candidate index.
    world.force_rolls([0, 1]);
    land_effects(
        &mut world,
        CASTER,
        (9801, 80),
        vec![SkillEffect::Confuse { chance: 100 }],
        TargetType::Enemy,
        VICTIM_OID,
    );

    let on_bystander = hate_on(&world, VICTIM_OID, BYSTANDER_OID);
    let on_caster = hate_on(&world, VICTIM_OID, CASTER);
    assert!(
        on_bystander > on_caster,
        "the bystander is now the most hated ({on_bystander} vs {on_caster})"
    );
    assert!(
        on_caster >= 500.0,
        "Confuse never erases existing hate, got {on_caster}"
    );
    assert_eq!(
        world.comp::<NpcAi>(VICTIM_OID).intention,
        NpcIntention::Attack,
        "and the mob is woken into an attack"
    );
}

#[test]
fn confuse_with_no_bystanders_does_nothing() {
    let (mut world, _db, _l) = confuse_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, VICTIM_OID, MOB_ID, "Monster", 5, 100, 0, 0);
    set_hate(&mut world, VICTIM_OID, CASTER, 500.0);

    land_effects(
        &mut world,
        CASTER,
        (9803, 80),
        vec![SkillEffect::Confuse { chance: 100 }],
        TargetType::Enemy,
        VICTIM_OID,
    );

    assert!(
        hate_on(&world, VICTIM_OID, CASTER) >= 500.0,
        "no crash, no self-target"
    );
    assert_eq!(
        hate_on(&world, VICTIM_OID, VICTIM_OID),
        0.0,
        "the victim never targets itself"
    );
}

fn randomize_the_victims_hate(world: &mut World) {
    set_hate(world, VICTIM_OID, CASTER, 500.0);
    let randomize = vec![SkillEffect::RandomizeHate { chance: 100 }];
    let aim = TargetType::Enemy;
    land_effects(world, CASTER, (9810, 80), randomize, aim, VICTIM_OID);
}

#[test]
fn randomize_hate_moves_the_casters_hate_but_not_to_a_clan_mate() {
    for (who, victim, bystander, casters, bystanders) in [
        ("a stranger", MOB_ID, MOB_ID, 0.0, 500.0),
        ("a clan-mate", ORC_A, ORC_B, 500.0, 0.0),
    ] {
        let (mut world, _db, _l) = confuse_world();
        let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
        for (oid, npc_id, x) in [(VICTIM_OID, victim, 100), (BYSTANDER_OID, bystander, 150)] {
            add_test_npc(&mut world, oid, npc_id, "Monster", 5, x, 0, 0);
        }
        randomize_the_victims_hate(&mut world);

        assert_eq!(
            hate_on(&world, VICTIM_OID, CASTER),
            casters,
            "the caster's, next to {who}"
        );
        assert_eq!(
            hate_on(&world, VICTIM_OID, BYSTANDER_OID),
            bystanders,
            "the bystander's, being {who}"
        );
    }
}

#[test]
fn a_confused_player_attacks_the_bystander() {
    let (mut world, _db, _l) = confuse_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = 7002;
    let _v = ingame_caster(&mut world, 2, victim, 100, 0);
    add_test_npc(&mut world, BYSTANDER_OID, MOB_ID, "Monster", 5, 150, 0, 0);

    // The chance gate, then index 1 of `[CASTER, BYSTANDER_OID]`; the victim is
    // never a candidate.
    world.force_rolls([0, 1]);
    land_effects(
        &mut world,
        CASTER,
        (9813, 80),
        vec![SkillEffect::Confuse { chance: 100 }],
        TargetType::Enemy,
        victim,
    );
    assert_eq!(
        crate::game_loop::combat::target::current(&world, victim),
        Some(BYSTANDER_OID),
        "the bystander is selected"
    );
    assert!(
        matches!(
            world
                .objects
                .get_component::<Intent>(&victim)
                .map(|i| &i.0),
            Some(model::PlayerIntent::Attack { target_object_id }) if *target_object_id == BYSTANDER_OID
        ),
        "and attacked"
    );
}

#[test]
fn randomize_hate_ignores_a_non_attackable_target() {
    const MERCHANT_ID: i32 = 47003;
    let (mut world, _db, _l) = confuse_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    register_mob(&mut world, MERCHANT_ID, "Merchant", &[]);
    add_test_npc(
        &mut world,
        VICTIM_OID,
        MERCHANT_ID,
        "Merchant",
        5,
        100,
        0,
        0,
    );
    add_test_npc(&mut world, BYSTANDER_OID, MOB_ID, "Monster", 5, 150, 0, 0);
    randomize_the_victims_hate(&mut world);
    assert_eq!(hate_on(&world, VICTIM_OID, CASTER), 500.0);
    assert_eq!(hate_on(&world, VICTIM_OID, BYSTANDER_OID), 0.0);
}
