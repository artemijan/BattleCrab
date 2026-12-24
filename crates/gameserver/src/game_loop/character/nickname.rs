//! `RequestChangeNicknameColor` (the `NicknameColor` items) and
//! `RequestResetNickname`: a player's title and its color.

use crate::data::item_data::kinds::ItemHandler;
use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::net::broadcast;
use crate::model::Player;
use crate::model::inventory::Inventory;
use crate::network::server_packets;
use crate::world::World;

/// The dialog's ten colors, by the index the client sends.
const COLORS: [i32; 10] = [
    0x9393FF, // Pink
    0x7C49FC, // Rose Pink
    0x97F8FC, // Lemon Yellow
    0xFA9AEE, // Lilac
    0xFF5D93, // Cobalt Violet
    0x00FCA0, // Mint Green
    0xA0A601, // Peacock Green
    0x7898AF, // Yellow Ochre
    0x486295, // Chocolate
    0x999999, // Silver
];

/// What `RequestResetNickname` sets the color back to.
const RESET_COLOR: i32 = 0xFFFF77;

/// `RequestChangeNicknameColor`: one `NicknameColor` item buys a title and
/// one of [`COLORS`].
pub(crate) fn handle_request_change_nickname_color(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let (Some(color), Some(title), Some(item_id)) = (r.read_i32(), r.read_string(), r.read_i32())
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
        p.title = crate::model::player_title(&title);
        p.title_color = color;
    }
    broadcast_user_info(world, player);
}

/// `RequestResetNickname`: no title, the reset color, then
/// `broadcastTitleInfo` (`UserInfo` + `NicknameChanged`).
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
        &[crate::enums::UserInfoType::Clan],
    );
    broadcast::broadcast_including_self(
        world,
        player,
        &server_packets::nickname_changed(player, ""),
    );
}
