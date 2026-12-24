//! Quest packets and quest sounds.

use commons::network::PacketWriter;

use super::opcodes;

/// Port of `serverpackets/PlaySound`'s quest-sound shape (`new
/// PlaySound(soundFile)`): every non-string field 0.
pub fn play_sound(sound_file: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLAY_SOUND);
    w.write_i32(0); // 0 for quest sounds
    w.write_string(sound_file);
    w.write_i32(0); // 1 for ship sounds
    w.write_i32(0); // ship object id
    w.write_i32(0); // x
    w.write_i32(0); // y
    w.write_i32(0); // z
    w.write_i32(0);
    w.into_bytes()
}

/// `new PlaySound(1, soundFile, 0, 0, 0, 0, 0)` — the **music** shape: type 1
/// like the positioned roars, but with the ship/position fields left at zero
/// so the track plays flat rather than attenuating with distance. The boss
/// lair themes use it.
///
/// Distinct from [`play_sound`], which writes type **0** — the quest-sound
/// form. The client treats the two differently, so a lair theme sent as a
/// quest sound is not the same packet with a cosmetic difference.
pub fn play_music(sound_file: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLAY_SOUND);
    w.write_i32(1);
    w.write_string(sound_file);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}

/// `new PlaySound(3, soundFile, 0, 0, 0, 0, 0)`: an NPC's spoken line.
pub fn play_npc_voice(voice: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLAY_SOUND);
    w.write_i32(3);
    w.write_string(voice);
    for _ in 0..6 {
        w.write_i32(0);
    }
    w.into_bytes()
}

/// Port of the positioned `PlaySound` shape (`new PlaySound(1, soundFile, 1,
/// objectId, x, y, z)`) — the grand-boss roars are anchored to the boss so the
/// client attenuates them by distance instead of playing them flat.
pub fn play_sound_at(sound_file: &str, object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLAY_SOUND);
    w.write_i32(1);
    w.write_string(sound_file);
    w.write_i32(1);
    w.write_i32(object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(0);
    w.into_bytes()
}

/// A ferry's `new PlaySound(0, "itemsound.ship_arrival_departure", 1,
/// boatId, dockX, dockY, dockZ)`: type 0, bound to the ship, placed at the
/// harbor.
pub fn play_ship_sound(boat_object_id: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLAY_SOUND);
    w.write_i32(0);
    w.write_string("itemsound.ship_arrival_departure");
    w.write_i32(1);
    w.write_i32(boat_object_id);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(0);
    w.into_bytes()
}

/// The `QuestSound` file names this slice plays.
pub mod quest_sounds {
    pub const ACCEPT: &str = "ItemSound.quest_accept";
    pub const MIDDLE: &str = "ItemSound.quest_middle";
    pub const TUTORIAL: &str = "ItemSound.quest_tutorial";
    pub const FINISH: &str = "ItemSound.quest_finish";
    pub const ITEMGET: &str = "ItemSound.quest_itemget";
    pub const JACKPOT: &str = "ItemSound.quest_jackpot";
    /// `QuestSound.ITEMSOUND_QUEST_BEFORE_BATTLE` — played when a quest
    /// conjures something hostile (quest 416's Durka Spirit).
    pub const BEFORE_BATTLE: &str = "ItemSound.quest_before_battle";
    /// `QuestSound.ETCSOUND_ELROKI_SONG_FULL` — the Elroki flute cue (quest
    /// 111). The client sound name has the "elcroki" spelling; keep it.
    pub const ELROKI_SONG_FULL: &str = "EtcSound.elcroki_song_full";
    /// `QuestSound.ITEMSOUND_SIREN` — the Cruma Tower alarm (quests 184, 185).
    pub const SIREN: &str = "ItemSound3.sys_siren";
    /// `QuestSound.AMBSOUND_WINGFLAP` / `AMBSOUND_THUNDER` — quest 115.
    pub const WINGFLAP: &str = "AmbSound.t_wingflap_04";
    pub const THUNDER: &str = "AmbSound.thunder_02";
    /// `QuestSound.ITEMSOUND_BROKEN_KEY` / `ITEMSOUND_ENCHANT_SUCCESS` /
    /// `ITEMSOUND_ENCHANT_FAILED` — quest 648's ice shelf.
    pub const BROKEN_KEY: &str = "ItemSound2.broken_key";
    pub const ENCHANT_SUCCESS: &str = "ItemSound3.sys_enchant_success";
    pub const ENCHANT_FAILED: &str = "ItemSound3.sys_enchant_failed";
    /// `QuestSound.BS08_A` — Latana wakes.
    pub const BS08_A: &str = "BS08_A";
}

/// Port of the tutorial-voice `PlaySound` shape (`new PlaySound(2, voice, 0,
/// 0, x, y, z)` — Java `AbstractScript.playTutorialVoice` anchors the voice
/// line at the player's own position).
pub fn play_tutorial_voice(voice: &str, x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLAY_SOUND);
    w.write_i32(2);
    w.write_string(voice);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(0);
    w.into_bytes()
}

/// Port of `serverpackets/TutorialShowHtml` (0xA6): the tutorial window.
/// `type` is 1 (NORMAL_WINDOW).
pub fn tutorial_show_html(html: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::TUTORIAL_SHOW_HTML);
    w.write_i32(1); // NORMAL_WINDOW
    w.write_string(&super::npc::set_html(html));
    w.into_bytes()
}

/// `TutorialShowHtml` with `LARGE_WINDOW`: a help page out of the client's
/// own files (`..\\L2Text\\…`).
pub fn tutorial_show_client_page(path: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::TUTORIAL_SHOW_HTML);
    w.write_i32(2); // LARGE_WINDOW
    w.write_string(path);
    w.into_bytes()
}

/// Port of `serverpackets/TutorialShowQuestionMark` (0xA7). This build writes
/// a leading mark-type byte before the mark id (a later-chronicle field the
/// Mobius build keeps; the paired client packet 0x87 reads the same layout) —
/// The scripts send type 0.
pub fn tutorial_show_question_mark(mark_id: i32, mark_type: u8) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::TUTORIAL_SHOW_QUESTION_MARK);
    w.write_u8(mark_type);
    w.write_i32(mark_id);
    w.into_bytes()
}

/// Port of `serverpackets/TutorialCloseHtml` (0xA9). No body.
pub fn tutorial_close_html() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::TUTORIAL_CLOSE_HTML);
    w.into_bytes()
}

/// Port of `serverpackets/ExTutorialShowId`: the client's built-in tutorial
/// step `id`.
pub fn ex_tutorial_show_id(id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_TUTORIAL_SHOW_ID);
    w.write_i32(id);
    w.into_bytes()
}

/// Port of `serverpackets/ExShowUsm`: the client plays USM video
/// `video_id` (`ExShowUsm.SECOND_TRANSFER_QUEST` is 4).
pub fn ex_show_usm(video_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_USM);
    w.write_i32(video_id);
    w.into_bytes()
}

/// Port of `serverpackets/ExShowChannelingEffect`: the chain between two
/// creatures.
pub fn ex_show_channeling_effect(caster: i32, target: i32, state: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_CHANNELING_EFFECT);
    w.write_i32(caster);
    w.write_i32(target);
    w.write_i32(state);
    w.into_bytes()
}

/// Port of `serverpackets/ExCallToChangeClass`: the call to awaken as
/// `class_id`. The last number is Java's own "1 it's optional".
pub fn ex_call_to_change_class(class_id: i32, show_message: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CALL_TO_CHANGE_CLASS);
    w.write_i32(class_id);
    w.write_i32(i32::from(show_message));
    w.write_i32(1);
    w.into_bytes()
}

/// Port of `serverpackets/ExChangeToAwakenedClass`.
pub fn ex_change_to_awakened_class(class_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CHANGE_TO_AWAKENED_CLASS);
    w.write_i32(class_id);
    w.into_bytes()
}

/// Port of `serverpackets/ExSendUIEvent(player, hide, countUp, startTime,
/// endTime, npcString)`: the times are seconds, split into minutes and
/// seconds on the wire, and travel as strings.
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

/// `ExShowSeedMapInfo`: the seeds and the system message that names the state
/// of each. The Seed of Infinity has none.
pub fn ex_show_seed_map_info(sod_state: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_SEED_MAP_INFO);
    w.write_i32(2);
    w.write_i32(1);
    w.write_i32(2770 + sod_state);
    w.write_i32(2);
    w.write_i32(2766);
    w.into_bytes()
}

/// `ExSendUIEvent` with its type and its five values as they are: each type
/// but the timers reads them in its own way.
pub fn ex_send_ui_event_of_type(
    object_id: i32,
    kind: i32,
    values: [i32; 5],
    npc_string_id: i32,
    params: &[&str],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SEND_UI_EVENT);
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

/// `new PlaySound(3, soundFile, 0, 0, 0, 0, 0)` — the NPC voice-line shape
/// the Ertheia quests use (`Npcdialog1.*`).
pub fn play_voice(sound_file: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::PLAY_SOUND);
    w.write_i32(3);
    w.write_string(sound_file);
    for _ in 0..6 {
        w.write_i32(0);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExQuestNpcLogList`: per entry the id (an NPC id
/// plus 1,000,000, or an `NpcStringId`), whether it is an `NpcStringId`, and
/// the count.
pub fn ex_quest_npc_log_list(quest_id: i32, entries: &[(i32, bool, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_QUEST_NPC_LOG_LIST);
    w.write_i32(quest_id);
    w.write_u8(entries.len() as u8);
    for &(id, is_npc_string, count) in entries {
        w.write_i32(if is_npc_string { id } else { id + 1_000_000 });
        w.write_u8(u8::from(is_npc_string));
        w.write_i32(count);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExShowQuestInfo` — opens the client's quest
/// information window (the Adventure Guildsman's quest list).
pub fn ex_show_quest_info() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_QUEST_INFO);
    w.into_bytes()
}

/// Port of `serverpackets/ExShowQuestMark` — the on-screen quest marker,
/// sent after every cond change (Java `QuestState.setCond`).
pub fn ex_show_quest_mark(quest_id: i32, quest_state: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_QUEST_MARK);
    w.write_i32(quest_id);
    w.write_i32(quest_state);
    w.into_bytes()
}

/// Port of `serverpackets/NpcQuestHtmlMessage` — the quest-window variant of
/// `NpcHtmlMessage`, used for `.htm` results of quests with `0 < id < 20000`
/// (`Quest.showHtmlFile`'s `questwindow` branch).
pub fn ex_npc_quest_html_message(npc_object_id: i32, html: &str, quest_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_NPC_QUEST_HTML_MESSAGE);
    w.write_i32(npc_object_id);
    w.write_string(&super::npc::set_html(html));
    w.write_i32(quest_id);
    w.into_bytes()
}
