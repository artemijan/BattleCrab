//! The variation window (`clientpackets/variation`). Java's handlers read a
//! `VariationRequest` that nothing in the server creates, and its open
//! handler is commented out, so all three answer nothing.

use commons::network::PacketReader;

use crate::world::World;

/// `ExVariationOpenUi`: Java's body is commented out.
pub(crate) fn handle_open_ui(_world: &mut World, _client_id: u32) {}

/// `ExVariationCloseUi`: removes a `VariationRequest`, of which there is
/// none.
pub(crate) fn handle_close_ui(_world: &mut World, _client_id: u32) {}

/// `ExApplyVariationOption`: the item and three options, for a
/// `VariationRequest` that never exists, so it returns.
pub(crate) fn handle_apply_option(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    if (0..4).any(|_| r.read_i32().is_none()) {
        return;
    }
    let _ = world.player_oid(client_id);
}
