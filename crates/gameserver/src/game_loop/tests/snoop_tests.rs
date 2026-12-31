//! GM chat snoop (`//snoop`, G31 slice 5).

use super::*;

const SNOOP_OPCODE: u8 = 0xDB;

/// A GM with `//snoop P3002` on, beside 3002 and 3003.
fn snooping_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 3001, 100);
    let _target = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let _other = ingame_player(&mut world, 3, 3003, 0, 0, 0);
    gm(&mut world, 1, "snoop P3002");
    drain(&mut gm_rx);
    (world, gm_rx)
}

fn say_as(world: &mut World, client_id: u32, text: &str) {
    send(world, client_id, cop::SAY2, say2_body(text, 0, None));
}

fn quit_snooping(world: &mut World, target: i32) {
    send(world, 1, cop::SNOOP_QUIT, int_body(target));
}

/// Java mirrors on the **receiving** side: `CreatureSay.runImpl` →
/// `receiver.broadcastSnoop(...)`. So a GM snooping 3002 sees what 3002 says
/// and hears — 3003's line in a `Snoop` naming 3002 as the snooped player and
/// 3003 as the speaker — but nothing said out of 3002's earshot.
#[test]
fn snoop_mirrors_what_the_target_says_and_hears() {
    let (mut world, mut gm_rx) = snooping_world();
    assert!(
        world.player(3002).snoop_listeners.contains(&3001),
        "GM registered as a listener"
    );

    say_as(&mut world, 2, "secret plans");
    assert!(
        has_opcode(&drain(&mut gm_rx), SNOOP_OPCODE),
        "GM sees the snooped chat"
    );

    say_as(&mut world, 3, "overheard");
    let out = drain(&mut gm_rx);
    let snoop = out
        .iter()
        .find(|p| p[0] == SNOOP_OPCODE)
        .expect("the line 3002 heard is mirrored");
    assert!(
        is_for(snoop, SNOOP_OPCODE, 3002),
        "naming the snooped receiver"
    );
    // Past the opcode and the receiver's id.
    let mut r = commons::network::PacketReader::new(&snoop[5..]);
    assert_eq!(r.read_string(), Some(world.player(3002).name.clone()));
    r.read_i32().unwrap(); // creature id
    r.read_i32().unwrap(); // chat type
    assert_eq!(
        r.read_string(),
        Some(world.player(3003).name.clone()),
        "with 3003 as the speaker"
    );
    assert_eq!(r.read_string().as_deref(), Some("overheard"));

    // Out of earshot: 3003 is not snooped and 3002 cannot hear it.
    stand(&mut world, 3002, (100_000, 100_000, 0));
    say_as(&mut world, 3, "hello");
    assert!(
        !has_opcode(&drain(&mut gm_rx), SNOOP_OPCODE),
        "only the snooped player is mirrored"
    );
    say_as(&mut world, 2, "alone");
    assert!(
        has_opcode(&drain(&mut gm_rx), SNOOP_OPCODE),
        "and still is, wherever they are"
    );
}

/// **`SnoopQuit` (0xB4) takes both halves of the link apart** — the GM stops
/// receiving lines *and* stops being recorded as snooping. A quit naming a
/// player who is gone changes nothing: Java looks the id up in the world first
/// and returns on a miss, so the guard must not become a blind retain.
#[test]
fn snoop_quit_unlinks_both_sides() {
    let (mut world, mut gm_rx) = snooping_world();

    quit_snooping(&mut world, 999_999);
    assert_eq!(
        world.player(3001).snooped,
        vec![3002],
        "an absent player: the live link is untouched"
    );

    quit_snooping(&mut world, 3002);
    assert!(
        world.player(3002).snoop_listeners.is_empty(),
        "the target no longer lists the GM"
    );
    assert!(
        world.player(3001).snooped.is_empty(),
        "and the GM no longer lists the target"
    );
    drain(&mut gm_rx);

    // The chat that used to be mirrored now is not.
    say_as(&mut world, 2, "still secret");
    assert!(
        !has_opcode(&drain(&mut gm_rx), SNOOP_OPCODE),
        "no more snoop lines"
    );
}
