//! Round 24 (bosses slice): castle chamberlain function rental.

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::model::castle::FUNC_RESTORE_HP;

const GLUDIO: i32 = 1;

/// Gludio's chamberlain (35100, object 701), player 100 leading clan 500,
/// which owns Gludio.
fn owner_at_chamberlain() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _link) = quest_test_world();
    world.castles = vec![castle_row(GLUDIO, "Gludio")];
    add_test_npc(&mut world, 701, 35100, "Merchant", 75, 0, 0, 0);
    let rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    let mut clan = test_clan(500, 100);
    clan.castle_id = GLUDIO;
    world.clans.insert(500, clan);
    world
        .objects
        .get_component_mut::<Player>(&100)
        .unwrap()
        .clan_id = 500;
    (world, rx)
}

fn chamberlain(world: &mut World, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_701_Script CastleChamberlain {event}")),
    );
}

/// Java `updateFunctions` pays through `destroyItemByItemId` → `reduceAdena`:
/// all or nothing. A purse short of the lease keeps its adena, gets the "not
/// enough adena" message and the refusal page, and no function is rented.
#[test]
fn set_func_with_a_short_purse_takes_nothing() {
    let (mut world, mut rx) = owner_at_chamberlain();
    inventory::add_inventory_item(&mut world, 100, ADENA_ID, 5_000);
    drain(&mut rx);

    // HP regen 300 costs 12,000 (Feature.ini default).
    chamberlain(&mut world, "set_func 2 300");
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        crate::network::server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA
    ));
    assert!(
        out.iter().any(|p| decode_npc_html(p).is_some()),
        "the refusal page is served"
    );
    assert_eq!(adena_of(&world, 100), 5_000, "nothing was taken");
    assert!(
        crate::game_loop::siege::treasury::castle_function(&world, GLUDIO, FUNC_RESTORE_HP)
            .is_none(),
        "no function was rented"
    );
}

/// Java's `goto` gate requires two more tokens; a short bypass gets the
/// refusal page.
#[test]
fn goto_without_a_location_is_refused() {
    let (mut world, mut rx) = owner_at_chamberlain();
    drain(&mut rx);
    chamberlain(&mut world, "goto tel1");
    assert!(
        served_html(&mut rx).is_some(),
        "the refusal page is served (the port used to answer nothing)"
    );
}
