//! Chat packet (`CreatureSay`).

use super::opcodes;
use commons::network::{
    Field::{I32, Str},
    Opcode,
};

/// Port of `serverpackets/ExWorldChatCnt` — how many world-chat lines the
/// player has left today.
///
/// Java computes the number in the *constructor*, from the player it is handed:
/// `level < WORLD_CHAT_MIN_LEVEL ? 0 : max(points - used, 0)`. Taking the
/// already-resolved count as an argument keeps that arithmetic in one place
/// (`game_loop::social::chat::channels::world_chat_points_left`) instead of duplicating the
/// level check at each of the three call sites.
#[must_use]
pub fn ex_world_chat_cnt(points_left: i32) -> Vec<u8> {
    opcodes::EX_WORLD_CHAT_CNT.ints(&[points_left])
}

/// Port of `serverpackets/CreatureSay` (the plain-text player branch):
/// sender object id, chat channel, sender name, the `NpcString` id slot (-1 =
/// literal text), the text — and, for player WHISPERs only, the trailing
/// receiver-relation mask byte + sender level (`whisper_tail`; the level is
/// left out when the mask carries the GM bit 0x10).
#[must_use]
pub fn creature_say(
    sender_object_id: i32,
    chat_type: data::enums::ChatType,
    sender_name: &str,
    text: &str,
    whisper_tail: Option<(u8, i32)>,
) -> Vec<u8> {
    let mut w = opcodes::SAY2.writer();
    w.write_i32(sender_object_id);
    w.write_i32(chat_type.client_id());
    w.write_string(sender_name);
    w.write_i32(-1); // NpcString id — plain text
    w.write_string(text);
    if let Some((mask, level)) = whisper_tail {
        w.write_u8(mask);
        if mask & 0x10 == 0 {
            w.write_u8(level.cast_unsigned() as u8);
        }
    }
    w.into_bytes()
}

/// Port of `PetitionVotePacket` (G31) — the empty opcode-only packet that
/// prompts the petitioner's feedback dialog once a consultation ends.
#[must_use]
pub fn petition_vote() -> Vec<u8> {
    opcodes::PETITION_VOTE.packet(&[])
}

/// Port of `Snoop` (G31) — one eavesdropped chat line delivered to a snooping
/// GM: the snooped player's id + name, the channel, and the actual speaker +
/// text (for whispers the speaker differs from the snooped player).
#[must_use]
pub fn snoop(
    snooped_object_id: i32,
    snooped_name: &str,
    chat_type: data::enums::ChatType,
    speaker_name: &str,
    text: &str,
) -> Vec<u8> {
    opcodes::SNOOP.packet(&[
        I32(snooped_object_id),
        Str(snooped_name),
        I32(0), // `CreatureID`: the snoop window reads it but never uses it
        I32(chat_type.client_id()),
        Str(speaker_name),
        Str(text),
    ])
}

/// Port of `CreatureSay(Creature, ChatType, NpcStringId)` with its
/// `addStringParameter`s: the speaker's object id and name, the `NpcString` id,
/// then each parameter (no text). Java's NPC scripts use it where most send
/// an `NpcSay`; unlike `NpcSay` it is a `CreatureSay`, so a snooped receiver
/// mirrors it.
#[must_use]
pub fn creature_say_npc_string(
    sender_object_id: i32,
    chat_type: data::enums::ChatType,
    sender_name: &str,
    npc_string_id: i32,
    params: &[&str],
) -> Vec<u8> {
    let mut w = opcodes::SAY2.writer();
    w.write_i32(sender_object_id);
    w.write_i32(chat_type.client_id());
    w.write_string(sender_name);
    w.write_i32(npc_string_id);
    for p in params {
        w.write_string(p);
    }
    w.into_bytes()
}

/// Port of `CreatureSay(ChatType, int charId, SystemMessageId)` — the
/// system-message branch (no `Creature` sender, no literal text). Java writes
/// the sender-name slot as the raw `charId` int (the `_senderName == null`
/// branch): for a small id the high two bytes are zero, so the client reads it
/// as an (empty) UTF-16 string and then the message id. Used for the ferry
/// boarding/departure announcements (`charId` 801, `ChatType::Boat`).
#[must_use]
pub fn creature_say_system(
    chat_type: data::enums::ChatType,
    char_id: i32,
    message_id: i32,
) -> Vec<u8> {
    opcodes::SAY2.ints(&[
        0, // sender object id — no Creature sender
        chat_type.client_id(),
        char_id,    // name slot written as an int (senderName == null)
        message_id, // NpcString / system-message id, no trailing text
    ])
}
