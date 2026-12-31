use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::helpers::player_and_fields;
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use data::item_data::kinds::ItemHandler;
use data::model::Player;
use data::model::inventory::Inventory;
use network::server_packets;

const COLORS: [i32; 10] = [
    0x0093_93FF,
    0x007C_49FC,
    0x0097_F8FC,
    0x00FA_9AEE,
    0x00FF_5D93,
    0x0000_FCA0,
    0x00A0_A601,
    0x0078_98AF,
    0x0048_6295,
    0x0099_9999,
];

const RESET_COLOR: i32 = 0x00FF_FF77;

pub(crate) fn handle_request_change_nickname_color(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, (color, title, item_id))) =
        player_and_fields::<(i32, String, i32)>(world, client_id, body)
    else {
        return;
    };
    let Some(&color) = usize::try_from(color).ok().and_then(|i| COLORS.get(i)) else {
        return;
    };
    if world.data.item_data.get(item_id).map(|t| t.handler) != Some(ItemHandler::NicknameColor) {
        return;
    }
    let Some(item_oid) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.first_of_item(item_id))
        .map(|i| i.object_id)
    else {
        return;
    };
    if crate::game_loop::items::destroy_with_message(world, client_id, player, item_oid, 1)
        .is_none()
    {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.title = data::model::player_title(&title);
        p.title_color = color;
    }
    broadcast_user_info(world, player);
}

pub(crate) fn handle_request_reset_nickname(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.title_color = RESET_COLOR;
        p.title = String::new();
    }
    crate::game_loop::character::player_info::broadcast_user_info_of(
        world,
        player,
        &[data::enums::UserInfoType::Clan],
    );
    broadcast::broadcast_including_self(
        world,
        player,
        &server_packets::nickname_changed(player, ""),
    );
}
