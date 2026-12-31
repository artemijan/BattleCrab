use crate::game_loop::session::{ClientSession, InLobby, Session};
use crate::game_loop::world::World;
use network::client_packets as cp;
use network::server_packets;

const DELETE_FAIL_PLEDGE_MEMBER: i32 = 2;
const DELETE_FAIL_PLEDGE_MASTER: i32 = 3;
const DELETE_FAIL_COMMISSION: i32 = 5;
const DELETE_FAIL_MENTOR: i32 = 6;
const DELETE_FAIL_MENTEE: i32 = 7;
const DELETE_FAIL_MAIL: i32 = 8;

fn mails_in_progress(world: &World, char_id: i32) -> usize {
    world
        .mail
        .messages
        .values()
        .filter(|m| m.mail_type == data::model::mail::MailType::Regular)
        .filter(|m| m.has_attachments && !m.returned)
        .filter(|m| {
            (m.receiver_id == char_id && !m.deleted_by_receiver)
                || (m.sender_id == char_id && !m.deleted_by_sender)
        })
        .count()
}

fn delete_refusal(world: &World, char_id: i32, clan_id: i32) -> Option<i32> {
    if crate::game_loop::social::mentoring::is_mentor(world, char_id) {
        return Some(DELETE_FAIL_MENTOR);
    }
    if crate::game_loop::social::mentoring::is_mentee(world, char_id) {
        return Some(DELETE_FAIL_MENTEE);
    }
    if crate::game_loop::commerce::commission::has_listings(world, char_id) {
        return Some(DELETE_FAIL_COMMISSION);
    }
    if mails_in_progress(world, char_id) > 0 {
        return Some(DELETE_FAIL_MAIL);
    }
    let clan = world.clans.get(&clan_id).filter(|_| clan_id > 0)?;
    Some(if clan.leader_id == char_id {
        DELETE_FAIL_PLEDGE_MASTER
    } else {
        DELETE_FAIL_PLEDGE_MEMBER
    })
}

fn lobby_and_slot<'w>(
    world: &'w World,
    client_id: u32,
    body: &[u8],
) -> Option<(&'w Session<InLobby>, i32)> {
    let slot = cp::session::read_char_slot(body)?;
    match world.clients.get(&client_id) {
        Some(ClientSession::InLobby(s)) => Some((s, slot)),
        _ => None,
    }
}

/// Whatever the outcome, the character list is sent again with the first slot
/// highlighted. No flood protector on this packet.
pub(crate) fn handle_character_delete(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((s, slot)) = lobby_and_slot(world, client_id, body) else {
        return;
    };
    let account = s.account().to_string();
    let Some(chr) = s.char_at(slot) else {
        s.send(server_packets::char_delete_fail(1));
        reload_list_first_active(world, client_id, account);
        return;
    };
    let (char_id, char_name) = (chr.object_id, chr.name.clone());
    if let Some(reason) = delete_refusal(world, char_id, chr.clan_id) {
        s.send(server_packets::char_delete_fail(reason));
        reload_list_first_active(world, client_id, account);
        return;
    }
    s.send(server_packets::char_delete_success());
    // A select of this character still waiting for its row, read before the
    // deletion, must not bring it into the world.
    if let Some(ClientSession::InLobby(s)) = world.clients.get_mut(&client_id)
        && s.state.pending_select.is_some_and(|p| p.char_id == char_id)
    {
        s.state.pending_select = None;
    }
    crate::game_loop::net::record_accounting(world, client_id, "char_delete", Some(&char_name));
    crate::game_loop::mail::on_character_deleted(world, &char_name);
    if world.delete_days == 0 {
        let _ = world.db.send(db::DbCommand::DeleteCharacter { char_id });
        reload_list_first_active(world, client_id, account);
    } else {
        set_list_first_active(world, client_id);
        let delete_time = commons::util::now_millis() + i64::from(world.delete_days) * 86_400_000;
        let _ = world.db.send(db::DbCommand::MarkDelete {
            client_id,
            account,
            char_id,
            delete_time,
        });
    }
}

fn set_list_first_active(world: &mut World, client_id: u32) {
    if let Some(ClientSession::InLobby(s)) = world.clients.get_mut(&client_id) {
        s.state.next_active_id = 0;
    }
}

fn reload_list_first_active(world: &mut World, client_id: u32, account: String) {
    set_list_first_active(world, client_id);
    let _ = world
        .db
        .send(db::DbCommand::LoadCharacters { client_id, account });
}

pub(crate) fn handle_character_restore(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((s, slot)) = lobby_and_slot(world, client_id, body) else {
        return;
    };
    let account = s.account().to_string();
    let Some(chr) = s.char_at(slot) else {
        reload_list_first_active(world, client_id, account);
        return;
    };
    let char_id = chr.object_id;
    crate::game_loop::net::record_accounting(world, client_id, "char_restore", Some(&chr.name));
    set_list_first_active(world, client_id);
    let _ = world.db.send(db::DbCommand::RestoreCharacter {
        client_id,
        account,
        char_id,
    });
}
