//! `handlers/items/NicknameColor` and `RequestChangeNicknameEmote`: a title
//! item opens the colour/emote window, and the window's answer spends one
//! and sets the title and its colour.
//!
//! Java quirks kept:
//! - The three special items index the colour table at `colorNum - 1`, the
//!   others at `colorNum - 2` (moved to 15 past 11 at level 90). The range
//!   check allows 0, so a low `colorNum` makes Java throw after the item is
//!   gone and the title is set: the colour stays, nothing is broadcast, and
//!   only the plain items have already said the title changed.
//! - The 17th colour is a black dummy entry, reachable like the rest.
//! - The title is taken as sent: no length or character check.
//!
//! `RequestChangeNicknameColor` (0xD0:0x4C), the older window, indexes the
//! first ten of the same colours at `colorNum` (its own `COLORS` is those
//! ten), and `RequestResetNickname` (0xD0:0x4D) clears the title and puts
//! back the default colour, free.

use crate::game_loop::character::inventory;
use crate::model::Player;
use crate::network::server_packets::sm_ids;
use crate::world::World;
use commons::network::PacketReader;

const ESPECIAL_COLOR_TITLE_EMOTE: i32 = 95892;
const ESPECIAL_COLOR_TITLE_SEALED: i32 = 94764;
const ESPECIAL_STYLISH_COLOR_TITLE: i32 = 49662;

/// `RequestChangeNicknameEmote.COLORS`.
const COLORS: [i32; 17] = [
    0x9393FF, // Pink 1
    0x7C49FC, // Rose Pink 2
    0x97F8FC, // Yellow 3
    0xFA9AEE, // Lilac 4
    0xFF5D93, // Cobalt Violet 5
    0x00FCA0, // Mint Green 6
    0xA0A601, // Peacock Green 7
    0x7898AF, // Ochre 8
    0x486295, // Chocolate 9
    0x999999, // Silver 10
    0xF3DC09, // SkyBlue 11
    0x05D3F6, // Gold 12
    0x3CB1F4, // Orange 13
    0xF383F3, // Pink 14
    0x0909F3, // Red 15
    0xF3DC09, // SkyBlue 16
    0x000000, // dummy
];

/// `NicknameColor.onItemUse`: open the window for this item.
pub(super) fn open(world: &World, client_id: u32, item_id: i32) -> bool {
    crate::game_loop::helpers::send_to_client(
        world,
        client_id,
        crate::network::server_packets::ex_change_nickname_emote(item_id),
    );
    true
}

/// `RequestChangeNicknameEmote`: `itemId`, `colorNum`, sized `title`.
pub(crate) fn handle_change_nickname_emote(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(item_id), Some(color_num), Some(title)) =
        (r.read_i32(), r.read_i32(), r.read_sized_string())
    else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(item_oid) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .and_then(|inv| inv.first_of_item(item_id))
        .map(|it| it.object_id)
    else {
        return;
    };
    let is_title_item =
        world.data.item_data.get(item_id).is_some_and(|t| {
            t.handler == crate::data::item_data::kinds::ItemHandler::NicknameColor
        });
    if !is_title_item || !(0..COLORS.len() as i32).contains(&color_num) {
        return;
    }
    if inventory::destroy_item_with_message(world, client_id, oid, item_oid, 1).is_none() {
        return;
    }
    let special = matches!(
        item_id,
        ESPECIAL_COLOR_TITLE_EMOTE | ESPECIAL_COLOR_TITLE_SEALED | ESPECIAL_STYLISH_COLOR_TITLE
    );
    let level = world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.level);
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.title = title;
    }
    let index = if special {
        color_num - 1
    } else {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::YOUR_TITLE_HAS_BEEN_CHANGED,
        );
        let skyblue = color_num - 2;
        if skyblue > 11 && level >= 90 {
            15
        } else {
            skyblue
        }
    };
    // Java's out-of-bounds throw ends the request here.
    let Some(&color) = usize::try_from(index).ok().and_then(|i| COLORS.get(i)) else {
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.title_color = color;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    if special {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::YOUR_TITLE_HAS_BEEN_CHANGED,
        );
    }
}

/// `RequestChangeNicknameColor`: `colorNum`, `title`, `itemId`. The item is
/// spent (with its message) before the title and colour change.
pub(crate) fn handle_change_nickname_color(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(color_num), Some(title), Some(item_id)) =
        (r.read_i32(), r.read_string(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(&color) = usize::try_from(color_num)
        .ok()
        .and_then(|i| COLORS[..10].get(i))
    else {
        return;
    };
    let Some(item_oid) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .and_then(|inv| inv.first_of_item(item_id))
        .map(|it| it.object_id)
    else {
        return;
    };
    let is_title_item = world.data.item_data.get(item_id).is_some_and(|t| {
        t.kind == crate::data::item_data::kinds::ItemKind::Etc
            && t.handler == crate::data::item_data::kinds::ItemHandler::NicknameColor
    });
    if !is_title_item
        || inventory::destroy_item_with_message(world, client_id, oid, item_oid, 1).is_none()
    {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.title = title;
        p.title_color = color;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, oid);
}

/// `Appearance`'s default title colour.
const DEFAULT_TITLE_COLOR: i32 = 0xFFFF77;

/// `RequestResetNickname`: no body.
pub(crate) fn handle_reset_nickname(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.title_color = DEFAULT_TITLE_COLOR;
        p.title.clear();
    }
    crate::game_loop::character::player_info::broadcast_title_info(world, oid);
}
