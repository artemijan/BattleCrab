//! The clan roster packets — `PledgeShowMemberListAll` and its
//! `sendAllTo` burst — whose online flags are resolved live against the
//! session table.

use commons::network::PacketWriter;
use commons::number::ToNumber;

use network::server_packets::{PledgeStanding, opcodes, pledge_show_member_list_update};

/// Port of `serverpackets/PledgeShowMemberListAll` — the whole clan roster,
/// with per-member online status resolved live against the world registry.
///
/// Salvation sends one packet for every member whatever their unit: the
/// sub-pledge flag, unit id, sex, race and sponsor fields are all hard 0, and
/// the unit a member sits in follows as a [`pledge_show_member_list_update`]
/// (see [`pledge_show_member_list_send_all`]).
pub(crate) fn pledge_show_member_list_all(
    server_id: i32,
    clan: &data::model::clan::Clan,
    standing: PledgeStanding,
    clients: &crate::game_loop::session::ClientTable,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLEDGE_SHOW_MEMBER_LIST_ALL);
    w.write_i32(0); // isSubPledge
    w.write_i32(clan.id);
    w.write_i32(server_id); // Config.SERVER_ID
    w.write_i32(0);
    w.write_string(&clan.name);
    w.write_string(clan.leader_name());
    network::server_packets::write_pledge_state(&mut w, clan, standing);
    w.write_i32(0); // territory castle id
    w.write_i32(clan.members.len().to_i32());
    for m in &clan.members {
        let online = clients.client_of_player(m.char_id).is_some();
        w.write_string(&m.name);
        w.write_i32(m.level);
        w.write_i32(m.class_id);
        w.write_i32(0); // sex
        w.write_i32(0); // race
        w.write_i32(if online { m.char_id } else { 0 });
        w.write_i32(0);
        w.write_u8(0);
    }
    w.into_bytes()
}

/// Java `PledgeShowMemberListAll.sendAllTo(player)`: the roster, then an
/// update for every member outside the main pledge so the client files them
/// under their unit.
///
/// A member counts as online when a client drives them — Java
/// `ClanMember.isOnline` is false for a detached client, so an offline shop
/// shows as offline.
pub(crate) fn pledge_show_member_list_send_all(
    server_id: i32,
    clan: &data::model::clan::Clan,
    standing: PledgeStanding,
    clients: &crate::game_loop::session::ClientTable,
) -> Vec<Vec<u8>> {
    let mut out = vec![pledge_show_member_list_all(
        server_id, clan, standing, clients,
    )];
    out.extend(clan.members.iter().filter(|m| m.pledge_type != 0).map(|m| {
        let online = clients.client_of_player(m.char_id).is_some();
        pledge_show_member_list_update(m, online)
    }));
    out
}
