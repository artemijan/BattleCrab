//! The pledge V2 clan announcement: `RequestExPledgeAnnounce` (ex 0x14B)
//! and `RequestExPledgeAnnounceSet` (ex 0x14C), over the same
//! `clan_notices` row the community board's clan notice edits.

use crate::db::DbCommand;
use crate::game_loop::helpers::{send_sm_to_client, send_to_client};
use crate::model::Player;
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;
use commons::network::PacketReader;

/// Java `Clan.MAX_NOTICE_LENGTH`.
const MAX_NOTICE_LENGTH: usize = 8192;

/// Java `Clan.getNotice`: the stored notice as it may be shown. A text
/// holding both "action" and "bypass" (any case) reads as empty — the bypass
/// exploit check — and every `<...>` tag is stripped (`replaceAll("<.*?>",
/// "")`, where `.` stops at a line break). Every reader of the notice goes
/// through this: the board's member view and edit box, the login popup and
/// `ExPledgeAnnounce`.
pub(crate) fn sanitised_notice(raw: &str) -> String {
    let lower = raw.to_lowercase();
    if lower.contains("action") && lower.contains("bypass") {
        return String::new();
    }
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' {
            // The nearest `>` on the same line closes the tag.
            let close = chars[i + 1..]
                .iter()
                .position(|&c| {
                    matches!(c, '>' | '\n' | '\r' | '\u{0085}' | '\u{2028}' | '\u{2029}')
                })
                .map(|off| i + 1 + off)
                .filter(|&j| chars[j] == '>');
            if let Some(j) = close {
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Java `Clan.storeNotice`: a notice longer than 8192 UTF-16 units is cut to
/// 8191.
pub(crate) fn truncated_notice(notice: String) -> String {
    if notice.encode_utf16().count() > MAX_NOTICE_LENGTH {
        let units: Vec<u16> = notice.encode_utf16().take(MAX_NOTICE_LENGTH - 1).collect();
        return String::from_utf16_lossy(&units);
    }
    notice
}

fn sender_clan(world: &World, client_id: u32) -> Option<i32> {
    let oid = world.player_oid(client_id)?;
    let clan_id = world.objects.get_component::<Player>(&oid)?.clan_id;
    world.clans.contains_key(&clan_id).then_some(clan_id)
}

fn send_show_info_update(world: &World, client_id: u32, clan_id: i32) {
    if let Some(clan) = world.clans.get(&clan_id) {
        let pkt = server_packets::ex_pledge_show_info_update(clan, &world.data.clan_levels);
        send_to_client(world, client_id, pkt);
    }
}

/// `RequestExPledgeAnnounce`: `ExPledgeShowInfoUpdate`, then the notice.
pub(crate) fn handle_announce(world: &mut World, client_id: u32) {
    let Some(clan_id) = sender_clan(world, client_id) else {
        return;
    };
    send_show_info_update(world, client_id, clan_id);
    let (enabled, notice) = world
        .clan_notices
        .get(&clan_id)
        .cloned()
        .unwrap_or_default();
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_announce(&sanitised_notice(&notice), enabled),
    );
}

/// `RequestExPledgeAnnounceSet`: the leader sets the notice and its flag.
/// Fixed (F12): Java let any member rewrite it. The gate matches the
/// community board's notice edit, and anyone else gets SM 794.
/// `Clan.storeNotice` cuts a notice longer than 8192 characters to 8191.
/// Java stores twice (`setNoticeEnabled`, then `setNotice`); the port writes
/// the final row once.
pub(crate) fn handle_announce_set(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(notice), Some(show)) = (r.read_sized_string(), r.read_u8()) else {
        return;
    };
    let Some(clan_id) = sender_clan(world, client_id) else {
        return;
    };
    let is_leader = world
        .player_oid(client_id)
        .is_some_and(|oid| world.clans[&clan_id].leader_id == oid);
    if !is_leader {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
            &[],
        );
        return;
    }
    let notice = truncated_notice(notice);
    let enabled = show != 0;
    world
        .clan_notices
        .insert(clan_id, (enabled, notice.clone()));
    let _ = world.db.send(DbCommand::SaveClanNotice {
        clan_id,
        enabled,
        notice,
    });
    send_show_info_update(world, client_id, clan_id);
}
