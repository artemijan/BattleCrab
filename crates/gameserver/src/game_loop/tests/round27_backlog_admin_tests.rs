//! Round 27 backlog: the admin slice
//! (`docs/salvation/parity-audit-2026-12-24-round27-backlog-admin.md`).

use super::*;

use crate::model::components::combat::TargetRef;

const GM: i32 = 8971;
const PL: i32 = 8972;

/// `//character_info` on the GM's target, the `AI:` cell of `charinfo.htm`.
fn charinfo_ai(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> String {
    on_packet(
        world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("character_info"),
        ]
        .concat(),
    );
    let info = drain(rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("charinfo html");
    let at = info.find("AI: ").expect("the AI cell") + 4;
    info[at..]
        .split(|c: char| !c.is_ascii_alphabetic() && c != '_')
        .next()
        .unwrap()
        .to_string()
}

/// A player's AI is never `ACTIVE` in Java: it starts `IDLE` and
/// `PlayerAI.onIntentionActive` is `setIntention(IDLE)`. A standing player
/// doing nothing reads `IDLE`, a seated one `REST`, and standing up goes
/// back to `IDLE`.
#[test]
fn charinfo_shows_an_idle_player_as_idle() {
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm = ingame_player_access(&mut world, 1, GM, 100);
    let mut pl = ingame_player_access(&mut world, 2, PL, 0);
    drain(&mut gm);
    drain(&mut pl);
    world.objects.add_components(&GM, TargetRef(Some(PL)));

    assert_eq!(charinfo_ai(&mut world, &mut gm), "IDLE");

    world
        .objects
        .get_component_mut::<Player>(&PL)
        .unwrap()
        .sitting = true;
    assert_eq!(charinfo_ai(&mut world, &mut gm), "REST");

    world
        .objects
        .get_component_mut::<Player>(&PL)
        .unwrap()
        .sitting = false;
    assert_eq!(charinfo_ai(&mut world, &mut gm), "IDLE");
}
