//! Round 45 backlog, "npc" slice: the guard and aggro tail — the faction-guard
//! legs of `Guard.isAutoAttackable` / `Guard.onAction` (and
//! `Player.isAutoAttackable`'s `Guard` arm) behind `FactionSystem.ini`, and the
//! skill-see scan for a decoy, totem, trap or Incarnation caster, centred on
//! the player and crediting the support hate to the player behind it
//! (`docs/salvation/parity-audit-2026-12-24-round45-backlog-npc.md`).
//! Deterministic: nothing here rolls.

use super::*;
use data::model::components::summons::{ServitorOf, SummonerRef};
use data::model::npc::{NpcAi, NpcIntention};

const ME: i32 = 3001;
const GUARD_ID: i32 = 990_451;
const GUARD: i32 = NPC_OID + 4_501;
const MOB_ID: i32 = 990_452;
const MOB: i32 = NPC_OID + 4_502;
const TOTEM_ID: i32 = 990_453;
const TOTEM: i32 = NPC_OID + 4_503;
const SUMMON_ID: i32 = 990_454;
const SUMMON: i32 = NPC_OID + 4_504;
/// A beneficial skill (`effectPoint` 100).
const HEAL: i32 = 990_455;

/// A player at the origin and a town guard of the "Evil" clan 200 off.
fn faction_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    register_npc(&mut world, GUARD_ID, "Guard", 80);
    let mut t = world.data.npc_data.get(GUARD_ID).unwrap().clone();
    t.clans = vec!["Evil".into()];
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, GUARD, GUARD_ID, "Guard", 80, 0, 200, 0);
    drain(&mut rx);
    (world, rx)
}

fn side(world: &mut World, good: bool, evil: bool) {
    let p = world
        .objects
        .get_component_mut::<model::Player>(&ME)
        .unwrap();
    p.is_good = good;
    p.is_evil = evil;
}

/// `Guard.isAutoAttackable` and `Player.isAutoAttackable`'s `Guard` arm: with
/// `EnableFactionSystem` and `EnableFactionGuards`, a good player and an
/// "Evil" guard are open to each other; an evil player, a player of no side,
/// or the system off (the dist) leave both closed.
#[test]
fn a_faction_guard_and_the_other_side_are_open_to_each_other() {
    use crate::game_loop::combat::pvp::is_player_auto_attackable;
    use crate::game_loop::combat::target::attackable::is_auto_attackable;
    let (mut world, _rx) = faction_world();
    side(&mut world, true, false);
    let open = |world: &World| {
        (
            is_auto_attackable(world, ME, GUARD),
            is_player_auto_attackable(world, GUARD, ME),
        )
    };
    assert_eq!(
        open(&world),
        (false, false),
        "the system is off on the dist"
    );
    world.cfg.custom_misc.faction_system_enabled = true;
    assert_eq!(open(&world), (true, true), "good player, evil guard");
    world.cfg.custom_misc.faction_guards_enabled = false;
    assert_eq!(open(&world), (false, false), "faction guards off");
    world.cfg.custom_misc.faction_guards_enabled = true;
    side(&mut world, false, true);
    assert_eq!(open(&world), (false, false), "evil player, evil guard");
    side(&mut world, false, false);
    assert_eq!(open(&world), (false, false), "no side");
}

/// `Guard.onAction`'s faction arm: `player.getAI().setIntention(ATTACK, this)`
/// ahead of `setTarget`, so the selecting click on a guard of the other side
/// already attacks it; off, the click only selects.
#[test]
fn a_faction_guard_is_attacked_on_the_first_click() {
    let attacking = |world: &World| {
        matches!(
            world.objects.get_component::<Intent>(&ME).map(|i| &i.0),
            Some(model::PlayerIntent::Attack { target_object_id }) if *target_object_id == GUARD
        )
    };
    for enabled in [false, true] {
        let (mut world, _rx) = faction_world();
        side(&mut world, true, false);
        world.cfg.custom_misc.faction_system_enabled = enabled;
        handle_action(&mut world, 1, &action_body(GUARD, 0));
        assert_eq!(
            attacking(&world),
            enabled,
            "off: selected only; on: attacked on selection"
        );
    }
}

/// A monster 900 north of the player, fighting the player, and a symbol totem
/// 1200 south of the player that the player summoned.
fn skill_see_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    register_npc(&mut world, MOB_ID, "Monster", 93);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 93, 0, 900, 0);
    world
        .objects
        .get_component_mut::<NpcAi>(&MOB)
        .unwrap()
        .intention = NpcIntention::Attack;
    add_hate(&mut world, MOB, ME, 1.0, 0.0);
    register_npc(&mut world, TOTEM_ID, "EffectPoint", 80);
    add_test_npc(&mut world, TOTEM, TOTEM_ID, "EffectPoint", 80, 0, -1_200, 0);
    world.objects.add_components(&TOTEM, SummonerRef(ME));
    world.data.skill_data.insert_for_test(Skill {
        id: HEAL,
        level: 1,
        effect_point: 100,
        ..Default::default()
    });
    drain(&mut rx);
    (world, rx)
}

fn heal() -> Skill {
    Skill {
        id: HEAL,
        level: 1,
        effect_point: 100,
        ..Default::default()
    }
}

/// `callSkill`'s skill-see scan for a symbol totem a player summoned: Java's
/// `caster.asPlayer()` is the player, so the scan runs — around the player
/// (the monster 900 from the player, 2100 from the totem, sees it) — and the
/// support hate `100 * 150 / (93 + 7)` = 150 goes to the player
/// (`caster.isSummon() ? caster : player`). A monster's totem has no player
/// behind it and is not seen.
#[test]
fn a_totems_support_skill_is_seen_around_the_player_and_hates_the_player() {
    use crate::game_loop::skills::cast::{skill_see_react, skill_see_scan};
    let (mut world, _rx) = skill_see_world();
    let scan = skill_see_scan(&world, TOTEM).expect("a player is behind the totem");
    skill_see_react(&mut world, TOTEM, scan, &heal(), &[ME]);
    assert_eq!(hate_on(&world, MOB, ME), 151.0, "1 seeded + 150");
    assert_eq!(hate_on(&world, MOB, TOTEM), 0.0, "never the totem");

    world.objects.add_components(&TOTEM, SummonerRef(MOB));
    assert!(skill_see_scan(&world, TOTEM).is_none(), "a monster's totem");
}

/// A servitor's cast credits the servitor itself (`caster.isSummon()`), and
/// the scan still runs around its owner.
#[test]
fn a_summons_support_skill_hates_the_summon() {
    use crate::game_loop::skills::cast::{skill_see_react, skill_see_scan};
    let (mut world, _rx) = skill_see_world();
    add_test_npc(&mut world, SUMMON, SUMMON_ID, "Servitor", 80, 0, -1_200, 0);
    world.objects.add_components(
        &SUMMON,
        ServitorOf {
            owner_object_id: ME,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: false,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
    let scan = skill_see_scan(&world, SUMMON).expect("the owner is behind it");
    skill_see_react(&mut world, SUMMON, scan, &heal(), &[ME]);
    assert_eq!(hate_on(&world, MOB, SUMMON), 150.0);
    assert_eq!(hate_on(&world, MOB, ME), 1.0, "the owner is not credited");
}
