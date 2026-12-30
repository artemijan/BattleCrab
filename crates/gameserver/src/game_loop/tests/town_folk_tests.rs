//! Town folk: who may attack a merchant or a warehouse keeper, and the town
//! gatekeeper's nearest-castle siege check.

use super::*;

const PLAYER: i32 = 9170;

/// `Merchant.isAutoAttackable` / `Warehouse.isAutoAttackable` (and the
/// merchant subclasses): open to a monster, not to a player.
#[test]
fn a_monster_may_attack_merchants_and_warehouse_keepers() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, 91710, 20001, "Monster", 10, 0, 0, 0);
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let attackable = crate::game_loop::combat::target::attackable::is_auto_attackable;
    for (oid, npc_id, kind) in [
        (91711, 30002, "Merchant"),
        (91712, 30003, "Warehouse"),
        (91713, 30004, "Teleporter"),
        (91714, 30005, "Fisherman"),
        (91715, 30006, "PetManager"),
    ] {
        add_test_npc(&mut world, oid, npc_id, kind, 10, 50, 0, 0);
        assert!(attackable(&world, 91710, oid), "{kind}");
        assert!(!attackable(&world, PLAYER, oid), "{kind} by a player");
    }
}

/// `TeleportHolder.doTeleport` reads `npc.getCastle()` — `findNearestCastle`,
/// at any distance — so a town gatekeeper is busy while its castle is
/// besieged.
#[test]
fn a_town_gatekeeper_is_busy_while_its_nearest_castle_is_besieged() {
    let (mut world, mut rx) = teleporter_world(20_000);
    world.data.root = data::DIST_GAME.to_string();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    world.cfg.character.teleport_while_siege_in_progress = false;
    world.player_mut(3001).level = 80;
    let castle = world
        .data
        .zone_data
        .nearest_castle_at(100, 0, 0)
        .expect("a nearest castle");
    assert_eq!(
        world.data.zone_data.siege_castle_at(100, 0, 0),
        None,
        "the gatekeeper stands on no castle ground"
    );
    let mut siege = model::siege::Siege::new(castle);
    siege.in_progress = true;
    world.sieges.insert(castle, siege);

    bypass(&mut world, 1, &format!("npc_{NPC_OID}_teleport NORMAL 0"));
    let page = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("the busy page");
    assert!(page.contains("Our castle is being attacked"), "{page}");
    let pos = world.position(3001);
    assert_eq!((pos.x, pos.y), (0, 0), "nobody moved");
    assert_eq!(adena_of(&world, 3001), 20_000, "nothing was charged");
}
