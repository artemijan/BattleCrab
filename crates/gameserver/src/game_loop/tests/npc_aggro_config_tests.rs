//! The keys of `NPC.ini` on whom an NPC picks: guards on aggressive monsters,
//! corpses camped, minions by their dead target, fake players in a quiet zone.
//! Deterministic: no roll decides an assertion, and no wall clock is read.

use super::*;
use crate::game_loop::npc::fake_player;
use data::NpcData;
use data::model::npc::{NpcAi, NpcIntention};
use data::zone_data::ZoneKind;

const ME: i32 = 4701;
const GUARD_ID: i32 = 41_700;
const MOB_ID: i32 = 41_701;
const PASSIVE_ID: i32 = 41_702;
const GUARD_OID: i32 = NPC_OID + 4_700;
const GUARD2_OID: i32 = NPC_OID + 4_701;
const MOB: i32 = NPC_OID + 4_702;
const PASSIVE: i32 = NPC_OID + 4_703;
const LEADER: i32 = NPC_OID + 4_704;

/// A guard, an aggressive and a passive monster within its 500, a player
/// further off.
fn guard_world(guard_attack_aggro_mob: bool) -> World {
    let (mut world, ..) = combat_test_world();
    world.cfg.npc.guard_attack_aggro_mob = guard_attack_aggro_mob;
    for (id, type_name, aggressive) in [
        (GUARD_ID, "Guard", false),
        (MOB_ID, "Monster", true),
        (PASSIVE_ID, "Monster", false),
    ] {
        let mut t = data::npc_data::default_template(id);
        t.type_name = type_name.into();
        t.level = 20;
        t.base_hp_max = 500.0;
        t.collision_radius = 10.0;
        t.is_aggressive = aggressive;
        world.data.npc_data.insert_for_test(t);
    }
    let _rx = ingame_caster(&mut world, 1, ME, 900, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 0, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 300, 0, 0);
    add_test_npc(&mut world, PASSIVE, PASSIVE_ID, "Monster", 20, 0, 300, 0);
    world.comp_mut::<NpcAi>(GUARD_OID).global_aggro = 0;
    world
}

/// `GuardAttackAggroMob` (False on the dist): a guard's scan hates the
/// aggressive monsters within its 500 (`Monster.isAutoAttackable`'s guard
/// arm), not the passive ones it does not hate yet.
#[test]
fn a_guard_hunts_aggressive_monsters_only_with_the_key() {
    for on in [false, true] {
        let mut world = guard_world(on);
        // Unhated, the monster is open to the guard only through the key's
        // arm (`Npc.isAutoAttackable`'s hate test, not the
        // template's flag).
        assert_eq!(
            crate::game_loop::combat::target::attackable::is_auto_attackable(
                &world, GUARD_OID, MOB
            ),
            on,
            "key {on}"
        );
        ai::npc_ai_tick(&mut world);
        let want = if on { 1.0 } else { 0.0 };
        assert_eq!(hate_on(&world, GUARD_OID, MOB), want, "key {on}");
        assert_eq!(
            hate_on(&world, GUARD_OID, PASSIVE),
            0.0,
            "key {on}: passive"
        );
    }
}

/// And every other guard within 500 adds 10 hate on the monster it takes.
#[test]
fn a_guard_taking_a_monster_draws_the_guards_around() {
    let mut world = guard_world(true);
    add_test_npc(&mut world, GUARD2_OID, GUARD_ID, "Guard", 20, -100, 0, 0);
    world.comp_mut::<NpcAi>(GUARD2_OID).global_aggro = 0;
    ai::npc_ai_tick(&mut world);
    assert!(hate_on(&world, GUARD_OID, MOB) >= 10.0);
    assert!(hate_on(&world, GUARD2_OID, MOB) >= 10.0);
    assert_eq!(hate_on(&world, GUARD2_OID, PASSIVE), 0.0);
}

/// A monster whose AI target is the player it killed, dragged past
/// `MaxDriftRange`.
fn corpse_world(camp: bool, dead: bool) -> World {
    let (mut world, ..) = combat_test_world();
    world.cfg.npc.attackables_camp_player_corpses = camp;
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    world.position_mut(MOB).x = 900;
    world.comp_mut::<NpcAi>(MOB).target = ME;
    world.vitals_mut(ME).dead = dead;
    world
}

/// `thinkActive`'s walk home: a corpse as the AI target stops it only with
/// `AttackablesCampPlayerCorpses` (False on the dist).
#[test]
fn a_mob_camps_a_corpse_only_with_the_key() {
    for camp in [false, true] {
        let mut world = corpse_world(camp, true);
        ai::npc_ai_tick(&mut world);
        let ai = world.comp::<NpcAi>(MOB);
        assert_eq!(
            ai.intention == NpcIntention::MoveTo,
            !camp,
            "camp {camp}: the walk home"
        );
        assert_eq!(world.objects.has_component::<Movement>(&MOB), !camp);
    }
}

/// "Do not leave dead player": a minion whose AI target is a corpse does not
/// follow its leader; with a living target it does.
#[test]
fn a_minion_stays_by_its_dead_target() {
    for dead in [false, true] {
        let mut world = corpse_world(false, dead);
        world.position_mut(MOB).x = 100;
        add_test_npc(&mut world, LEADER, MOB_ID, "Monster", 20, 1_000, 0, 0);
        world
            .objects
            .add_components(&MOB, crate::game_loop::npc::minions::MinionOf(LEADER));
        ai::npc_ai_tick(&mut world);
        assert_eq!(
            world.objects.has_component::<Movement>(&MOB),
            !dead,
            "dead target {dead}"
        );
    }
}

/// `isAggressiveTowards`' monster arm for a target with no player behind it:
/// without `AltMobAgroInPeaceZone` a monster leaves alone a fake player in a
/// peace zone that is also `NO_PVP`; peace alone, or the key on (the dist),
/// does not spare it.
#[test]
fn a_monster_spares_a_fake_player_in_a_peaceful_no_pvp_zone() {
    const SIEGFIELD: i32 = 81_001;
    const FPC: i32 = NPC_OID + 4_710;
    const HUNTER_ID: i32 = 41_710;
    const HUNTER: i32 = NPC_OID + 4_711;
    for (key, no_pvp, want) in [(false, false, 1.0), (false, true, 0.0), (true, true, 1.0)] {
        let (mut world, ..) = admin_world();
        world.cfg.custom_misc.fake_players_enabled = true;
        world.cfg.npc.alt_mob_agro_in_peace_zone = key;
        world
            .data
            .npc_data
            .insert_fake_player_for_test(NpcData::shipped_fake_template_for_test(SIEGFIELD));
        let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
        add_test_npc(&mut world, FPC, SIEGFIELD, "Monster", 94, 100, 0, 0);
        register_npc(&mut world, HUNTER_ID, "Monster", 80);
        add_test_npc(&mut world, HUNTER, HUNTER_ID, "Monster", 80, 200, 100, 0);
        insert_zone(&mut world, ZoneKind::Peace, 0, 150, -50, 50);
        if no_pvp {
            insert_zone(&mut world, ZoneKind::NoPvp, 0, 150, -50, 50);
        }
        fake_player::notice_fake_players(&mut world, HUNTER, 500.0);
        assert_eq!(
            hate_on(&world, HUNTER, FPC),
            want,
            "key {key}, no_pvp {no_pvp}"
        );
    }
}
