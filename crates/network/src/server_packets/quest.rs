use super::opcodes;
use commons::network::{
    Field::{I32, Str, U8},
    Opcode,
};
use commons::number::ToNumber;

/// `source` is the object the sound is bound to; an all-zero `at` plays it
/// flat.
fn sound(kind: i32, file: &str, source: Option<i32>, at: (i32, i32, i32)) -> Vec<u8> {
    opcodes::PLAY_SOUND.packet(&[
        I32(kind),
        Str(file),
        I32(i32::from(source.is_some())),
        I32(source.unwrap_or(0)),
        I32(at.0),
        I32(at.1),
        I32(at.2),
        I32(0),
    ])
}

#[must_use]
pub fn play_sound(sound_file: &str) -> Vec<u8> {
    sound(0, sound_file, None, (0, 0, 0))
}

/// Music is type 1 at a zero position. It is not interchangeable with a quest
/// sound (type 0).
#[must_use]
pub fn play_music(sound_file: &str) -> Vec<u8> {
    sound(1, sound_file, None, (0, 0, 0))
}

#[must_use]
pub fn play_npc_voice(voice: &str) -> Vec<u8> {
    sound(3, voice, None, (0, 0, 0))
}

#[must_use]
pub fn play_sound_at(sound_file: &str, object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    sound(1, sound_file, Some(object_id), (x, y, z))
}

#[must_use]
pub fn play_ship_sound(boat_object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    const FILE: &str = "itemsound.ship_arrival_departure";
    sound(0, FILE, Some(boat_object_id), (x, y, z))
}

pub mod quest_sounds {
    pub const ACCEPT: &str = "ItemSound.quest_accept";
    pub const MIDDLE: &str = "ItemSound.quest_middle";
    pub const TUTORIAL: &str = "ItemSound.quest_tutorial";
    pub const FINISH: &str = "ItemSound.quest_finish";
    pub const ITEMGET: &str = "ItemSound.quest_itemget";
    pub const JACKPOT: &str = "ItemSound.quest_jackpot";
    pub const BEFORE_BATTLE: &str = "ItemSound.quest_before_battle";
    /// The client's file is spelled "elcroki"; keep it.
    pub const ELROKI_SONG_FULL: &str = "EtcSound.elcroki_song_full";
    pub const SIREN: &str = "ItemSound3.sys_siren";
    pub const WINGFLAP: &str = "AmbSound.t_wingflap_04";
    pub const THUNDER: &str = "AmbSound.thunder_02";
    pub const BROKEN_KEY: &str = "ItemSound2.broken_key";
    pub const ENCHANT_SUCCESS: &str = "ItemSound3.sys_enchant_success";
    pub const ENCHANT_FAILED: &str = "ItemSound3.sys_enchant_failed";
    pub const BS08_A: &str = "BS08_A";
}

#[must_use]
pub fn play_tutorial_voice(voice: &str, x: i32, y: i32, z: i32) -> Vec<u8> {
    sound(2, voice, None, (x, y, z))
}

#[must_use]
pub fn tutorial_show_html(html: &str) -> Vec<u8> {
    const NORMAL_WINDOW: i32 = 1;
    opcodes::TUTORIAL_SHOW_HTML.packet(&[I32(NORMAL_WINDOW), Str(&super::npc::set_html(html))])
}

#[must_use]
pub fn tutorial_show_client_page(path: &str) -> Vec<u8> {
    const LARGE_WINDOW: i32 = 2;
    opcodes::TUTORIAL_SHOW_HTML.packet(&[I32(LARGE_WINDOW), Str(path)])
}

#[must_use]
pub fn tutorial_show_question_mark(mark_id: i32, mark_type: u8) -> Vec<u8> {
    opcodes::TUTORIAL_SHOW_QUESTION_MARK.packet(&[U8(mark_type), I32(mark_id)])
}

#[must_use]
pub fn tutorial_close_html() -> Vec<u8> {
    opcodes::TUTORIAL_CLOSE_HTML.packet(&[])
}

#[must_use]
pub fn ex_tutorial_show_id(id: i32) -> Vec<u8> {
    opcodes::EX_TUTORIAL_SHOW_ID.ints(&[id])
}

#[must_use]
pub fn ex_show_usm(video_id: i32) -> Vec<u8> {
    opcodes::EX_SHOW_USM.ints(&[video_id])
}

#[must_use]
pub fn ex_show_channeling_effect(caster: i32, target: i32, state: i32) -> Vec<u8> {
    opcodes::EX_SHOW_CHANNELING_EFFECT.ints(&[caster, target, state])
}

#[must_use]
pub fn ex_call_to_change_class(class_id: i32, show_message: bool) -> Vec<u8> {
    opcodes::EX_CALL_TO_CHANGE_CLASS.ints(&[class_id, i32::from(show_message), 1])
}

#[must_use]
pub fn ex_change_to_awakened_class(class_id: i32) -> Vec<u8> {
    opcodes::EX_CHANGE_TO_AWAKENED_CLASS.ints(&[class_id])
}

/// `start_time` and `end_time` are in seconds.
#[must_use]
pub fn ex_send_ui_event(
    object_id: i32,
    hide: bool,
    count_up: bool,
    start_time: i32,
    end_time: i32,
    npc_string_id: i32,
) -> Vec<u8> {
    let values = [
        i32::from(count_up),
        start_time / 60,
        start_time % 60,
        end_time / 60,
        end_time % 60,
    ];
    ex_send_ui_event_of_type(object_id, i32::from(hide), values, npc_string_id, &[])
}

#[must_use]
pub fn ex_show_seed_map_info(sod_state: i32) -> Vec<u8> {
    opcodes::EX_SHOW_SEED_MAP_INFO.ints(&[2, 1, 2770 + sod_state, 2, 2766])
}

#[must_use]
pub fn ex_send_ui_event_of_type(
    object_id: i32,
    kind: i32,
    values: [i32; 5],
    npc_string_id: i32,
    params: &[&str],
) -> Vec<u8> {
    let mut w = opcodes::EX_SEND_UI_EVENT.writer();
    w.write_i32(object_id);
    w.write_i32(kind);
    w.write_i32(0);
    w.write_i32(0);
    for value in values {
        w.write_string(&value.to_string());
    }
    w.write_i32(npc_string_id);
    for param in params {
        w.write_string(param);
    }
    w.into_bytes()
}

/// Each entry is `(id, is NpcStringId, count)`; an NPC id is sent + 1000000.
#[must_use]
pub fn ex_quest_npc_log_list(quest_id: i32, entries: &[(i32, bool, i32)]) -> Vec<u8> {
    let mut w = opcodes::EX_QUEST_NPC_LOG_LIST.writer();
    w.write_i32(quest_id);
    w.write_u8(entries.len().to_u8());
    for &(id, is_npc_string, count) in entries {
        w.write_i32(if is_npc_string { id } else { id + 1_000_000 });
        w.write_u8(u8::from(is_npc_string));
        w.write_i32(count);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_show_quest_info() -> Vec<u8> {
    opcodes::EX_SHOW_QUEST_INFO.packet(&[])
}

/// Send after every quest condition change.
#[must_use]
pub fn ex_show_quest_mark(quest_id: i32, quest_state: i32) -> Vec<u8> {
    opcodes::EX_SHOW_QUEST_MARK.ints(&[quest_id, quest_state])
}

/// For the html of quests with `0 < id < 20000`.
#[must_use]
pub fn ex_npc_quest_html_message(npc_object_id: i32, html: &str, quest_id: i32) -> Vec<u8> {
    opcodes::EX_NPC_QUEST_HTML_MESSAGE.packet(&[
        I32(npc_object_id),
        Str(&super::npc::set_html(html)),
        I32(quest_id),
    ])
}
