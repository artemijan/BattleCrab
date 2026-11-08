//! The beauty shop, 0xD0:0xCD, 0xCE, 0xD0 and 0xE4 (`RequestShowBeautyList`,
//! `RequestRegistBeauty`, `RequestShowResetShopList`,
//! `NotifyExitBeautyShop`). `EnterWorld` sends the `ExBeautyItemList`
//! (`client::lobby`). The data is `data::beauty_shop_data`.
//!
//! The look is three character variables (`visualHairId`,
//! `visualHairColorId`, `visualFaceId`). UserInfo and ExCharInfo read them
//! first (`PlayerView::visual_hair` and so on). A change pays adena and
//! beauty shop tickets (36308), with their lines. A reset pays the reset
//! adena and removes all three variables.
//!
//! Java quirks kept:
//! - A change charges a hair only when it differs from the current one and
//!   a face likewise, but always charges a colour. The colour is looked up
//!   and charged only with a hair; it is set even without one.
//! - Every change failure answers with the face list, whatever was shown.
//! - The reset charges every hair, colour and face sent, changed or not.
//! - A race the file does not list has no data. Java then throws at the
//!   first lookup, so: the list sends nothing; a change or reset that names
//!   a hair (or, for the change, a face other than the current one) sends
//!   nothing; one that names none succeeds for free (the change still sets
//!   a colour or the current face). `EnterWorld` sends no item list.
//! - Leaving the shop broadcasts the user info. Java sends only the
//!   `APPAREANCE` part; this port sends it whole.

use commons::network::PacketReader;

use crate::data::beauty_shop_data::BeautyData;
use crate::game_loop::character::inventory;
use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::helpers::{self, player_of, send_to_client};
use crate::model::components::player::{VISUAL_FACE_VAR, VISUAL_HAIR_COLOR_VAR, VISUAL_HAIR_VAR};
use crate::network::server_packets as sp;
use crate::world::World;

/// `Inventory.BEAUTY_TICKET_ID`.
pub const BEAUTY_TICKET_ID: i32 = 36308;

/// The player's beauty data, `None` for a race the file does not list.
fn beauty_data(world: &World, player: i32) -> Option<&BeautyData> {
    let p = helpers::player(world, player)?;
    world.data.beauty_shop.get(p.race, p.is_female)
}

/// `getVisualHair`, `getVisualFace`, `getVisualHairColor`, in the reply's
/// order.
fn look(world: &World, player: i32) -> [i32; 3] {
    let Some(p) = helpers::player(world, player) else {
        return [0; 3];
    };
    [
        helpers::player_var_int(world, player, VISUAL_HAIR_VAR, p.hair_style),
        helpers::player_var_int(world, player, VISUAL_FACE_VAR, p.face),
        helpers::player_var_int(world, player, VISUAL_HAIR_COLOR_VAR, p.hair_color),
    ]
}

fn purse(world: &World, player: i32) -> (i64, i64) {
    (
        inventory::adena(world, player),
        inventory::count_of(world, player, BEAUTY_TICKET_ID),
    )
}

fn reply(world: &World, client_id: u32, player: i32, kind: i32, result: i32) {
    let (adena, tickets) = purse(world, player);
    send_to_client(
        world,
        client_id,
        sp::ex_response_beauty_regist_reset(adena, tickets, kind, result, look(world, player)),
    );
}

/// `ExResponseBeautyList` of `kind` (0 hairs, anything else faces).
fn send_list(world: &World, client_id: u32, player: i32, kind: i32) {
    let Some(data) = beauty_data(world, player) else {
        return;
    };
    let items = if kind == sp::BEAUTY_SHOW_HAIRSTYLE {
        &data.hairs
    } else {
        &data.faces
    };
    let (adena, tickets) = purse(world, player);
    send_to_client(
        world,
        client_id,
        sp::ex_response_beauty_list(adena, tickets, kind, items),
    );
}

/// `RequestShowBeautyList` (0xCD): `d type`.
pub(crate) fn handle_show_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(kind) = PacketReader::new(body).read_i32() else {
        return;
    };
    send_list(world, client_id, player, kind);
}

/// The three ids both requests read.
fn read_ids(body: &[u8]) -> Option<(i32, i32, i32)> {
    let mut r = PacketReader::new(body);
    Some((r.read_i32()?, r.read_i32()?, r.read_i32()?))
}

/// The adena and tickets taken with their lines; `false` when either fails.
fn pay(world: &mut World, client_id: u32, player: i32, adena: i64, tickets: i64) -> bool {
    if adena > 0
        && !inventory::destroy_item_by_item_id(
            world,
            client_id,
            player,
            crate::data::item_data::ADENA_ID,
            adena,
            true,
        )
    {
        return false;
    }
    tickets <= 0
        || inventory::destroy_item_by_item_id(
            world,
            client_id,
            player,
            BEAUTY_TICKET_ID,
            tickets,
            true,
        )
}

/// `RequestRegistBeauty` (0xCE): `d hair, d face, d colour`.
pub(crate) fn handle_regist(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some((hair_id, face_id, color_id)) = read_ids(body) else {
        return;
    };
    let fail = |world: &mut World| {
        reply(
            world,
            client_id,
            player,
            sp::BEAUTY_CHANGE,
            sp::BEAUTY_FAILURE,
        );
        send_list(world, client_id, player, sp::BEAUTY_SHOW_FACESHAPE);
    };
    let [hair_now, face_now, _] = look(world, player);
    let data = beauty_data(world, player).cloned();
    let (mut adena, mut tickets) = (0i64, 0i64);
    if hair_id > 0 {
        let Some(data) = data.as_ref() else {
            return;
        };
        let Some(hair) = data.hair(hair_id) else {
            return fail(world);
        };
        if hair.id != hair_now {
            adena += i64::from(hair.adena);
            tickets += i64::from(hair.beauty_shop_ticket);
        }
        if color_id > 0 {
            let Some(color) = hair.color(color_id) else {
                return fail(world);
            };
            adena += i64::from(color.adena);
            tickets += i64::from(color.beauty_shop_ticket);
        }
    }
    if face_id > 0 && face_id != face_now {
        let Some(data) = data.as_ref() else {
            return;
        };
        let Some(face) = data.face(face_id) else {
            return fail(world);
        };
        adena += i64::from(face.adena);
        tickets += i64::from(face.beauty_shop_ticket);
    }
    let (have_adena, have_tickets) = purse(world, player);
    if have_adena < adena
        || have_tickets < tickets
        || !pay(world, client_id, player, adena, tickets)
    {
        return fail(world);
    }
    for (id, key) in [
        (hair_id, VISUAL_HAIR_VAR),
        (color_id, VISUAL_HAIR_COLOR_VAR),
        (face_id, VISUAL_FACE_VAR),
    ] {
        if id > 0 {
            helpers::set_player_var_int(world, player, key, id);
        }
    }
    reply(
        world,
        client_id,
        player,
        sp::BEAUTY_CHANGE,
        sp::BEAUTY_SUCCESS,
    );
}

/// `RequestShowResetShopList` (0xD0): `d hair, d face, d colour`, the
/// reset.
pub(crate) fn handle_reset(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some((hair_id, face_id, color_id)) = read_ids(body) else {
        return;
    };
    let fail = |world: &World| {
        reply(
            world,
            client_id,
            player,
            sp::BEAUTY_RESTORE,
            sp::BEAUTY_FAILURE,
        )
    };
    let data = beauty_data(world, player).cloned();
    let mut adena = 0i64;
    if hair_id > 0 {
        let Some(data) = data.as_ref() else {
            return;
        };
        let Some(hair) = data.hair(hair_id) else {
            return fail(world);
        };
        adena += i64::from(hair.reset_adena);
        if color_id > 0 {
            let Some(color) = hair.color(color_id) else {
                return fail(world);
            };
            adena += i64::from(color.reset_adena);
        }
    }
    if face_id > 0 {
        let Some(data) = data.as_ref() else {
            return;
        };
        let Some(face) = data.face(face_id) else {
            return fail(world);
        };
        adena += i64::from(face.reset_adena);
    }
    if inventory::adena(world, player) < adena || !pay(world, client_id, player, adena, 0) {
        return fail(world);
    }
    for key in [VISUAL_HAIR_VAR, VISUAL_HAIR_COLOR_VAR, VISUAL_FACE_VAR] {
        helpers::unset_player_var(world, player, key);
    }
    reply(
        world,
        client_id,
        player,
        sp::BEAUTY_RESTORE,
        sp::BEAUTY_SUCCESS,
    );
}

/// `NotifyExitBeautyShop` (0xE4).
pub(crate) fn handle_exit(world: &mut World, client_id: u32) {
    if let Some(player) = player_of(world, client_id) {
        broadcast_user_info(world, player);
    }
}
