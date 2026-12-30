//! Round 17, model batch 19: the duel lifecycle (`Duel`), cursed weapon
//! drops (`CursedWeapon`), macros and shortcuts, petition ids, and the chat
//! ban visual (`PunishmentTask`).

use super::*;
use crate::game_loop::combat::duel;
use data::model::components::social::DuelRef;
use network::server_packets::{opcodes, sm_ids};

const A: i32 = 2101;
const B: i32 = 2102;

/// Two healthy players 100 apart, A challenging B; B accepts.
fn accepted_duel(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let a = ingame_caster(world, 1, A, 0, 0);
    let b = ingame_caster(world, 2, B, 100, 0);
    for oid in [A, B] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    let mut w = PacketWriter::new();
    w.write_string(&format!("P{B}"));
    w.write_i32(0);
    duel::handle_request_duel_start(world, 1, &w.into_bytes());
    let mut w = PacketWriter::new();
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(1);
    duel::handle_request_duel_answer(world, 2, &w.into_bytes());
    (a, b)
}

fn begins_count(pkts: &[Vec<u8>]) -> usize {
    ids_after_opcode(pkts, opcodes::SYSTEM_MESSAGE)
        .into_iter()
        .filter(|&id| id == sm_ids::THE_DUEL_WILL_BEGIN_IN_S1_SEC)
        .count()
}

fn position_of(pkts: &[Vec<u8>], want: impl Fn(&[u8]) -> bool) -> Option<usize> {
    pkts.iter().position(|p| want(p))
}

/// `ScheduleStartDuelTask`: the first step runs 3 s after the accept, count 4
/// is silent and saves the conditions, then 20 s pass before "3 sec" — for a
/// 1v1 too.
#[test]
fn the_1v1_countdown_waits_3_then_20_seconds_and_is_silent_at_4() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = accepted_duel(&mut world);
    drain(&mut oa);
    let id = *world.duels.keys().next().unwrap();

    advance_ticks(&mut world, 29);
    assert_eq!(world.duels[&id].countdown, 5, "nothing before 3 s");
    // HP moved before the conditions are saved is what comes back.
    world
        .objects
        .get_component_mut::<Vitals>(&A)
        .unwrap()
        .cur_hp = 77.0;
    advance_ticks(&mut world, 1);
    assert_eq!(world.duels[&id].countdown, 4);
    assert_eq!(world.duels[&id].snapshot[0].0, 77.0, "saved at count 4");
    assert_eq!(begins_count(&drain(&mut oa)), 0, "count 4 is silent");

    advance_ticks(&mut world, 199);
    assert_eq!(world.duels[&id].countdown, 4, "the 20 s wait");
    advance_ticks(&mut world, 1);
    assert_eq!(begins_count(&drain(&mut oa)), 1, "3 sec");
    advance_ticks(&mut world, 30);
    let pkts = drain(&mut oa);
    assert_eq!(begins_count(&pkts), 2, "2 and 1 sec");
    assert!(has_sm(&pkts, sm_ids::LET_THE_DUEL_BEGIN));
    assert!(world.duels[&id].ends_at_tick > 0, "the duel is live");
    // Team aura on: A blue, B red.
    let team = |oid| world.objects.get_component::<Player>(&oid).unwrap().team;
    assert_eq!((team(A), team(B)), (1, 2));
}

/// A decided duel: the loser kneels at the next check, the end comes 5 s
/// later, and the result message goes out before `ExDuelEnd`.
#[test]
fn a_win_kneels_then_ends_with_the_message_before_ex_duel_end() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = accepted_duel(&mut world);
    advance_ticks(&mut world, 260);
    drain(&mut oa);
    assert!(duel::duel_lethal_guard(&mut world, B, 1e9));

    advance_ticks(&mut world, 11);
    let pkts = drain(&mut oa);
    assert!(
        pkts.iter().any(|p| p[0] == opcodes::SOCIAL_ACTION
            && i32::from_le_bytes(p[1..5].try_into().unwrap()) == B
            && i32::from_le_bytes(p[5..9].try_into().unwrap()) == 7),
        "B kneels"
    );
    assert_eq!(world.duels.len(), 1, "not ended yet");

    advance_ticks(&mut world, 50);
    assert!(world.duels.is_empty());
    let pkts = drain(&mut oa);
    let won = position_of(&pkts, |p| {
        p[0] == opcodes::SYSTEM_MESSAGE && sm_id(p) == sm_ids::C1_HAS_WON_THE_DUEL
    })
    .expect("result message");
    let end = position_of(&pkts, |p| is_ex(p, opcodes::EX_DUEL_END)).expect("ExDuelEnd");
    assert!(won < end, "message first");
    let team = |oid| world.objects.get_component::<Player>(&oid).unwrap().team;
    assert_eq!((team(A), team(B)), (0, 0), "aura off");
}

/// `doSurrender` marks the sides at once — the surrendering side takes no more
/// player damage — and the duel is decided at the next 1 s check.
#[test]
fn a_surrender_is_decided_at_the_next_check() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = accepted_duel(&mut world);
    advance_ticks(&mut world, 260);
    let id = *world.duels.keys().next().unwrap();

    duel::handle_request_duel_surrender(&mut world, 2);
    assert_eq!(world.duels[&id].winner_team, 1);
    assert!(world.duels[&id].finished.is_none(), "not yet decided");
    assert!(duel::player_hit_blocked(&mut world, B, A), "B is out");
    // A second surrender changes nothing.
    duel::handle_request_duel_surrender(&mut world, 1);
    assert_eq!(world.duels[&id].winner_team, 1);

    advance_ticks(&mut world, 11);
    assert!(matches!(
        world.duels[&id].finished,
        Some(duel::DuelResult::Win { winner: A, .. })
    ));
}

/// `CANCELED` restores nothing (`restorePlayerConditions(true)`).
#[test]
fn a_cancelled_duel_does_not_restore_vitals() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = accepted_duel(&mut world);
    advance_ticks(&mut world, 260);
    world
        .objects
        .get_component_mut::<Vitals>(&A)
        .unwrap()
        .cur_hp = 5.0;
    world.objects.get_component_mut::<Position>(&B).unwrap().x = 50_000;

    advance_ticks(&mut world, 11);
    assert!(world.duels.is_empty(), "cancelled at once");
    assert_eq!(
        world.objects.get_component::<Vitals>(&A).unwrap().cur_hp,
        5.0
    );
    assert!(!world.objects.has_component::<DuelRef>(&A));
}

/// `isDuelistInPvp(true)`: a PvP-flagged 1v1 duellist cancels the duel and
/// both are told why.
#[test]
fn a_pvp_flag_cancels_a_1v1() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = accepted_duel(&mut world);
    advance_ticks(&mut world, 260);
    drain(&mut oa);
    world.objects.add_components(
        &A,
        data::model::components::combat::PvpState {
            flag: 1,
            ..Default::default()
        },
    );

    advance_ticks(&mut world, 11);
    assert!(world.duels.is_empty());
    let pkts = drain(&mut oa);
    assert!(has_sm(&pkts, sm_ids::S1_2), "the PvP line");
    assert!(has_sm(&pkts, sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE));
}

/// Two two-man parties at war: A = 2201 + 2202, B = 2203 + 2204, accepted
/// and run to the start.
fn live_party_duel(world: &mut World) -> Vec<UnboundedReceiver<bytes::Bytes>> {
    live_party_duel_between(world, &[2201, 2202], &[2203, 2204])
}

/// [`live_party_duel`] between any two parties, each led by its first: they
/// stand 40 apart in the order given, as clients 1, 2, 3…
fn live_party_duel_between(
    world: &mut World,
    team_a: &[i32],
    team_b: &[i32],
) -> Vec<UnboundedReceiver<bytes::Bytes>> {
    let mut rxs = Vec::new();
    for (i, &oid) in team_a.iter().chain(team_b).enumerate() {
        rxs.push(ingame_caster(world, i as u32 + 1, oid, i as i32 * 40, 0));
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    make_party(world, team_a, LootRule::FindersKeepers);
    make_party(world, team_b, LootRule::FindersKeepers);
    let mut w = PacketWriter::new();
    w.write_string(&format!("P{}", team_b[0]));
    w.write_i32(1);
    duel::handle_request_duel_start(world, 1, &w.into_bytes());
    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(0);
    w.write_i32(1);
    duel::handle_request_duel_answer(world, team_a.len() as u32 + 1, &w.into_bytes());
    world.force_roll(0);
    advance_ticks(world, 259);
    for rx in &mut rxs {
        drain(rx);
    }
    advance_ticks(world, 1);
    rxs
}

/// The party `startDuel` sends each member the opponents' panels before
/// `ExDuelReady`/`ExDuelStart`, and paints the teams blue and red.
#[test]
fn party_duel_panels_come_before_ready() {
    let (mut world, _db, _l) = cast_test_world();
    let mut rxs = live_party_duel(&mut world);
    let pkts = drain(&mut rxs[1]);
    let panel = position_of(&pkts, |p| is_ex(p, opcodes::EX_DUEL_UPDATE_USER_INFO)).expect("panel");
    let ready = position_of(&pkts, |p| is_ex(p, opcodes::EX_DUEL_READY)).expect("ready");
    assert!(panel < ready);
    let team = |oid| world.objects.get_component::<Player>(&oid).unwrap().team;
    assert_eq!((team(2202), team(2204)), (1, 2));
}

/// `onRemoveFromParty`: a member who leaves his party mid-duel goes home and
/// out of the duel; the rest fight on.
#[test]
fn a_member_leaving_his_party_leaves_the_party_duel() {
    let (mut world, _db, _l) = cast_test_world();
    let _rxs = live_party_duel_between(&mut world, &[2201, 2202, 2205], &[2203, 2204]);
    let id = *world.duels.keys().next().unwrap();
    let party = world.objects.get_component::<PartyRef>(&2201).unwrap().0;
    crate::game_loop::party::remove_party_member(
        &mut world,
        party,
        2205,
        crate::game_loop::party::LeaveType::Left,
    );

    let team = |world: &World, oid| world.objects.get_component::<Player>(&oid).unwrap().team;
    assert!(!world.objects.has_component::<DuelRef>(&2205));
    assert_eq!(team(&world, 2205), 0);
    assert_eq!(
        world.objects.get_component::<Position>(&2205).unwrap().x,
        80,
        "back home"
    );
    // The next check of the duel finds nothing to end it for.
    advance_ticks(&mut world, 11);
    assert!(world.duels.contains_key(&id), "the rest fight on");
    for (oid, side) in [(2201, 1), (2202, 1), (2203, 2), (2204, 2)] {
        assert!(world.objects.has_component::<DuelRef>(&oid), "{oid}");
        assert_eq!(team(&world, oid), side, "{oid}");
    }
}

/// `onRemoveFromParty` of a leader: a party of two breaks up when one leaves,
/// so its leader is out as well, and the whole duel ends with everyone home.
#[test]
fn a_party_breaking_up_ends_the_party_duel() {
    let (mut world, _db, _l) = cast_test_world();
    let _rxs = live_party_duel(&mut world);
    let id = *world.duels.keys().next().unwrap();
    let party = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&2201)
        .unwrap()
        .0;
    // Two members: the leave disbands the party, both leave — 2201 is the
    // leader, so the whole duel ends with no result.
    crate::game_loop::party::remove_party_member(
        &mut world,
        party,
        2202,
        crate::game_loop::party::LeaveType::Left,
    );
    assert!(!world.duels.contains_key(&id), "the leader's leave ends it");
    for (oid, x) in [(2201, 0), (2202, 40), (2203, 80), (2204, 120)] {
        assert!(!world.objects.has_component::<DuelRef>(&oid), "{oid}");
        assert_eq!(
            world.objects.get_component::<Position>(&oid).unwrap().x,
            x,
            "{oid} back home"
        );
        assert_eq!(world.objects.get_component::<Player>(&oid).unwrap().team, 0);
    }
}

// ---------------------------------------------------------------------------
// Cursed weapons
// ---------------------------------------------------------------------------

const MONSTER: i32 = 0x0400_0100;
const ZARICHE: i32 = 8190;

fn cursed_world(world: &mut World) {
    world.data.root = data::DIST_GAME.to_string();
    world.data.cursed_weapons = data::CursedWeaponData::load_from(data::DIST_GAME).into();
    world.cursed_weapons = crate::game_loop::items::cursed_weapon::from_config(&world.data);
}

/// Java's `checkDrop` excludes only defenders, guards, grand bosses, feedable
/// beasts and fort commanders: a raid boss rolls like any monster.
#[test]
fn a_raid_boss_may_drop_a_cursed_weapon() {
    let (mut world, _db, _db_rx, _l) = test_world();
    cursed_world(&mut world);
    let _k = ingame_player_access(&mut world, 1, 6201, 0);
    add_test_npc(&mut world, MONSTER, 900003, "RaidBoss", 60, 500, 600, 0);
    world.force_roll(0);
    crate::game_loop::items::cursed_weapon::on_monster_killed(&mut world, MONSTER, 6201);
    assert!(world.cursed_weapons.iter().any(|c| c.is_dropped));
}

/// `attackable.dropItem(player, …)`: the drop is the looter's for 15 s; a
/// stranger's pickup fails with Java's message and leaves it lying. After
/// that it is his.
#[test]
fn a_dropped_cursed_weapon_is_the_looters_for_15_seconds() {
    let (mut world, _db, _db_rx, _l) = test_world();
    cursed_world(&mut world);
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id: ZARICHE,
            name: "Zariche".into(),
            kind: data::item_data::kinds::ItemKind::Weapon,
            body_part: data::item_data::SLOT_R_HAND,
            ..data::item_data::template::ItemTemplate::for_test()
        });
    world.id_pool = 0x3000_0000..0x3000_0100; // the wielded item's oid
    let _k = ingame_player_access(&mut world, 1, 6201, 0);
    let mut stranger = ingame_player_access(&mut world, 2, 6202, 0);
    add_test_npc(&mut world, MONSTER, 900001, "Monster", 20, 500, 600, 0);
    world.force_roll(0);
    crate::game_loop::items::cursed_weapon::on_monster_killed(&mut world, MONSTER, 6201);
    let idx = world
        .cursed_weapons
        .iter()
        .position(|c| c.item_id == ZARICHE)
        .unwrap();
    let ground = world.cursed_weapons[idx].dropped_item_oid;
    let wielded = |world: &World| {
        world
            .objects
            .get_component::<Player>(&6202)
            .unwrap()
            .cursed_weapon_equipped_id
    };

    // At once, and in the last tick of the 15 s.
    for wait in [0, 149] {
        advance_ticks(&mut world, wait);
        drain(&mut stranger);
        crate::game_loop::items::ground_items::pickup_ground_item(&mut world, 2, 6202, ground);
        assert!(world.cursed_weapons[idx].is_dropped, "still on the ground");
        assert!(has_sm(
            &drain(&mut stranger),
            sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1
        ));
        assert_eq!(wielded(&world), 0);
    }

    advance_ticks(&mut world, 1);
    crate::game_loop::items::ground_items::pickup_ground_item(&mut world, 2, 6202, ground);
    assert!(!world.cursed_weapons[idx].is_dropped);
    assert_eq!(wielded(&world), ZARICHE, "anyone's after 15 s");
}

// ---------------------------------------------------------------------------
// Macros, shortcuts
// ---------------------------------------------------------------------------

/// `setLength(255)` counts characters: a long command list of multi-byte
/// text is cut at 255 characters instead of panicking inside one.
#[test]
fn macro_commands_are_cut_at_255_characters() {
    use data::model::shortcut::{MacroCmd, MacroType, encode_commands};
    let cmd = MacroCmd {
        entry: 0,
        kind: MacroType::Text,
        d1: 0,
        d2: 0,
        cmd: "Привет".repeat(60),
    };
    let s = encode_commands(&[cmd]);
    assert_eq!(s.chars().count(), 255);
}

/// `Player.removeSkill`'s cascade runs `deleteShortcut` per slot: every slot
/// of that skill goes, with one `ShortcutInit` each; another skill's stays.
#[test]
fn removing_a_skill_resends_the_panel_per_slot() {
    use data::model::components::player::Shortcuts;
    use data::model::shortcut::{Shortcut, ShortcutType};
    let (mut world, _db, _l) = cast_test_world();
    let mut rx = ingame_caster(&mut world, 1, A, 0, 0);
    for (slot, id) in [(0, 1177), (1, 1177), (2, 1015)] {
        world
            .objects
            .get_component_mut::<Shortcuts>(&A)
            .unwrap()
            .put(Shortcut {
                slot,
                page: 0,
                kind: ShortcutType::Skill,
                id,
                level: 1,
                sub_level: 0,
                character_type: 1,
                shared_reuse_group: -1,
            });
    }
    drain(&mut rx);
    crate::game_loop::client::shortcuts::remove_skill_shortcuts(&mut world, A, 1177);
    assert_eq!(drain_count(&mut rx, opcodes::SHORT_CUT_INIT), 2);
    let left: Vec<(i32, i32)> = player_shortcuts(&world, A)
        .iter()
        .map(|sc| (sc.slot, sc.id))
        .collect();
    assert_eq!(left, [(2, 1015)]);
}

// ---------------------------------------------------------------------------
// Petitions, punishments
// ---------------------------------------------------------------------------

/// `new Petition` draws `IdManager.getNextId()`: the receipt number is an
/// object id from the shared pool.
#[test]
fn a_petition_id_comes_from_the_object_id_pool() {
    let (mut world, _db, _l) = cast_test_world();
    world.id_pool = 0x2100_0000..0x2100_0100;
    let _a = ingame_caster(&mut world, 1, A, 0, 0);
    let _b = ingame_caster(&mut world, 2, B, 0, 0);
    crate::game_loop::moderation::petition::force_petition(&mut world, A, B, "help");
    assert!(
        world
            .petitions
            .pending
            .keys()
            .chain(world.petitions.completed.keys())
            .any(|&id| id == 0x2100_0000)
    );
}

fn has_no_chat_visual(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::player::AdminVisuals>(&oid)
        .is_some_and(|v| v.0.contains(&68))
}

/// `EnterWorld` lights `NO_CHAT` 5.5 s after a chat-banned login, and
/// `PunishmentTask.onEnd` puts it out.
#[test]
fn a_chat_ban_shows_no_chat_after_login_until_it_ends() {
    use crate::game_loop::moderation::punishment;
    use data::model::punishment::{PunishmentAffect, PunishmentType};
    let (mut world, _db, _l) = cast_test_world();
    let _a = ingame_caster(&mut world, 1, A, 0, 0);
    assert!(punishment::start_punishment(
        &mut world,
        A.to_string(),
        PunishmentAffect::Character,
        PunishmentType::ChatBan,
        0,
        "test".into(),
        "GM".into(),
    ));
    punishment::on_enter_world(&mut world, 1, A);
    advance_ticks(&mut world, 54);
    assert!(!has_no_chat_visual(&world, A), "not before 5.5 s");
    advance_ticks(&mut world, 1);
    assert!(has_no_chat_visual(&world, A));

    assert!(punishment::stop_punishment(
        &mut world,
        &A.to_string(),
        PunishmentAffect::Character,
        PunishmentType::ChatBan,
    ));
    assert!(!has_no_chat_visual(&world, A));
}
