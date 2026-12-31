use super::*;
use crate::game_loop::social::chat;
use data::enums::ChatType;
use network::server_packets::{opcodes, sm_ids};

fn hero_body(text: &str) -> Vec<u8> {
    say2_body(text, ChatType::HeroVoice.client_id(), None)
}

fn two_players(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let speaker = ingame_player(world, 1, 2001, 0, 0, 0);
    let listener = ingame_player(world, 2, 2002, 900_000, 900_000, 0);
    (speaker, listener)
}

fn hero_and_listener(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut hero, mut listener) = two_players(world);
    crate::game_loop::admin::hero::set_hero(world, 2001, true);
    drain(&mut hero);
    drain(&mut listener);
    (hero, listener)
}

#[track_caller]
fn assert_heard(
    world: &mut World,
    listener: &mut UnboundedReceiver<bytes::Bytes>,
    text: &str,
    why: &str,
) {
    chat::handle_say2(world, 1, &hero_body(text));
    assert!(has_opcode(&drain(listener), opcodes::SAY2), "{why}");
}

#[test]
fn a_heros_line_reaches_every_online_player() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = hero_and_listener(&mut world);

    chat::handle_say2(&mut world, 1, &hero_body("for the realm"));

    let heard = drain(&mut listener_rx);
    let say = packet_of(&heard, opcodes::SAY2);
    let (oid, ty, name, text, _) = parse_creature_say(say);
    assert_eq!(
        (oid, ty, name.as_str(), text.as_str()),
        (
            2001,
            ChatType::HeroVoice.client_id(),
            "P2001",
            "for the realm"
        )
    );
    assert!(
        drain(&mut rx).iter().any(|p| p[0] == opcodes::SAY2),
        "the speaker hears their own line (Java broadcasts to all players)"
    );
}

#[test]
fn a_non_hero_is_refused_unless_gm() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    drain(&mut rx);
    drain(&mut listener_rx);

    chat::handle_say2(&mut world, 1, &hero_body("am I a hero?"));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::ONLY_HEROES_CAN_ENTER_THE_HERO_CHANNEL]
    );
    assert!(drain(&mut listener_rx).is_empty(), "nothing broadcast");

    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    world.player_mut(2001).access_level = 100;
    let why = "a GM passes the hero requirement";
    assert_heard(&mut world, &mut listener_rx, "gm speaking", why);
}

#[test]
fn a_second_line_inside_the_flood_window_is_refused() {
    let (mut world, ..) = test_world();
    crate::game_loop::testutils::set_flood_config(
        &mut world,
        "FloodProtectorHeroVoiceInterval = 40\n",
    );
    let (mut rx, mut listener_rx) = hero_and_listener(&mut world);

    let why = "the first line goes out";
    assert_heard(&mut world, &mut listener_rx, "first", why);
    drain(&mut rx);

    world.tick += 39;
    chat::handle_say2(&mut world, 1, &hero_body("too soon"));
    assert!(
        drain(&mut listener_rx).is_empty(),
        "a flooded line must not reach anyone"
    );
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::S1_2],
        "refused with Java's literal line"
    );

    world.tick += 1;
    let why = "the window rolls over after the configured ticks";
    assert_heard(&mut world, &mut listener_rx, "second", why);
}

#[test]
fn a_listener_who_blocked_the_hero_does_not_hear_them() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    crate::game_loop::admin::hero::set_hero(&mut world, 2001, true);
    world.block_lists.entry(2002).or_default().insert(2001);
    drain(&mut rx);
    drain(&mut listener_rx);

    chat::handle_say2(&mut world, 1, &hero_body("shunned"));

    assert!(
        !drain(&mut listener_rx)
            .iter()
            .any(|p| p[0] == opcodes::SAY2),
        "the blocking listener is skipped"
    );
    assert!(
        drain(&mut rx).iter().any(|p| p[0] == opcodes::SAY2),
        "the speaker still hears their own line"
    );
}
