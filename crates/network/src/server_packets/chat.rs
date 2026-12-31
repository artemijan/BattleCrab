use super::opcodes;
use commons::network::{
    Field::{I32, Str},
    Opcode,
};

#[must_use]
pub fn ex_world_chat_cnt(points_left: i32) -> Vec<u8> {
    opcodes::EX_WORLD_CHAT_CNT.ints(&[points_left])
}

/// NPC string id -1 means literal text. Only player whispers carry
/// `whisper_tail` (relation mask, sender level); the level is left out when the
/// mask has the GM bit 0x10.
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
    w.write_i32(-1);
    w.write_string(text);
    if let Some((mask, level)) = whisper_tail {
        w.write_u8(mask);
        if mask & 0x10 == 0 {
            w.write_byte(level);
        }
    }
    w.into_bytes()
}

#[must_use]
pub fn petition_vote() -> Vec<u8> {
    opcodes::PETITION_VOTE.packet(&[])
}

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
        I32(0),
        I32(chat_type.client_id()),
        Str(speaker_name),
        Str(text),
    ])
}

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

/// The sender name slot gets the raw `char_id` int: for a small id the client
/// reads it as an empty string and then the message id.
#[must_use]
pub fn creature_say_system(
    chat_type: data::enums::ChatType,
    char_id: i32,
    message_id: i32,
) -> Vec<u8> {
    opcodes::SAY2.ints(&[0, chat_type.client_id(), char_id, message_id])
}
