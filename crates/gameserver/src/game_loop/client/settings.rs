use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::player::UI_KEY_MAPPING;

pub(crate) fn handle_save_key_mapping(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let Some(size) = r.read_i32().filter(|&n| n > 0) else {
        return;
    };
    let Some(bytes) = r.read_bytes(size.to_usize()) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let encoded = bytes
        .iter()
        .map(|b| b.cast_signed().to_string())
        .collect::<Vec<_>>()
        .join("\t");
    crate::game_loop::helpers::set_player_var(world, object_id, UI_KEY_MAPPING, encoded);
}

/// The client asks while still entering, before `EnterWorld`, so the character
/// is read off the entering bundle then.
pub(crate) fn stored_key_mapping(world: &World, client_id: u32) -> Vec<u8> {
    match world.clients.get(&client_id) {
        Some(ClientSession::Entering(s)) => decode_key_mapping(
            s.player()
                .variables
                .0
                .get(UI_KEY_MAPPING)
                .map(String::as_str),
        ),
        Some(ClientSession::InGame(s)) => decode_key_mapping(
            crate::game_loop::helpers::player_var(world, s.player_object_id(), UI_KEY_MAPPING),
        ),
        _ => Vec::new(),
    }
}

fn decode_key_mapping(stored: Option<&str>) -> Vec<u8> {
    stored.map_or_default(|stored| {
        stored
            .split('\t')
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse::<i8>().ok())
            .map(i8::cast_unsigned)
            .collect()
    })
}
