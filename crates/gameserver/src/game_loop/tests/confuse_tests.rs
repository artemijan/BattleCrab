//! `Confuse` + `RandomizeHate` — turning a victim on a bystander (G19).
//!
//! Both were blocked on the same thing: the hate-effects slice deferred
//! `RandomizeHate` because it "needs a general nearby-visible-creatures query
//! `faction_call`'s NPC-only neighbour scan doesn't provide". Building
//! `visibility::visible_creatures` once unblocks both.
//!
//! Madness 1105, Curse Discord 1163 and Confusion 2 each carry **only** the
//! unported effect, so all three were dropped whole.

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

fn mob_template(id: i32, clans: &[&str]) -> data::npc_data::NpcTemplate {
    let mut t = data::npc_data::default_template(id);
    t.type_name = "Monster".into();
    t.name = format!("Mob {id}");
    t.level = 5;
    t.base_hp_max = 500.0;
    t.collision_radius = 10.0;
    t.clans = clans.iter().map(|s| s.to_string()).collect();
    t
}

fn confuse_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world
        .data
        .npc_data
        .insert_for_test(mob_template(MOB_ID, &[]));
    world
        .data
        .npc_data
        .insert_for_test(mob_template(ORC_A, &["ORC"]));
    world
        .data
        .npc_data
        .insert_for_test(mob_template(ORC_B, &["ORC"]));
    (world, db, l)
}

/// Sets only the hate; [`add_hate`] replaces the damage of the row too.
pub(crate) fn set_hate(world: &mut World, npc: i32, target: i32, hate: f64) {
    world
        .comp_mut::<AggroList>(npc)
        .0
        .entry(target)
        .or_default()
        .hate = hate;
}

// ---------------------------------------------------------------------------
// The chance gate
// ---------------------------------------------------------------------------

/// `(magicLevel + chance - targetLevel - abnormalResist) * attribute * trait`,
/// compared unclamped against a d100, so a high-level target can push the
/// threshold to zero or below and the effect simply never lands. The attribute
/// and trait bonuses used to be a hard-wired 1.0, and Confuse and Randomize
/// Hate used to ignore `getAbnormalResist`.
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
        // (50 - 20) * 2, not 50 * 2 - 20: it is inside the parenthesis.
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

/// The gate is real end to end: an out-of-reach target is never confused.
#[test]
fn a_far_higher_level_target_is_never_confused() {
    let (mut world, _db, _l) = confuse_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, VICTIM_OID, MOB_ID, "Monster", 5, 100, 0, 0);
    add_test_npc(&mut world, BYSTANDER_OID, MOB_ID, "Monster", 5, 150, 0, 0);
    // Skill magicLevel 1, chance 1, victim level 5 → threshold -3.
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

// ---------------------------------------------------------------------------
// Confuse
// ---------------------------------------------------------------------------

/// The victim turns on a bystander instead of whoever it was fighting, and the
/// original hate stays: Java only adds a new target, unlike `RandomizeHate`
/// which moves it. Worth pinning because the two look interchangeable.
///
/// The candidate list is `[CASTER, BYSTANDER_OID]` sorted by object id (NPC
/// ids start far above player ids), so forcing the index roll to 1 picks the
/// bystander deterministically.
#[test]
fn a_confused_mob_turns_on_a_bystander_and_keeps_its_old_hate() {
    let (mut world, _db, _l) = confuse_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, VICTIM_OID, MOB_ID, "Monster", 5, 100, 0, 0);
    add_test_npc(&mut world, BYSTANDER_OID, MOB_ID, "Monster", 5, 150, 0, 0);
    // The victim is currently fixated on the caster.
    set_hate(&mut world, VICTIM_OID, CASTER, 500.0);

    // Two rolls are consumed, in this order:
    //   1. `Confuse`'s chance gate, `roll(100)`
    //   2. the candidate index, `roll(len)`
    //
    // (The magic crit is rolled by the damage and heal handlers only, so no
    // per-cast throwaway comes first any more.)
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

/// With nobody else around there is nothing to turn on, and the effect is a
/// no-op rather than a panic or a self-target.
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

    // The only visible creature is the caster, so that is who it picks — and
    // the hate simply becomes dominant, which it already was.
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

// ---------------------------------------------------------------------------
// RandomizeHate
// ---------------------------------------------------------------------------

/// Randomize Hate hands all of the caster's hate to a bystander, but "aggro
/// cannot be transfered to a mob of the same faction": with only a clan-mate
/// near there is no valid recipient and the hate stays put. This is the
/// exclusion `Confuse` does *not* have.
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
        set_hate(&mut world, VICTIM_OID, CASTER, 500.0);

        land_effects(
            &mut world,
            CASTER,
            (9810, 80),
            vec![SkillEffect::RandomizeHate { chance: 100 }],
            TargetType::Enemy,
            VICTIM_OID,
        );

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

/// A confused **player** attacks the bystander, not just selects it: Java's
/// `setTarget` + `setIntention(ATTACK)` both run. The port used to stop at
/// the target swap, so Madness left a player idly staring at a mob.
#[test]
fn a_confused_player_attacks_the_bystander() {
    let (mut world, _db, _l) = confuse_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = 7002;
    let _v = ingame_caster(&mut world, 2, victim, 100, 0);
    add_test_npc(&mut world, BYSTANDER_OID, MOB_ID, "Monster", 5, 150, 0, 0);

    // The chance gate, then index 1 of `[CASTER, BYSTANDER_OID]` (the victim
    // never sees itself).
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

/// Java bails when the effected is not an `Attackable`. Every NPC carries an
/// aggro list here, so only the class check keeps a merchant's hate in place.
#[test]
fn randomize_hate_ignores_a_non_attackable_target() {
    const MERCHANT_ID: i32 = 47003;
    let (mut world, _db, _l) = confuse_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut merchant = mob_template(MERCHANT_ID, &[]);
    merchant.type_name = "Merchant".into();
    world.data.npc_data.insert_for_test(merchant);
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
    set_hate(&mut world, VICTIM_OID, CASTER, 500.0);

    land_effects(
        &mut world,
        CASTER,
        (9812, 80),
        vec![SkillEffect::RandomizeHate { chance: 100 }],
        TargetType::Enemy,
        VICTIM_OID,
    );
    assert_eq!(hate_on(&world, VICTIM_OID, CASTER), 500.0);
    assert_eq!(hate_on(&world, VICTIM_OID, BYSTANDER_OID), 0.0);
}
