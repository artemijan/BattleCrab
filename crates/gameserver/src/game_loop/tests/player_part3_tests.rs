//! Parity round 11, `Player` lines 8000-12000: `isAutoAttackable`'s party,
//! clan, alliance, war and guard arms, `useMagic`'s reuse line and observer
//! gate, `canDuel`'s refusals, and the noble's strider skill.

use super::*;
use data::model::clan::{ClanWar, ClanWarState};
use data::model::components::combat::PvpState;
use network::server_packets::sm_ids;

const A: i32 = 3201;
const B: i32 = 3202;

fn two_players() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cast_test_world();
    let rx = ingame_caster(&mut world, 1, A, 0, 0);
    let _ = ingame_caster(&mut world, 2, B, 100, 0);
    (world, rx)
}

fn flag(world: &mut World, oid: i32) {
    world.objects.add_components(
        &oid,
        PvpState {
            flag: 1,
            expires_tick: u64::MAX,
        },
    );
}

fn player_mut(world: &mut World, oid: i32) -> &mut Player {
    world.objects.get_component_mut::<Player>(&oid).unwrap()
}

fn auto_attackable(world: &World, attacker: i32, target: i32) -> bool {
    crate::game_loop::combat::pvp::is_player_auto_attackable(world, attacker, target)
}

/// A flagged player is open to anyone but a party mate, a clan mate or an
/// alliance mate. The port answered "yes" to all three.
#[test]
fn party_clan_and_ally_mates_are_not_auto_attackable() {
    let (mut world, _rx) = two_players();
    flag(&mut world, B);
    assert!(auto_attackable(&world, A, B), "a flagged stranger");

    world.objects.add_components(&A, PartyRef(7));
    world.objects.add_components(&B, PartyRef(7));
    assert!(!auto_attackable(&world, A, B), "party mate");
    world.objects.remove_component::<PartyRef>(&A);
    world.objects.remove_component::<PartyRef>(&B);

    player_mut(&mut world, A).clan_id = 11;
    player_mut(&mut world, B).clan_id = 11;
    assert!(!auto_attackable(&world, A, B), "clan mate");

    player_mut(&mut world, B).clan_id = 12;
    player_mut(&mut world, A).ally_id = 50;
    player_mut(&mut world, B).ally_id = 50;
    assert!(!auto_attackable(&world, A, B), "alliance mate");
}

/// A declared (not yet mutual) war: the clan it was declared on may strike
/// the declaring clan freely; the declarer still needs Ctrl.
#[test]
fn a_declared_war_opens_the_declarer_to_its_target() {
    let (mut world, _rx) = two_players();
    player_mut(&mut world, A).clan_id = 21;
    player_mut(&mut world, B).clan_id = 22;
    // Clan 22 (B's) declared on clan 21 (A's).
    world
        .clan_wars
        .push(ClanWar::new(22, 21, ClanWarState::Declaration, 0));
    assert!(auto_attackable(&world, A, B));
    assert!(!auto_attackable(&world, B, A));
}

/// A town guard hunts PKs only — a flag is not enough; a monster takes
/// anyone; a `FriendlyMob` nobody.
#[test]
fn guards_take_pks_only() {
    let (mut world, _rx) = two_players();
    let mut guard = data::npc_data::default_template(48_001);
    guard.type_name = "Guard".into();
    let mut mob = data::npc_data::default_template(48_002);
    mob.type_name = "Monster".into();
    let mut friendly = data::npc_data::default_template(48_003);
    friendly.type_name = "FriendlyMob".into();
    for t in [guard, mob, friendly] {
        world.data.npc_data.insert_for_test(t);
    }
    for (i, id) in [48_001, 48_002, 48_003].into_iter().enumerate() {
        let oid = NPC_OID + i as i32;
        let (npc, extra) = model::npc::Npc::for_test(oid, id, 200, 0, 0, 1000, 10);
        world.objects.spawn(oid, (npc, extra));
    }
    let (guard, mob, friendly) = (NPC_OID, NPC_OID + 1, NPC_OID + 2);

    flag(&mut world, B);
    assert!(!auto_attackable(&world, guard, B), "flagged, not a PK");
    assert!(auto_attackable(&world, mob, B));
    assert!(!auto_attackable(&world, friendly, B));
    player_mut(&mut world, B).reputation = -100;
    assert!(auto_attackable(&world, guard, B), "a PK");
}

/// `useMagic`'s reuse branch names the time left; Focus Shield and Raise
/// Shield stay quiet while Final Ultimate Defense (10017) is on (J, fixed:
/// Java's condition sends the line *only* for those two).
#[test]
fn reuse_line_for_every_skill_but_the_shields_under_fud() {
    let (mut world, mut rx) = two_players();
    let base = world.data.skill_data.get(1177, 1).unwrap().clone();
    world.data.skill_data.insert_for_test(Skill {
        id: 10020,
        ..base.clone()
    });
    world
        .objects
        .get_component_mut::<SkillBook>(&A)
        .unwrap()
        .0
        .insert(10020, 1);
    for id in [1177, 10020] {
        let key = world.data.skill_data.get(id, 1).unwrap().reuse_key();
        let until_tick = world.tick + 60;
        arm_reuse(
            &mut world,
            A,
            key,
            model::SkillReuse {
                skill_level: 1,
                until_tick,
                total_ms: 10_000,
            },
        );
    }
    drain(&mut rx);

    for id in [1177, 10020] {
        handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(id, false));
        let out = drain(&mut rx);
        assert_eq!(
            sm_id(&out[0]),
            sm_ids::THERE_ARE_S2_SEC_REMAINING_IN_S1_S_RE_USE_TIME
        );
        assert_eq!(out[1][0], server_packets::opcodes::ACTION_FAIL);
    }

    // Under Final Ultimate Defense the shield is refused without the line.
    let mut fud = data::model::skill::active_buff::ActiveBuff::passive_pump(10017, 1, Vec::new());
    fud.passive = false;
    world
        .objects
        .add_components(&A, data::model::components::skills::Buffs(vec![fud]));
    drain(&mut rx);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(10020, false));
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0][0], server_packets::opcodes::ACTION_FAIL);
}

/// A Broadcasting Tower spectator is action-blocked (`setObserving` →
/// `setBlockActions`), and `useMagic` asks `hasBlockActions()` before
/// `_observerMode`: `ActionFailed` alone.
#[test]
fn a_tower_spectator_cannot_cast() {
    let (mut world, mut rx) = two_players();
    world.objects.add_components(
        &A,
        data::model::components::player::Observing {
            return_pos: (0, 0, 0),
        },
    );
    drain(&mut rx);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0][0], server_packets::opcodes::ACTION_FAIL);
    assert!(!world.objects.has_component::<Casting>(&A));
}

/// An Olympiad spectator is not blocked, so `useMagic` gets as far as
/// `_observerMode`: "Observers cannot participate.", then `ActionFailed`.
#[test]
fn an_olympiad_spectator_cannot_cast_and_is_told_so() {
    let (mut world, mut rx) = two_players();
    world.objects.add_components(
        &A,
        data::model::components::player::OlympiadObserver {
            return_pos: (0, 0, 0),
            arena: 0,
        },
    );
    drain(&mut rx);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    let out = drain(&mut rx);
    assert_eq!(out.len(), 2);
    assert_eq!(
        sysmsg_id(&out[0]),
        Some(sm_ids::OBSERVERS_CANNOT_PARTICIPATE)
    );
    assert_eq!(out[1][0], server_packets::opcodes::ACTION_FAIL);
    assert!(!world.objects.has_component::<Casting>(&A));
}

/// `canDuel`'s refusals the port lacked: a jailed player, a cursed weapon,
/// a mount.
#[test]
fn can_duel_refuses_jail_cursed_weapons_and_mounts() {
    use crate::game_loop::combat::duel::can_duel;
    let (mut world, _rx) = two_players();
    let full = |world: &mut World| {
        let v = world.objects.get_component_mut::<Vitals>(&A).unwrap();
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    };
    full(&mut world);
    assert_eq!(can_duel(&world, A), Ok(()));

    player_mut(&mut world, A).jailed = true;
    assert_eq!(
        can_duel(&world, A),
        Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_BATTLE)
    );
    player_mut(&mut world, A).jailed = false;

    player_mut(&mut world, A).cursed_weapon_equipped_id = 8190;
    assert_eq!(
        can_duel(&world, A),
        Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_IN_A_CHAOTIC_OR_PURPLE_STATE)
    );
    player_mut(&mut world, A).cursed_weapon_equipped_id = 0;

    player_mut(&mut world, A).mount_type = 1;
    assert_eq!(
        can_duel(&world, A),
        Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_RIDING_A_BOAT_FENRIR_OR_STRIDER)
    );
}

/// `setMount`'s STRIDER arm: a noble rider gets Strider Siege Assault (325)
/// for the ride; the dismount takes it back (J).
#[test]
fn a_noble_on_a_strider_gets_siege_assault_for_the_ride() {
    use data::model::components::skills::OptionSkills;
    let (mut world, _rx) = two_players();
    player_mut(&mut world, A).is_noble = true;
    assert!(crate::game_loop::admin::mounts::mount(
        &mut world, A, 12526, 1, false
    ));
    assert_eq!(
        world
            .objects
            .get_component::<OptionSkills>(&A)
            .unwrap()
            .0
            .get(&325),
        Some(&1)
    );
    crate::game_loop::admin::mounts::dismount(&mut world, A);
    assert!(
        !world
            .objects
            .get_component::<OptionSkills>(&A)
            .unwrap()
            .0
            .contains_key(&325)
    );
}
