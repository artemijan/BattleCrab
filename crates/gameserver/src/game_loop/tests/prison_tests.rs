//! The Underground Labyrinth prison: sentencing at a kill and at select,
//! the zone, the sentence's beat, the release, the donation, the guide and
//! the shutdown's rows.

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::db::PrisonerRow;
use crate::game_loop::character::{inventory, prison};
use crate::model::Player;
use crate::model::components::player::{PrisonSentenceTask, PrisonerInfo};
use crate::network::server_packets::{opcodes, sm_ids};

const PLAYER: i32 = 4501;
const LABYRINTH_POINT: (i32, i32, i32) = (-77371, -46372, -11499);

fn prison_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x5000_0000..0x5000_0100;
    world.cfg.prison.enabled = true;
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    (world, rx)
}

fn set_pk(world: &mut World, reputation: i32, pk_kills: i32) {
    let p = world.objects.get_component_mut::<Player>(&PLAYER).unwrap();
    p.reputation = reputation;
    p.pk_kills = pk_kills;
}

fn info(world: &World) -> crate::model::components::player::Prisoner {
    world
        .objects
        .get_component::<PrisonerInfo>(&PLAYER)
        .unwrap()
        .0
}

fn pos(world: &World) -> (i32, i32, i32) {
    crate::game_loop::space::position::pos_of(world, PLAYER).unwrap()
}

fn near(at: (i32, i32, i32), to: (i32, i32, i32), offset: i32) -> bool {
    (at.0 - to.0).abs() <= offset && (at.1 - to.1).abs() <= offset
}

fn texts(out: &[Vec<u8>]) -> Vec<String> {
    out.iter().filter_map(|p| system_message_text(p)).collect()
}

#[test]
fn a_kill_past_the_reputation_sentences_to_zone_one() {
    let (mut world, mut rx) = prison_world();
    set_pk(&mut world, -150_000, 0);
    prison::on_pk(&mut world, PLAYER);
    let held = info(&world);
    assert_eq!(
        (held.char_id, held.zone_id, held.time_spent),
        (PLAYER, 1, 0)
    );
    assert_eq!(held.sentence_time, 1440 * 60_000);
    assert_eq!(held.donation, Some((ADENA_ID, 1_000_000_000)));
    assert_eq!(world.prisoners.get(&PLAYER), Some(&held));
    assert!(prison::is_prisoner(&world, PLAYER));
    assert!(near(pos(&world), world.cfg.prison.entrance_zone1, 250));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOUR_REPUTATION_HAS_REACHED_S1_YOU_LL_BE_TELEPORTED_TO_THE_UNDERGROUND_LABYRINTH
    ));
}

#[test]
fn the_pk_count_sentences_again_and_the_later_wins() {
    let (mut world, mut rx) = prison_world();
    set_pk(&mut world, -150_000, 50);
    prison::on_pk(&mut world, PLAYER);
    assert_eq!(info(&world).zone_id, 2);
    assert_eq!(info(&world).sentence_time, 4320 * 60_000);
    assert_eq!(info(&world).donation, Some((ADENA_ID, 1_500_000_000)));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOUR_REPUTATION_HAS_REACHED_S1_YOU_LL_BE_TELEPORTED_TO_THE_UNDERGROUND_LABYRINTH
    ));
    assert!(has_sm(
        &out,
        sm_ids::YOUR_REPUTATION_HAS_REACHED_S1_OR_YOUR_PK_COUNTER_IS_S2_OR_LESS_SO_YOU_ARE_TELEPORTED_TO_THE_UNDERGROUND_LABYRINTH
    ));
}

#[test]
fn a_first_pk_is_warned_and_a_second_sentenced() {
    let (mut world, mut rx) = prison_world();
    // A kill reads "more than" PKsForZone1; the sentencing "at least".
    set_pk(&mut world, -720, 1);
    prison::on_pk(&mut world, PLAYER);
    assert!(!prison::is_prisoner(&world, PLAYER));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::IF_YOUR_REPUTATION_REACHES_S1_OR_YOUR_PK_COUNTER_IS_S2_OR_LESS_YOU_WILL_BE_TELEPORTED_TO_THE_UNDERGROUND_LABYRINTH
    ));
    set_pk(&mut world, -1800, 2);
    prison::on_pk(&mut world, PLAYER);
    assert_eq!(info(&world).zone_id, 1);
    // Off: nothing.
    let (mut world, mut rx) = prison_world();
    world.cfg.prison.enabled = false;
    set_pk(&mut world, -150_000, 60);
    prison::on_pk(&mut world, PLAYER);
    assert!(!prison::is_prisoner(&world, PLAYER));
    assert!(drain(&mut rx).is_empty());
}

#[test]
fn the_kill_itself_sentences_through_the_karma_branch() {
    let (mut world, _rx) = prison_world();
    const VICTIM: i32 = 4502;
    let _v = ingame_player(&mut world, 2, VICTIM, 78050, 148000, -3500);
    set_pk(&mut world, 0, 1);
    crate::game_loop::combat::pvp::on_kill_update_pvp_reputation(&mut world, PLAYER, VICTIM);
    let p = world.objects.get_component::<Player>(&PLAYER).unwrap();
    assert_eq!(p.pk_kills, 2);
    assert!(prison::is_prisoner(&world, PLAYER));
}

#[test]
fn entering_the_zone_starts_the_sentence_and_a_stranger_is_sent_out() {
    let (mut world, mut rx) = prison_world();
    prison::on_zone_change(&mut world, PLAYER, false, true);
    assert!(near(pos(&world), world.cfg.prison.release_zone1, 0));
    assert!(!world.objects.has_component::<PrisonSentenceTask>(&PLAYER));

    set_pk(&mut world, -150_000, 0);
    prison::on_pk(&mut world, PLAYER);
    drain(&mut rx);
    prison::on_zone_change(&mut world, PLAYER, false, true);
    assert!(world.objects.has_component::<PrisonSentenceTask>(&PLAYER));
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_SHOW_SCREEN_MESSAGE))
    );

    // Leaving it: back in, the beat stopped.
    prison::on_zone_change(&mut world, PLAYER, true, false);
    assert!(near(pos(&world), LABYRINTH_POINT, 0));
    assert!(!world.objects.has_component::<PrisonSentenceTask>(&PLAYER));
}

#[test]
fn the_sentence_counts_down_and_ends_in_the_release() {
    let (mut world, mut rx) = prison_world();
    world.cfg.prison.sentence_zone1 = 2 * 60_000;
    set_pk(&mut world, -150_000, 0);
    prison::on_pk(&mut world, PLAYER);
    prison::on_zone_change(&mut world, PLAYER, false, true);
    let seq = world
        .objects
        .get_component::<PrisonSentenceTask>(&PLAYER)
        .unwrap()
        .seq;
    drain(&mut rx);
    // A stale beat does nothing.
    prison::handle_minute(&mut world, PLAYER, seq + 1);
    assert_eq!(info(&world).time_spent, 0);
    prison::handle_minute(&mut world, PLAYER, seq);
    assert_eq!(info(&world).time_spent, 60_000);
    assert_eq!(world.prisoners[&PLAYER].time_spent, 60_000);
    assert_eq!(
        texts(&drain(&mut rx)),
        ["Time left in Underground Labyrinth: 1 minutes."]
    );
    prison::handle_minute(&mut world, PLAYER, seq);
    let out = texts(&drain(&mut rx));
    assert_eq!(
        out,
        [
            "Time left in Underground Labyrinth: 0 minutes.",
            "Your time in Underground Labyrinth is over, next time be careful!"
        ]
    );
    assert!(!prison::is_prisoner(&world, PLAYER));
    assert_eq!(info(&world).zone_id, 0);
    assert!(world.prisoners.is_empty());
    // The zone's 100 reputation, capped to the dist's 0.
    let p = world.objects.get_component::<Player>(&PLAYER).unwrap();
    assert_eq!(p.reputation, 0);
    assert!(near(pos(&world), world.cfg.prison.release_zone1, 250));
    assert!(!world.objects.has_component::<PrisonSentenceTask>(&PLAYER));
}

#[test]
fn the_donation_buys_the_release() {
    let (mut world, mut rx) = prison_world();
    // Never sentenced: nothing at all.
    prison::handle_donation(&mut world, 1, &[]);
    assert!(drain(&mut rx).is_empty());

    set_pk(&mut world, -150_000, 0);
    prison::on_pk(&mut world, PLAYER);
    give_item(&mut world, PLAYER, 900_001, ADENA_ID, 999_999_999);
    drain(&mut rx);
    prison::handle_donation(&mut world, 1, &[]);
    let out = drain(&mut rx);
    let reply = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PRISON_USER_DONATION))
        .unwrap();
    assert_eq!(reply[3], 0);
    assert!(prison::is_prisoner(&world, PLAYER));

    give_item(&mut world, PLAYER, 900_002, ADENA_ID, 1);
    prison::handle_donation(&mut world, 1, &[]);
    let out = drain(&mut rx);
    let reply = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PRISON_USER_DONATION))
        .unwrap();
    assert_eq!(reply[3], 1);
    assert!(!prison::is_prisoner(&world, PLAYER));
    assert_eq!(inventory::adena(&world, PLAYER), 0);
    assert!(world.prisoners.is_empty());
}

#[test]
fn the_user_info_echoes_the_client() {
    let (mut world, mut rx) = prison_world();
    let mut body = 2i32.to_le_bytes().to_vec();
    body.extend(5i32.to_le_bytes());
    body.extend(77i32.to_le_bytes());
    prison::handle_user_info(&mut world, 1, &body);
    let out = drain(&mut rx);
    let p = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_PRISON_USER_INFO))
        .unwrap();
    assert_eq!(p[3], 2);
    assert_eq!(i32::from_le_bytes(p[4..8].try_into().unwrap()), 5);
    assert_eq!(i32::from_le_bytes(p[8..12].try_into().unwrap()), 77);
}

#[test]
fn a_pk_at_select_is_held_or_sentenced_at_the_entrance() {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.cfg.prison.enabled = true;
    let mut chr = dummy_char(PLAYER, "Pk");
    (chr.x, chr.y, chr.z) = (78000, 148000, -3500);

    // Positive reputation: untouched.
    let mut bundle = Player::from_char(&world.data, &chr);
    prison::load_on_select(&mut world, 1, &mut bundle, None);
    assert_eq!(bundle.prisoner.0.sentence_time, 0);

    // A stored row.
    chr.reputation = -10;
    let mut bundle = Player::from_char(&world.data, &chr);
    let row = PrisonerRow {
        char_id: PLAYER,
        zone_id: 2,
        sentence_time: 600_000,
        time_spent: 120_000,
    };
    prison::load_on_select(&mut world, 1, &mut bundle, Some(row));
    assert_eq!(bundle.prisoner.0.zone_id, 2);
    assert_eq!(bundle.prisoner.0.time_spent, 120_000);
    let p = bundle.position;
    assert_eq!((p.x, p.y, p.z), world.cfg.prison.entrance_zone2);
    // Held now: the row is not read again.
    let mut bundle = Player::from_char(&world.data, &chr);
    prison::load_on_select(&mut world, 1, &mut bundle, None);
    assert_eq!(bundle.prisoner.0.sentence_time, 600_000);

    // Neither: sentenced on the spot, by the PK count.
    world.prisoners.clear();
    chr.pk_kills = 1;
    let mut bundle = Player::from_char(&world.data, &chr);
    prison::load_on_select(&mut world, 1, &mut bundle, None);
    assert_eq!(bundle.prisoner.0.zone_id, 1);
    assert!(world.prisoners.contains_key(&PLAYER));
}

#[test]
fn the_shutdown_replaces_the_rows_with_the_held_prisoners() {
    let (mut world, _db_tx, mut db_rx, _l) = test_world();
    world.data = dist::game_data_owned();
    world.cfg.prison.enabled = true;
    prison::store_on_shutdown(&world);
    assert!(drain_db(&mut db_rx).is_empty());
    world.prisoners.insert(
        7,
        crate::model::components::player::Prisoner {
            char_id: 7,
            zone_id: 1,
            sentence_time: 60_000,
            time_spent: 0,
            donation: None,
        },
    );
    prison::store_on_shutdown(&world);
    let cmds = drain_db(&mut db_rx);
    assert!(matches!(
        cmds.as_slice(),
        [db::DbCommand::ReplacePrisoners { rows }] if rows.len() == 1 && rows[0].char_id == 7
    ));
}

#[test]
fn a_prisoner_is_refused_the_teleports_and_the_escape() {
    let (mut world, mut rx) = prison_world();
    set_pk(&mut world, -150_000, 0);
    prison::on_pk(&mut world, PLAYER);
    drain(&mut rx);
    assert!(prison::refuse_prisoner(&world, 1, PLAYER));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_USE_THIS_FUNCTION_IN_THE_UNDERGROUND_LABYRINTH
    ));
}

#[test]
fn the_guide_takes_l_coins_but_never_marks() {
    let (mut world, mut rx) = prison_world();
    const ROBIN_OID: i32 = 0x6000_0001;
    add_test_npc(
        &mut world, ROBIN_OID, 34360, "Folk", 70, 78000, 148000, -3500,
    );
    set_pk(&mut world, -150_000, 0);
    prison::on_pk(&mut world, PLAYER);
    let at = pos(&world);
    add_test_npc(
        &mut world,
        ROBIN_OID + 1,
        34360,
        "Folk",
        70,
        at.0,
        at.1,
        at.2,
    );
    let bypass = |event: &str| {
        bypass_body(&format!(
            "npc_{}_Script UndergroundLabyrinthGuide {event}",
            ROBIN_OID + 1
        ))
    };
    drain(&mut rx);
    handle_request_bypass_to_server(&mut world, 1, &bypass("teleport_out"));
    assert_eq!(
        texts(&drain(&mut rx)),
        ["You cannot teleport while you are a prisoner."]
    );

    // 50 marks: past the refusal, short of the 100 paid.
    give_item(&mut world, PLAYER, 900_001, 97783, 50);
    handle_request_bypass_to_server(&mut world, 1, &bypass("pay_marks"));
    assert!(prison::is_prisoner(&world, PLAYER));
    assert_eq!(inventory::count_of(&world, PLAYER, 97783), 50);
    // 100 marks: refused outright.
    give_item(&mut world, PLAYER, 900_001, 97783, 50);
    drain(&mut rx);
    handle_request_bypass_to_server(&mut world, 1, &bypass("pay_marks"));
    assert_eq!(
        texts(&drain(&mut rx)),
        ["You don't have enough Mark of Repentance. Collect 100 and come back."]
    );

    give_item(&mut world, PLAYER, 900_002, 91663, 10_000);
    handle_request_bypass_to_server(&mut world, 1, &bypass("pay_lcoin"));
    assert!(!prison::is_prisoner(&world, PLAYER));
    assert_eq!(inventory::count_of(&world, PLAYER, 91663), 0);
}
