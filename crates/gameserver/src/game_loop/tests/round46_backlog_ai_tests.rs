//! Round 46 backlog, swing/summon tail
//! (`parity-audit-2026-12-24-round46-backlog-ai.md`). Deterministic: every
//! roll is forced, and no wall clock is read.

use super::*;
use crate::data::zone_data::ZoneKind;
use crate::model::PlayerIntent;
use crate::model::components::combat::{AttackState, QueuedAction};
use crate::model::components::summons::{ServitorOf, SummonRef};
use crate::model::npc::NpcAi;

const ME: i32 = 4601;
const NEAR: i32 = 4602;
const SUMMON: i32 = NPC_OID + 60;
const GUARD_OID: i32 = NPC_OID + 61;
const ORFEN_OID: i32 = NPC_OID + 62;
const GUARD_ID: i32 = 41_600;
const SUMMON_ID: i32 = 12_077;
const SEEN_SKILL: i32 = 7_046;

fn own_servitor(world: &mut World, owner: i32, x: i32, y: i32) {
    add_test_npc(world, SUMMON, SUMMON_ID, "Servitor", 20, x, y, 0);
    world.objects.add_components(
        &SUMMON,
        ServitorOf {
            owner_object_id: owner,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: true,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
    world.objects.add_components(
        &owner,
        SummonRef {
            servitors: vec![SUMMON],
            pet: None,
        },
    );
}

fn pos(world: &World, oid: i32) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&oid).unwrap();
    (p.x, p.y)
}

/// A player mid-swing, the swing ending three ticks on, with a move saved
/// behind it and a standing follow.
fn swinging_with_saved_move(world: &mut World) -> u64 {
    let end = world.tick + 3;
    world.objects.add_components(
        &ME,
        AttackState {
            attack_end_tick: end,
            ..Default::default()
        },
    );
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Follow {
            target_object_id: NEAR,
        }),
    );
    world
        .objects
        .add_components(&ME, QueuedAction::Move { x: 500, y: 0, z: 0 });
    end
}

/// `abortAttack` by something other than an action block (a cast, a duel
/// stop, a script) cancels the swing's `READY_TO_ACT` as well as its hit:
/// the move saved behind it is not replayed on the swing's end tick, and
/// waits for the next event. An untouched swing still replays it there.
#[test]
fn an_aborted_swing_does_not_replay_the_saved_move() {
    for aborted in [false, true] {
        let (mut world, ..) = test_world();
        let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
        let _near = ingame_player(&mut world, 2, NEAR, 10, 0, 0);
        let end = swinging_with_saved_move(&mut world);
        if aborted {
            combat::abort_attack(&mut world, ME);
            assert!(
                world
                    .objects
                    .get_component::<AttackState>(&ME)
                    .is_some_and(|st| st.finish_cancelled)
            );
        }
        while world.tick < end {
            world.tick += 1;
            combat::player_combat_tick(&mut world);
        }
        assert_eq!(
            world.objects.has_component::<QueuedAction>(&ME),
            aborted,
            "aborted = {aborted}: the move is kept only when the finish was cancelled"
        );
    }
}

/// A new swing clears the cancel marker of the one before.
#[test]
fn a_new_swing_clears_the_cancel_marker() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20_001, "Monster", 5, 30, 0, 0);
    world.objects.add_components(
        &ME,
        AttackState {
            attack_end_tick: world.tick + 5,
            finish_cancelled: true,
            ..Default::default()
        },
    );
    world.tick += 10;
    combat::do_auto_attack(&mut world, ME, NPC_OID);
    let st = *world.objects.get_component::<AttackState>(&ME).unwrap();
    assert!(st.attack_end_tick > world.tick, "a swing started");
    assert!(!st.finish_cancelled);
}

fn orfen_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let mut t =
        crate::data::npc_data::default_template(crate::game_loop::npc::bosses::orfen::ORFEN);
    t.type_name = "RaidBoss".into();
    t.level = 50;
    t.base_hp_max = 10_000.0;
    t.base_mp_max = 10_000.0;
    world.data.npc_data.insert_for_test(t);
    world.data.skill_data.insert_for_test(Skill {
        id: SEEN_SKILL,
        level: 1,
        effect_point: 100,
        ..Default::default()
    });
    (world, db, l)
}

/// Orfen's `onSkillSee` on a summon's cast pulls the owner's servitor onto
/// her (`teleToLocation(npc.getLocation())`, her heading too) and names the
/// owner; the owner stays where they are. Out of 1000 of her, the summon is
/// left alone.
#[test]
fn orfen_pulls_a_casting_summon_onto_herself() {
    let (mut world, _db, _l) = orfen_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 1_200, 0);
    add_test_npc(
        &mut world,
        ORFEN_OID,
        crate::game_loop::npc::bosses::orfen::ORFEN,
        "RaidBoss",
        50,
        0,
        0,
        0,
    );
    world
        .objects
        .get_component_mut::<Position>(&ORFEN_OID)
        .unwrap()
        .heading = 16_384;
    own_servitor(&mut world, ME, 1_500, 0);

    world.force_roll(0);
    crate::game_loop::npc::bosses::orfen::on_skill_seen(
        &mut world, ORFEN_OID, ME, true, SEEN_SKILL, 1,
    );
    assert_eq!(pos(&world, SUMMON), (1_500, 0), "out of range: left alone");

    world
        .objects
        .get_component_mut::<Position>(&SUMMON)
        .unwrap()
        .x = 600;
    drain(&mut rx);
    world.force_rolls([0, 2]);
    crate::game_loop::npc::bosses::orfen::on_skill_seen(
        &mut world, ORFEN_OID, ME, true, SEEN_SKILL, 1,
    );
    assert_eq!(pos(&world, SUMMON), (0, 0), "pulled onto her");
    assert_eq!(
        world
            .objects
            .get_component::<Position>(&SUMMON)
            .unwrap()
            .heading,
        16_384,
        "with her heading"
    );
    assert_eq!(pos(&world, ME), (1_200, 0), "the owner stays put");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == 0x30 && p.windows(4).any(|w| w == 1_000_030i32.to_le_bytes())),
        "the third line"
    );
}

fn guard_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let mut t = crate::data::npc_data::default_template(GUARD_ID);
    t.type_name = "Guard".into();
    t.level = 20;
    t.base_hp_max = 500.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    (world, db, l)
}

/// The guard scan visits summons: the summon of a PK (`asPlayer()` is its
/// owner) gets the guard's 1 hate even with its owner out of the 500; a clean
/// owner's summon is let be.
#[test]
fn a_guard_notices_a_pks_summon() {
    for reputation in [0, -500] {
        let (mut world, _db, _l) = guard_world();
        let _rx = ingame_caster(&mut world, 1, ME, 900, 0);
        add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 0, 0, 0);
        own_servitor(&mut world, ME, 300, 0);
        world
            .objects
            .get_component_mut::<Player>(&ME)
            .unwrap()
            .reputation = reputation;
        world
            .objects
            .get_component_mut::<NpcAi>(&GUARD_OID)
            .unwrap()
            .global_aggro = 0;

        ai::npc_ai_tick(&mut world);

        let want = if reputation < 0 { 1.0 } else { 0.0 };
        assert_eq!(hate_on(&world, GUARD_OID, SUMMON), want, "rep {reputation}");
        assert_eq!(
            hate_on(&world, GUARD_OID, ME),
            0.0,
            "the owner is out of range"
        );
    }
}

/// A `NoPvPZone` (`ZoneId.NO_PVP`): either side inside it is in Java's
/// `isInsidePeaceZone`, it turns an overlapping arena's `PVP` off, and
/// `PeaceZoneMode` 2 switches it off like a peace zone.
#[test]
fn a_no_pvp_zone_refuses_fighting_between_players() {
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, ME, 100, 100);
    let _b = ingame_caster(&mut world, 2, NEAR, 5_000, 100);
    assert!(!zones::is_inside_peace_zone(&world, NEAR, ME));

    insert_zone(&mut world, ZoneKind::Pvp, 0, 1_000, 0, 1_000);
    refresh_zone_masks(&mut world);
    assert!(crate::game_loop::combat::pvp::in_pvp_zone(&world, ME));

    insert_zone(&mut world, ZoneKind::NoPvp, 0, 1_000, 0, 1_000);
    refresh_zone_masks(&mut world);
    assert!(zones::in_no_pvp(&world, ME));
    assert!(
        zones::is_inside_peace_zone(&world, NEAR, ME),
        "target inside"
    );
    assert!(
        zones::is_inside_peace_zone(&world, ME, NEAR),
        "attacker inside"
    );
    assert!(
        !crate::game_loop::combat::pvp::in_pvp_zone(&world, ME),
        "PVP > 0 && NO_PVP == 0"
    );

    world.cfg.general.peace_zone_mode = 2;
    refresh_zone_masks(&mut world);
    assert!(!zones::in_no_pvp(&world, ME));
    assert!(!zones::is_inside_peace_zone(&world, NEAR, ME));
}
