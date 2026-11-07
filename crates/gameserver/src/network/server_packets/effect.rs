//! Environment / GM-effect broadcast packets: the atmosphere and screen-shake
//! effects the `AdminEffects` handler fires. Ported 1:1 from
//! `serverpackets/{Earthquake,SunRise,SunSet,ExRedSky,PlaySound}`.

use commons::network::PacketWriter;

use super::opcodes;

/// Port of `serverpackets/Earthquake` — a localised screen-shake centred on
/// `(x, y, z)`. Broadcast to the caster's surrounding regions.
pub fn earthquake(x: i32, y: i32, z: i32, intensity: i32, duration: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EARTHQUAKE);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(intensity);
    w.write_i32(duration);
    w.write_i32(0); // Unknown
    w.into_bytes()
}

/// Port of `serverpackets/SunRise` (day) — a bodyless static packet.
pub fn sun_rise() -> Vec<u8> {
    vec![opcodes::SUN_RISE]
}

/// Port of `serverpackets/SunSet` (night) — a bodyless static packet.
pub fn sun_set() -> Vec<u8> {
    vec![opcodes::SUN_SET]
}

/// Port of `serverpackets/ExRedSky` — the blood-red sky, `duration` seconds.
pub fn ex_red_sky(duration: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_RED_SKY);
    w.write_i32(duration);
    w.into_bytes()
}

/// `ExShowScreenMessage(String text, int position, int time)` — an on-screen
/// banner of free text for `time` ms at `position` (`TOP_CENTER = 2`).
///
/// This is the plain `writeImpl` (the localisation branch rewrites the packet
/// as it is sent, see `data::localisation`): the fixed field block then,
/// since `npcString == -1`, the raw text. `type = 2`, `sysMessageId = -1`, `size`,
/// `effect`, `fade`, and the three `unk`s are the `(text, time)` constructor's
/// defaults (all 0/false). For a client-side string see
/// [`ex_show_screen_message_npc_string`].
pub fn ex_show_screen_message(text: &str, position: i32, time: i32) -> Vec<u8> {
    let mut w = screen_message_header(position, time, -1, false);
    w.write_string(text);
    w.into_bytes()
}

/// `ExShowScreenMessage(SystemMessageId systemMsg, int position, int time)`:
/// the banner shows a client system message. Type 2 like the free-text form,
/// with `npcString = -1`, so Java's `writeString(null)` writes an empty
/// string as the tail.
pub fn ex_show_screen_message_sm(sm_id: i32, position: i32, time: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_SCREEN_MESSAGE);
    w.write_i32(2); // type
    w.write_i32(sm_id);
    w.write_i32(position);
    w.write_i32(0); // unk1
    w.write_i32(0); // size
    w.write_i32(0); // unk2
    w.write_i32(0); // unk3
    w.write_i32(0); // effect
    w.write_i32(time);
    w.write_i32(0); // fade
    w.write_i32(-1); // npcString
    w.write_string("");
    w.into_bytes()
}

/// `ExShowScreenMessage(String text, int position, int time, int size,
/// boolean fade, boolean showEffect)`: the free-text banner as type 1, with
/// its size and flags.
pub fn ex_show_screen_message_styled(
    text: &str,
    position: i32,
    time: i32,
    size: i32,
    fade: bool,
    show_effect: bool,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_SCREEN_MESSAGE);
    w.write_i32(1); // type
    w.write_i32(-1); // sysMessageId
    w.write_i32(position);
    w.write_i32(0); // unk1
    w.write_i32(size);
    w.write_i32(0); // unk2
    w.write_i32(0); // unk3
    w.write_i32(i32::from(show_effect));
    w.write_i32(time);
    w.write_i32(i32::from(fade));
    w.write_i32(-1); // npcString
    w.write_string(text);
    w.into_bytes()
}

/// Everything up to and including the `npcString` field — the whole packet but
/// its tail, which is the only part the two `ExShowScreenMessage` constructors
/// disagree on. `npc_string_id` of `-1` selects the free-text form.
fn screen_message_header(
    position: i32,
    time: i32,
    npc_string_id: i32,
    effect: bool,
) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SHOW_SCREEN_MESSAGE);
    w.write_i32(2); // type
    w.write_i32(-1); // sysMessageId
    w.write_i32(position);
    w.write_i32(0); // unk1
    w.write_i32(0); // size
    w.write_i32(0); // unk2
    w.write_i32(0); // unk3
    w.write_i32(i32::from(effect));
    w.write_i32(time);
    w.write_i32(0); // fade (false)
    w.write_i32(npc_string_id);
    w
}

/// `ExShowScreenMessage(NpcStringId npcString, int position, int time,
/// String... params)` — the same banner, but the text comes from the client's
/// own string table instead of the wire.
///
/// The field block is identical to [`ex_show_screen_message`]; only the tail
/// differs, and it is an either/or, not both: Java writes the free text **only
/// when `npcString == -1`**, and otherwise writes the parameter strings. So a
/// caller must not expect to send an npcString *and* a literal — passing an
/// empty `params` is the no-substitution case and writes nothing at all.
pub fn ex_show_screen_message_npc_string(
    npc_string_id: i32,
    position: i32,
    time: i32,
    params: &[&str],
) -> Vec<u8> {
    ex_show_screen_message_npc_string_effect(npc_string_id, position, time, false, params)
}

/// The `ExShowScreenMessage(npcString, position, time, showEffect, params)`
/// overload: [`ex_show_screen_message_npc_string`] with the effect flag.
pub fn ex_show_screen_message_npc_string_effect(
    npc_string_id: i32,
    position: i32,
    time: i32,
    show_effect: bool,
    params: &[&str],
) -> Vec<u8> {
    let mut w = screen_message_header(position, time, npc_string_id, show_effect);
    for p in params {
        w.write_string(p);
    }
    w.into_bytes()
}

/// `PopupEventHud.CATACOMBS`: the Seven Signs dungeons.
pub const POPUP_EVENT_HUD_CATACOMBS: i32 = 14;

/// `PopupEventHud(id, enabled)`: show or hide an event's HUD button.
pub fn ex_popup_event_hud(id: i32, enabled: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_POPUP_EVENT_HUD);
    w.write_i32(id);
    w.write_u8(u8::from(enabled));
    w.into_bytes()
}

/// `ExPVPMatchCCRecord` states (Java constants).
pub const PVP_MATCH_INITIALIZE: i32 = 0;
pub const PVP_MATCH_UPDATE: i32 = 1;
pub const PVP_MATCH_FINISH: i32 = 2;

/// `ExPVPMatchCCRecord(state, players)` — the TvT / command-channel scoreboard
/// (G28). `state` is 0 initialize / 1 update / 2 finish. `players` is
/// `(name, score)`, capped at the client's 25 slots and pre-sorted by the caller
/// (Java `Util.sortByValue(scores, descending)`).
pub fn ex_pvp_match_cc_record(state: i32, players: &[(&str, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PVP_MATCH_CCRECORD);
    w.write_i32(state); // 0 initialize, 1 update, 2 finish
    w.write_i32(players.len().min(25) as i32);
    for (name, score) in players.iter().take(25) {
        w.write_string(name);
        w.write_i32(*score);
    }
    w.into_bytes()
}

// `PlaySound` for the GM `//play_sound` reuses the quest-sound builder
// (`server_packets::play_sound`) — identical wire form.

/// A raw `MagicSkillUse` for the `//effect` / `//npc_use_skill` admin command,
/// where the animation source (`caster`) may be an NPC — so the
/// [`super::magic_skill_use`] builder, which takes a `&Player`, does not apply.
/// Java calls `new MagicSkillUse(target, activeChar, skill, level, hittime, 0)`:
/// the GM's *target* creature plays the animation and the *GM* is the packet's
/// target. `reuse_group = -1`, `reuse_delay = 0`, `actionId = -1` are the
/// 6-arg constructor's defaults (no reuse-icon greying, no action id).
pub fn magic_skill_use_raw(
    caster: (i32, i32, i32, i32), // animation source: (object_id, x, y, z)
    target: (i32, i32, i32, i32), // packet target: (object_id, x, y, z)
    skill_id: i32,
    skill_level: i32,
    hit_time: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::MAGIC_SKILL_USE);
    w.write_i32(0); // casting bar: NORMAL
    w.write_i32(caster.0);
    w.write_i32(target.0);
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.write_i32(hit_time);
    w.write_i32(-1); // reuse group (ungrouped)
    w.write_i32(0); // reuse delay
    w.write_i32(caster.1);
    w.write_i32(caster.2);
    w.write_i32(caster.3);
    w.write_i16(0); // isGroundTargetSkill
    w.write_i16(0); // no ground location
    w.write_i32(target.1);
    w.write_i32(target.2);
    w.write_i32(target.3);
    w.write_i32(0); // actionId used (actionId < 0 → 0)
    w.write_i32(0); // actionId
    w.write_i32(-1); // no ground location (protocol 306)
    w.into_bytes()
}
