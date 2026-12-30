//! `RequestActionUse` — the `ActionData.xml` handler table and the two
//! handlers this slice ported, `SocialAction` and `RunWalk`.
//!
//! The bug these guard against is a *silence*: the dispatch used to be an
//! allow-list of seven ids, so an emote or a `/walk` produced no packet, no
//! message and no log line. Every assertion here is therefore about something
//! reaching the wire — an emote that broadcasts nothing looks exactly like the
//! old behaviour.

use super::*;
use crate::game_loop::client::actions;
use data::action_data::ActionData;
use data::model::components::stats::Speeds;
use network::server_packets::opcodes;

const DIST: &str = data::DIST_GAME;

/// `ActionData.xml` id 12 → `SocialAction` option 2 (`/socialhello`).
const ACTION_HELLO: i32 = 12;
const SOCIAL_HELLO: i32 = 2;
/// `ActionData.xml` id 1 → `RunWalk`.
const ACTION_RUN_WALK: i32 = 1;

fn press(world: &mut World, client_id: u32, action_id: i32) {
    send(
        world,
        client_id,
        cop::REQUEST_ACTION_USE,
        action_use_body(action_id),
    );
}

fn insert_hello(world: &mut World) {
    world
        .data
        .action_data
        .insert_row_for_test(ACTION_HELLO, "SocialAction", SOCIAL_HELLO);
}

/// The social id a `SocialAction` packet carries, if that is what this is.
fn social_id_of(packet: &[u8]) -> Option<i32> {
    (packet[0] == opcodes::SOCIAL_ACTION).then(|| {
        let mut r = commons::network::PacketReader::new(&packet[1..]);
        let _object_id = r.read_i32().unwrap();
        r.read_i32().unwrap()
    })
}

// ---------------------------------------------------------------------------
// SocialAction
// ---------------------------------------------------------------------------

/// An emote reaches **both** the actor and the bystanders — Java's
/// `broadcastPacket(packet)` defaults to `includeSelf = true`, so a player who
/// bows sees themselves bow.
#[test]
fn an_emote_broadcasts_to_the_actor_and_the_bystanders() {
    let (mut world, ..) = test_world();
    insert_hello(&mut world);
    let mut actor_rx = ingame_player(&mut world, 1, 7001, 0, 0, 0);
    let mut bystander_rx = ingame_player(&mut world, 2, 7002, 100, 0, 0);
    drain(&mut actor_rx);
    drain(&mut bystander_rx);

    press(&mut world, 1, ACTION_HELLO);

    assert_eq!(
        drain(&mut actor_rx).iter().find_map(|p| social_id_of(p)),
        Some(SOCIAL_HELLO),
        "the actor sees their own emote"
    );
    assert_eq!(
        drain(&mut bystander_rx)
            .iter()
            .find_map(|p| social_id_of(p)),
        Some(SOCIAL_HELLO),
        "and so does everyone nearby"
    );
}

/// `Player.canMakeSocialAction()` wants an idle player: one on the move is
/// refused silently. A dead one is refused before the handler is even reached
/// (`RequestActionUse.runImpl`'s first guard), and gets `ActionFailed` for it;
/// the old dispatcher returned without that packet.
#[test]
fn an_emote_is_refused_to_the_moving_and_the_dead() {
    for dead in [false, true] {
        let (mut world, ..) = test_world();
        insert_hello(&mut world);
        let mut rx = ingame_player(&mut world, 1, 7003, 0, 0, 0);
        if dead {
            let v = world.vitals_mut(7003);
            v.cur_hp = 0.0;
            v.dead = true;
        } else {
            let s = world.comp_mut::<Speeds>(7003);
            s.run_spd = 100.0;
            s.running = true;
            handle_move_to_location(&mut world, 1, &move_body((1000, 0, 0), (0, 0, 0), 1));
            assert!(
                world.objects.has_component::<Movement>(&7003),
                "the fixture has to actually be moving or the test proves nothing"
            );
        }
        drain(&mut rx);

        press(&mut world, 1, ACTION_HELLO);

        let packets = drain(&mut rx);
        assert!(
            packets.iter().all(|p| social_id_of(p).is_none()),
            "no emote; dead: {dead}"
        );
        assert!(
            !dead || has_opcode(&packets, opcodes::ACTION_FAIL),
            "Java answers the guard with ActionFailed"
        );
    }
}

// ---------------------------------------------------------------------------
// RunWalk
// ---------------------------------------------------------------------------

/// `RunWalk` toggles the gait, and `Creature.setRunning` broadcasts
/// `ChangeMoveType` so the client animates the change. Players spawn running,
/// so the first press walks them. The movement maths reads the same flag
/// (`Speeds::move_speed`), or the toggle would be a cosmetic packet.
#[test]
fn run_walk_toggles_the_gait_and_broadcasts_it() {
    let (mut world, ..) = test_world();
    world
        .data
        .action_data
        .insert_row_for_test(ACTION_RUN_WALK, "RunWalk", 0);
    let mut rx = ingame_player(&mut world, 1, 7005, 0, 0, 0);
    let s = world.comp_mut::<Speeds>(7005);
    s.run_spd = 120.0;
    s.walk_spd = 50.0;
    let gait = |w: &World| {
        let s = w.comp::<Speeds>(7005);
        (s.running, s.move_speed())
    };
    assert_eq!(gait(&world), (true, 120.0), "players spawn running");
    drain(&mut rx);

    for (press_no, expected) in [(1, (false, 50.0)), (2, (true, 120.0))] {
        press(&mut world, 1, ACTION_RUN_WALK);
        assert_eq!(gait(&world), expected, "press {press_no}");
        assert!(
            has_opcode(&drain(&mut rx), opcodes::CHANGE_MOVE_TYPE),
            "press {press_no}: the client is told"
        );
    }
}

// ---------------------------------------------------------------------------
// The table itself
// ---------------------------------------------------------------------------

/// Guard: every option the shipped `SocialAction` rows carry has an arm in the
/// handler (an unknown one warns instead of playing), and the id the code
/// hard-codes for sitting is the `SitStand` row.
#[test]
fn the_shipped_action_rows_match_the_hard_coded_ones() {
    let data = ActionData::load_from(DIST);
    for &id in data.action_ids() {
        let row = data.row(id).expect("listed");
        if row.handler == "SocialAction" {
            assert!(
                matches!(row.option, 2..=18 | 28..=30),
                "action {id}: option {}",
                row.option
            );
        }
    }
    assert_eq!(
        data.row(actions::action::SIT_STAND)
            .map(|r| r.handler.as_str()),
        Some("SitStand")
    );
}

/// `SocialAction.useAction`: options 2-15 and 28-30 play the emote of their
/// own number, and 30 (Show Off) alone re-sends the character's info. An
/// option Java has no case for plays nothing.
#[test]
fn every_plain_emote_plays_its_own_number() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 7008, 0, 0, 0);
    for option in (2..=15).chain(28..=31) {
        world
            .data
            .action_data
            .insert_row_for_test(ACTION_HELLO, "SocialAction", option);
        drain(&mut rx);

        press(&mut world, 1, ACTION_HELLO);

        let out = drain(&mut rx);
        let played: Vec<i32> = out.iter().filter_map(|p| social_id_of(p)).collect();
        let expected = if option == 31 { vec![] } else { vec![option] };
        assert_eq!(played, expected, "option {option}");
        assert_eq!(
            out.iter()
                .any(|p| p[0] == network::user_info::OPCODE_USER_INFO),
            option == 30,
            "option {option}"
        );
    }
}

// ---------------------------------------------------------------------------
// TacticalSignUse / TacticalSignTarget
// ---------------------------------------------------------------------------

/// `ActionData.xml` ids 78..=81 → `TacticalSignUse` options 1..=4, and 82..=85
/// → `TacticalSignTarget`. The tests press the first of each family and one
/// more.
const ACTION_SIGN_1: i32 = 78;
const ACTION_SIGN_2: i32 = 79;
const ACTION_TARGET_SIGN_1: i32 = 82;

/// Register the rows the tactical tests press, mirroring the dist.
fn insert_tactical_rows(world: &mut World) {
    world
        .data
        .action_data
        .insert_row_for_test(ACTION_SIGN_1, "TacticalSignUse", 1);
    world
        .data
        .action_data
        .insert_row_for_test(ACTION_SIGN_2, "TacticalSignUse", 2);
    world
        .data
        .action_data
        .insert_row_for_test(ACTION_TARGET_SIGN_1, "TacticalSignTarget", 1);
}

/// The `(target, token)` pair of an `ExTacticalSign` (0xFE:0x100), if that is
/// what this packet is.
fn tactical_sign_of(pkt: &[u8]) -> Option<(i32, i32)> {
    (pkt[0] == opcodes::EX
        && pkt.len() >= 11
        && i16::from_le_bytes([pkt[1], pkt[2]]) == opcodes::EX_TACTICAL_SIGN)
        .then(|| {
            let mut r = commons::network::PacketReader::new(&pkt[3..]);
            (r.read_i32().unwrap(), r.read_i32().unwrap())
        })
}

fn tactical_signs_in(pkts: &[Vec<u8>]) -> Vec<(i32, i32)> {
    pkts.iter().filter_map(|p| tactical_sign_of(p)).collect()
}

fn signs_of(world: &World, party_id: u32) -> Vec<(i32, i32)> {
    world.parties[&party_id]
        .tactical_signs
        .iter()
        .map(|(&k, &v)| (k, v))
        .collect()
}

/// A sign is party state: a press marks the target for every member, not just
/// the presser (Java broadcasts to `_members`), and placing it is announced
/// (`$c1 used $s3 on $c2`) while lifting it is silent. The same star again is
/// a toggle, a star moved to someone else clears the old wearer first (or the
/// client is left with two stars for one token), and a creature wears one sign
/// at a time (`_tacticalSigns.values().remove(target)`).
#[test]
fn a_tactical_sign_marks_the_target_for_the_whole_party() {
    const ME: i32 = 7301;
    const MATE: i32 = 7302;
    const THIRD: i32 = 7303;
    let (mut world, ..) = test_world();
    insert_tactical_rows(&mut world);
    let mut a_rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, MATE, 100, 0, 0);
    let _c_rx = ingame_player(&mut world, 3, THIRD, 200, 0, 0);
    let party = make_party(&mut world, &[ME, MATE, THIRD], LootRule::FindersKeepers);

    for (case, target, action, sent, signs) in [
        (
            "placed",
            MATE,
            ACTION_SIGN_1,
            vec![(MATE, 1)],
            vec![(1, MATE)],
        ),
        // Token 0 is how a marker is taken off.
        ("lifted", MATE, ACTION_SIGN_1, vec![(MATE, 0)], vec![]),
        (
            "placed anew",
            MATE,
            ACTION_SIGN_1,
            vec![(MATE, 1)],
            vec![(1, MATE)],
        ),
        (
            "moved",
            THIRD,
            ACTION_SIGN_1,
            vec![(MATE, 0), (THIRD, 1)],
            vec![(1, THIRD)],
        ),
        // No clear packet: the new token overwrites the marker.
        (
            "replaced",
            THIRD,
            ACTION_SIGN_2,
            vec![(THIRD, 2)],
            vec![(2, THIRD)],
        ),
        // A player is a Creature, which is all `TacticalSignUse` checks.
        (
            "on the presser",
            ME,
            ACTION_SIGN_1,
            vec![(ME, 1)],
            vec![(1, ME), (2, THIRD)],
        ),
    ] {
        world.objects.add_components(&ME, TargetRef(Some(target)));
        drain(&mut a_rx);
        drain(&mut b_rx);

        press(&mut world, 1, action);

        let placed = case != "lifted";
        for (who, rx) in [("presser", &mut a_rx), ("member", &mut b_rx)] {
            let out = drain(rx);
            assert_eq!(tactical_signs_in(&out), sent, "{case}: {who}");
            assert_eq!(
                has_system_message(&out, server_packets::sm_ids::C1_USED_S3_ON_C2),
                placed,
                "{case}: {who}"
            );
        }
        let mut now = signs_of(&world, party);
        now.sort_unstable();
        assert_eq!(now, signs, "{case}");
    }
}

/// **The reported case.** A player with no party presses a star and nothing
/// appears — because tactical signs are party state and Java's handler bails
/// with a bare `ActionFailed` before touching anything. Worth pinning: the
/// port used to fail here for a different reason (no handler at all), and the
/// two are indistinguishable from the client.
#[test]
fn a_solo_player_pressing_a_star_gets_nothing() {
    let (mut world, ..) = test_world();
    insert_tactical_rows(&mut world);
    let mut a_rx = ingame_player(&mut world, 1, 7341, 0, 0, 0);
    world.objects.add_components(&7341, TargetRef(Some(7341)));
    drain(&mut a_rx);

    press(&mut world, 1, ACTION_SIGN_1);

    let a = drain(&mut a_rx);
    assert!(
        tactical_signs_in(&a).is_empty(),
        "no marker without a party"
    );
    assert!(
        a.iter()
            .any(|p| p[0] == server_packets::opcodes::ACTION_FAIL),
        "Java answers ActionFailed rather than saying why"
    );
}

/// The recall half: `/targettacticalsign1` selects whoever wears sign 1. An
/// unused sign recalls nothing, and says nothing: Java returns on a null map
/// entry without a packet.
#[test]
fn the_recall_action_selects_the_signed_creature() {
    let (mut world, ..) = test_world();
    insert_tactical_rows(&mut world);
    let _a_rx = ingame_player(&mut world, 1, 7361, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 7362, 100, 0, 0);
    let _c_rx = ingame_player(&mut world, 3, 7363, 200, 0, 0);
    make_party(&mut world, &[7361, 7362, 7363], LootRule::FindersKeepers);
    world.objects.add_components(&7362, TargetRef(None));
    let target = |world: &World| world.comp::<TargetRef>(7362).0;

    drain(&mut b_rx);
    press(&mut world, 2, ACTION_TARGET_SIGN_1);
    assert_eq!(target(&world), None);
    assert!(drain(&mut b_rx).is_empty(), "and nothing is sent");

    world.objects.add_components(&7361, TargetRef(Some(7363)));
    press(&mut world, 1, ACTION_SIGN_1);
    press(&mut world, 2, ACTION_TARGET_SIGN_1);
    assert_eq!(target(&world), Some(7363), "now B's target");
}

/// The signs belong to the party, so a latecomer is handed the ones already
/// set, and someone who leaves has their markers wiped — while the party keeps
/// them for whoever stays (`applyTacticalSigns(player, remove)`).
#[test]
fn signs_follow_party_membership_in_and_out() {
    let (mut world, ..) = test_world();
    insert_tactical_rows(&mut world);
    let _a_rx = ingame_player(&mut world, 1, 7381, 0, 0, 0);
    let _b_rx = ingame_player(&mut world, 2, 7382, 100, 0, 0);
    let mut c_rx = ingame_player(&mut world, 3, 7383, 200, 0, 0);
    let party = make_party(&mut world, &[7381, 7382], LootRule::FindersKeepers);
    world.objects.add_components(&7381, TargetRef(Some(7382)));
    press(&mut world, 1, ACTION_SIGN_1);
    drain(&mut c_rx);

    crate::game_loop::party::add_party_member(&mut world, party, 7383);
    assert_eq!(
        tactical_signs_in(&drain(&mut c_rx)),
        vec![(7382, 1)],
        "the joiner is caught up on the markers already out"
    );

    crate::game_loop::party::remove_party_member(
        &mut world,
        party,
        7383,
        crate::game_loop::party::LeaveType::Left,
    );
    assert_eq!(
        tactical_signs_in(&drain(&mut c_rx)),
        vec![(7382, 0)],
        "and loses them on the way out"
    );
    assert_eq!(
        signs_of(&world, party),
        vec![(1, 7382)],
        "the party keeps the sign itself"
    );
}

// ---------------------------------------------------------------------------
// InstanceZoneInfo, TeleportBookmark (round 7)
// ---------------------------------------------------------------------------

/// `/instancezone` from the action bar (`ActionData.xml` id 90 →
/// `InstanceZoneInfo`): `ExInzoneWaiting(player, false)`, the window shown.
#[test]
fn the_instance_zone_action_opens_the_inzone_waiting_window() {
    let (mut world, ..) = test_world();
    world.data.action_data = ActionData::load_from(DIST).into();
    let mut rx = ingame_player(&mut world, 1, 7004, 0, 0, 0);
    drain(&mut rx);

    press(&mut world, 1, 90);

    let out = drain(&mut rx);
    let pkt = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_INZONE_WAITING_INFO))
        .expect("ExInzoneWaiting");
    assert_eq!(pkt[3], 1, "hide = false: the window is shown");
}

/// `/myteleport` (`ActionData.xml` id 64 → `TeleportBookmark`): Java's
/// handler body is empty, so the server answers nothing at all.
#[test]
fn the_teleport_bookmark_action_sends_nothing() {
    let (mut world, ..) = test_world();
    world.data.action_data = ActionData::load_from(DIST).into();
    assert_eq!(
        world.data.action_data.row(64).map(|r| r.handler.as_str()),
        Some("TeleportBookmark")
    );
    let mut rx = ingame_player(&mut world, 1, 7005, 0, 0, 0);
    drain(&mut rx);

    press(&mut world, 1, 64);

    assert!(drain(&mut rx).is_empty(), "no packet for My Teleports");
}
