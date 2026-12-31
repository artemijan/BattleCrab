//! What an equipment reload keeps loaded, an expired look, and the freight
//! preview a send waits for.

use super::*;

use data::model::inventory::{ItemAppearance, PaperdollSlot};
use network::server_packets::sm_ids;

const PLAYER: i32 = 9240;

/// `onVisualLifeTimeEnd` → `broadcastUserInfo(APPAREANCE)`: the self
/// `UserInfo` carries the header and the appearance block alone.
#[test]
fn an_expired_look_sends_the_appearance_user_info() {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    give_item(&mut world, PLAYER, 0x3100_0001, 80, 1);
    world.bag_mut(PLAYER).set_item_appearance(
        0x3100_0001,
        ItemAppearance {
            visual_id: 2500,
            stone_id: 0,
            life_time: commons::util::now_millis() - 1,
        },
    );
    drain(&mut rx);
    crate::game_loop::items::appearance::sweep(&mut world);
    let out = drain(&mut rx);
    let ui = out
        .iter()
        .find(|p| p[0] == network::user_info::OPCODE_USER_INFO)
        .expect("a UserInfo");
    let block = data::enums::UserInfoType::Appearance.block_length();
    let init_size = i32::from_le_bytes([ui[5], ui[6], ui[7], ui[8]]);
    assert_eq!(init_size, 5 + block);
    // opcode, object id, size, mask-bit count, three mask bytes, the block.
    assert_eq!(
        ui.len(),
        1 + 4 + 4 + 2 + 3 + usize::try_from(block).unwrap()
    );
    assert!(has_sm(
        &out,
        sm_ids::S1_HAS_BEEN_RESTORED_TO_ITS_PREVIOUS_APPEARANCE_AS_ITS_TEMPORARY_MODIFICATION_HAS_EXPIRED
    ));
}

fn items_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4100_0000..0x4100_0100;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    drain(&mut rx);
    (world, rx)
}

fn lhand(world: &World) -> i32 {
    world.bag(PLAYER).paperdoll_object_id(PaperdollSlot::LHand)
}

/// `BowCrossRodListener` under `reloadEquippedItems`: a bow comes back with
/// its arrows loaded.
#[test]
fn a_reload_keeps_the_bow_loaded() {
    let (mut world, _rx) = items_world();
    let arrows = inventory::add_inventory_item(&mut world, PLAYER, 17, 100).unwrap()[0];
    grant_and_equip(&mut world, PLAYER, 1, 14);
    assert_eq!(lhand(&world), arrows, "the bow loads its arrows");
    items::reload_equipped_items(&mut world, 1, PLAYER);
    assert_eq!(lhand(&world), arrows, "still loaded after the reload");
}

/// J, fixed: Java's rod listener empties the left hand and puts nothing back;
/// the reload keeps the lure.
#[test]
fn a_reload_keeps_the_rod_s_lure() {
    let (mut world, _rx) = items_world();
    let lure = inventory::add_inventory_item(&mut world, PLAYER, 6519, 10).unwrap()[0];
    grant_and_equip(&mut world, PLAYER, 1, 6529);
    world.bag_mut(PLAYER).equip_ammunition(lure);
    items::reload_equipped_items(&mut world, 1, PLAYER);
    assert_eq!(lhand(&world), lure);
}

/// Account 1's character 9241 at the freight manager, with ten Feathers and
/// 5000 adena; 9242 is its other character, offline. The last is the Feathers'
/// object id.
fn freight_sender() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>, i32) {
    use data::model::components::player::LastFolkNpc;

    let (mut world, mut db, ..) = quest_test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4200_0000..0x4200_0200;
    world.cfg.character.freight_slots = 2;
    let chr = dummy_char(9241, "Sender");
    let bundle = Player::from_char(&world.data, &chr);
    let mut rx = ingame_bundle(
        &mut world,
        1,
        vec![dummy_char(9241, "Sender"), dummy_char(9242, "Alt")],
        bundle,
    );
    add_test_npc(&mut world, 990_500, 30001, "Warehouse", 70, 0, 0, 0);
    world.objects.add_components(&9241, LastFolkNpc(990_500));
    inventory::add_inventory_item(&mut world, 9241, 10649, 10).unwrap();
    inventory::add_inventory_item(&mut world, 9241, 57, 5_000).unwrap();
    let feather = item_oid(&world, 9241, 10649);
    drain(&mut rx);
    drain_db(&mut db);
    (world, db, rx, feather)
}

/// 9241 sends 9242 this many of the stack.
fn send_freight(world: &mut World, object_id: i32, count: i64) {
    let mut w = PacketWriter::new();
    w.write_u8(network::client_packets::opcodes::REQUEST_PACKAGE_SEND);
    w.write_i32(9242);
    w.write_i32(1);
    w.write_i32(object_id);
    w.write_i64(count);
    on_packet(world, 1, &w.into_bytes());
}

/// A freight send to an offline recipient that beats their freight preview
/// waits for it: nothing moves until the rows are read, then the capacity
/// check runs up front.
#[test]
fn a_freight_send_waits_for_the_preview() {
    let (mut world, mut db, mut rx, feather) = freight_sender();
    send_freight(&mut world, feather, 4);
    let held = |w: &World, id| w.bag(9241).count_of(id);
    assert_eq!(held(&world, 10649), 10, "nothing moved yet");
    assert_eq!(held(&world, 57), 5_000, "no fee yet");
    assert!(
        drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::LoadFreightPreview { char_id: 9242, .. })),
        "the recipient's freight is read"
    );

    // Their freight is full: the send is refused before anything moves.
    crate::game_loop::commerce::warehouse::on_freight_preview(&mut world, 1, 9242, vec![1, 2]);
    assert_eq!(held(&world, 10649), 10);
    assert_eq!(held(&world, 57), 5_000);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED
    ));
    assert!(
        !drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::AddFreightItems { .. }))
    );
}

/// A line of 0 passed, and left an empty copy of the item in the freight.
#[test]
fn a_freight_line_of_zero_drops_the_send() {
    let (mut world, mut db, _rx, feather) = freight_sender();
    send_freight(&mut world, feather, 0);
    assert!(
        !drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::LoadFreightPreview { .. })),
        "refused before the recipient's freight is read"
    );
}
