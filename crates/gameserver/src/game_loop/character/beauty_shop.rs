//! The Beauty Shop — Java `RequestShowBeautyList`, `RequestRegistBeauty`,
//! `RequestShowResetShopList` and `NotifyExitBeautyShop`, with
//! `ExBeautyItemList` at enter-world. The shop opens from LaVieEnRose's
//! `ExShowBeautyMenu`. A changed look is the three player variables
//! `visualHairId`, `visualHairColorId` and `visualFaceId`, which UserInfo and
//! CharInfo draw over the character's own.
//!
//! - F153 (in `data::beauty_shop`): each race keeps its own lists. A race and
//!   sex with none (Kamael women, Ertheia men) is refused, where Java throws.
//! - F154: `RequestRegistBeauty` charges the colour whenever one is sent,
//!   while the hair is free when unchanged, so a player changing only the
//!   face pays for the colour they already wear. The port charges the colour
//!   only when the hair or the colour changes.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_to_player;
use crate::model::components::player::{
    PlayerVariables, VISUAL_FACE_ID, VISUAL_HAIR_COLOR_ID, VISUAL_HAIR_ID,
};
use crate::network::server_packets;
use crate::world::World;

/// `Inventory.BEAUTY_TICKET_ID`.
pub(crate) const BEAUTY_TICKET_ID: i32 = 36308;

/// `getVisualHair()`, `getVisualHairColor()`, `getVisualFace()`.
pub(crate) fn current_look(world: &World, oid: i32) -> (i32, i32, i32) {
    let Some(p) = world.objects.get_component::<crate::model::Player>(&oid) else {
        return (0, 0, 0);
    };
    let vars = world.objects.get_component::<PlayerVariables>(&oid);
    let get = |key, own| vars.map_or(own, |v| v.get_int(key, own));
    (
        get(VISUAL_HAIR_ID, p.hair_style),
        get(VISUAL_HAIR_COLOR_ID, p.hair_color),
        get(VISUAL_FACE_ID, p.face),
    )
}

fn beauty_data(world: &World, oid: i32) -> Option<&crate::data::beauty_shop::BeautyData> {
    let p = world.objects.get_component::<crate::model::Player>(&oid)?;
    world.data.beauty_shop.get(p.race, p.is_female)
}

fn wallet(world: &World, oid: i32) -> (i64, i64) {
    (
        inventory::adena(world, oid),
        inventory::count_of(world, oid, BEAUTY_TICKET_ID),
    )
}

fn regist_reset(world: &World, oid: i32, kind: i32, result: i32) -> Vec<u8> {
    let (adena, tickets) = wallet(world, oid);
    server_packets::ex_response_beauty_regist_reset(
        adena,
        tickets,
        kind,
        result,
        current_look(world, oid),
    )
}

fn list(world: &World, oid: i32, kind: i32) -> Option<Vec<u8>> {
    let data = beauty_data(world, oid)?;
    let (adena, tickets) = wallet(world, oid);
    Some(if kind == server_packets::BEAUTY_SHOW_HAIRSTYLE {
        server_packets::ex_response_beauty_list(adena, tickets, kind, data.hairs.values())
    } else {
        server_packets::ex_response_beauty_list(adena, tickets, kind, data.faces.values())
    })
}

/// LaVieEnRose's `beauty-change`: the shop on its change page, with the
/// face list.
pub(crate) fn open_change(world: &World, oid: i32) {
    send_to_player(
        world,
        oid,
        server_packets::ex_show_beauty_menu(
            server_packets::BEAUTY_MODIFY_APPEARANCE,
            current_look(world, oid),
        ),
    );
    if let Some(pkt) = list(world, oid, server_packets::BEAUTY_SHOW_FACESHAPE) {
        send_to_player(world, oid, pkt);
    }
}

/// LaVieEnRose's `beauty-restore`: the shop on its restore page, with the
/// character's own look.
pub(crate) fn open_restore(world: &World, oid: i32) {
    send_to_player(
        world,
        oid,
        server_packets::ex_show_beauty_menu(
            server_packets::BEAUTY_RESTORE_APPEARANCE,
            current_look(world, oid),
        ),
    );
    let Some(p) = world.objects.get_component::<crate::model::Player>(&oid) else {
        return;
    };
    let own = (p.hair_style, p.hair_color, p.face);
    let (adena, tickets) = wallet(world, oid);
    send_to_player(
        world,
        oid,
        server_packets::ex_response_reset_list(adena, tickets, own),
    );
}

/// Whether the look is changed at all (any of the three variables set).
pub(crate) fn has_changed_look(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .is_some_and(|v| {
            [VISUAL_HAIR_ID, VISUAL_FACE_ID, VISUAL_HAIR_COLOR_ID]
                .iter()
                .any(|k| v.0.contains_key(*k))
        })
}

/// EnterWorld: `ExBeautyItemList` when the race and sex have a list.
pub(crate) fn send_item_list(world: &World, oid: i32) {
    if let Some(data) = beauty_data(world, oid) {
        send_to_player(world, oid, server_packets::ex_beauty_item_list(data));
    }
}

/// `RequestShowBeautyList`.
pub(crate) fn handle_show_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(kind) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    if let Some(pkt) = list(world, oid, kind) {
        send_to_player(world, oid, pkt);
    }
}

fn read_three(body: &[u8]) -> Option<(i32, i32, i32)> {
    let mut r = commons::network::PacketReader::new(body);
    Some((r.read_i32()?, r.read_i32()?, r.read_i32()?))
}

/// `RequestRegistBeauty`: price the requested hair, colour and face, take
/// the adena and tickets, and wear them.
pub(crate) fn handle_regist(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some((hair_id, face_id, color_id)) = read_three(body) else {
        return;
    };
    let fail = |world: &mut World| {
        let pkt = regist_reset(
            world,
            oid,
            server_packets::BEAUTY_CHANGE,
            server_packets::BEAUTY_FAILURE,
        );
        send_to_player(world, oid, pkt);
        if let Some(pkt) = list(world, oid, server_packets::BEAUTY_SHOW_FACESHAPE) {
            send_to_player(world, oid, pkt);
        }
    };
    let (cur_hair, cur_color, cur_face) = current_look(world, oid);
    let price = (|| {
        let data = beauty_data(world, oid)?;
        let (mut adena, mut tickets) = (0i64, 0i64);
        if hair_id > 0 {
            let hair = data.hairs.get(&hair_id)?;
            if hair.id != cur_hair {
                adena += i64::from(hair.adena);
                tickets += i64::from(hair.beauty_shop_ticket);
            }
            if color_id > 0 {
                let color = hair.colors.get(&color_id)?;
                // F154: the colour already worn on this hair is free.
                if hair.id != cur_hair || color_id != cur_color {
                    adena += i64::from(color.adena);
                    tickets += i64::from(color.beauty_shop_ticket);
                }
            }
        }
        if face_id > 0 && face_id != cur_face {
            let face = data.faces.get(&face_id)?;
            adena += i64::from(face.adena);
            tickets += i64::from(face.beauty_shop_ticket);
        }
        Some((adena, tickets))
    })();
    let Some((adena, tickets)) = price else {
        return fail(world);
    };
    let (have_adena, have_tickets) = wallet(world, oid);
    if have_adena < adena || have_tickets < tickets {
        return fail(world);
    }
    if adena > 0 && !inventory::reduce_adena(world, client_id, oid, adena) {
        return fail(world);
    }
    if tickets > 0 && !inventory::destroy_item_by_item_id(world, oid, BEAUTY_TICKET_ID, tickets) {
        return fail(world);
    }
    use crate::game_loop::helpers::set_player_var_int;
    if hair_id > 0 {
        set_player_var_int(world, oid, VISUAL_HAIR_ID, hair_id);
    }
    if color_id > 0 {
        set_player_var_int(world, oid, VISUAL_HAIR_COLOR_ID, color_id);
    }
    if face_id > 0 {
        set_player_var_int(world, oid, VISUAL_FACE_ID, face_id);
    }
    let pkt = regist_reset(
        world,
        oid,
        server_packets::BEAUTY_CHANGE,
        server_packets::BEAUTY_SUCCESS,
    );
    send_to_player(world, oid, pkt);
}

/// `RequestShowResetShopList`: pay the reset prices and go back to the
/// character's own look.
pub(crate) fn handle_reset(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some((hair_id, face_id, color_id)) = read_three(body) else {
        return;
    };
    let fail = |world: &mut World| {
        let pkt = regist_reset(
            world,
            oid,
            server_packets::BEAUTY_RESTORE,
            server_packets::BEAUTY_FAILURE,
        );
        send_to_player(world, oid, pkt);
    };
    let price = (|| {
        let data = beauty_data(world, oid)?;
        let mut adena = 0i64;
        if hair_id > 0 {
            let hair = data.hairs.get(&hair_id)?;
            adena += i64::from(hair.reset_adena);
            if color_id > 0 {
                adena += i64::from(hair.colors.get(&color_id)?.reset_adena);
            }
        }
        if face_id > 0 {
            adena += i64::from(data.faces.get(&face_id)?.reset_adena);
        }
        Some(adena)
    })();
    let Some(adena) = price else {
        return fail(world);
    };
    if inventory::adena(world, oid) < adena
        || (adena > 0 && !inventory::reduce_adena(world, client_id, oid, adena))
    {
        return fail(world);
    }
    for key in [VISUAL_HAIR_ID, VISUAL_HAIR_COLOR_ID, VISUAL_FACE_ID] {
        crate::game_loop::helpers::unset_player_var(world, oid, key);
    }
    let pkt = regist_reset(
        world,
        oid,
        server_packets::BEAUTY_RESTORE,
        server_packets::BEAUTY_SUCCESS,
    );
    send_to_player(world, oid, pkt);
}

/// `NotifyExitBeautyShop`: `broadcastUserInfo(APPAREANCE)`, everyone sees
/// the new look.
pub(crate) fn handle_exit(world: &mut World, client_id: u32) {
    if let Some(oid) = world.player_oid(client_id) {
        crate::game_loop::character::player_info::broadcast_user_info_of(
            world,
            oid,
            &[crate::enums::UserInfoType::Appearance],
        );
    }
}
