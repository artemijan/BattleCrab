//! Environment / GM-effect broadcast packets: the atmosphere and screen-shake
//! effects the `AdminEffects` handler fires. Ported 1:1 from
//! `serverpackets/{Earthquake,SunRise,SunSet,ExRedSky,PlaySound}`.

use commons::network::PacketWriter;

use super::opcodes;

/// Port of `serverpackets/Earthquake` — a localised screen-shake centred on
/// `(x, y, z)`. Broadcast to the caster's surrounding regions.
/// Java's trailing int is left out: no client uses it.
pub fn earthquake(x: i32, y: i32, z: i32, intensity: i32, duration: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EARTHQUAKE);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(intensity);
    w.write_i32(duration);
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

/// Port of `serverpackets/ExChangeClientEffectInfo`: `kind` 0 is the zone's
/// state (the Ice Queen's throne hall whole, 1, or in ruins, 2).
pub fn ex_change_client_effect_info(kind: i32, key: i32, value: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CHANGE_CLIENT_EFFECT_INFO);
    w.write_i32(kind);
    w.write_i32(key);
    w.write_i32(value);
    w.into_bytes()
}

/// `ExShowScreenMessage(String text, int position, int time)` — an on-screen
/// banner of free text for `time` ms at `position` (`TOP_CENTER = 2`).
///
/// The `MULTILANG_ENABLE` localisation branch is skipped (off by default), so
/// this is the plain `writeImpl`: the fixed field block then, since
/// `npcString == -1`, the raw text. `type = 2`, `sysMessageId = -1`; the
/// font, colour, shadow, effect and fade fields are the `(text, time)`
/// constructor's defaults (all 0/false). For a client-side string see
/// [`ex_show_screen_message_npc_string`].
pub fn ex_show_screen_message(text: &str, position: i32, time: i32) -> Vec<u8> {
    let mut w = screen_message_header(position, time, -1, false);
    w.write_string(text);
    w.into_bytes()
}

/// `ExShowScreenMessage(String text, int position, int time, int size,
/// boolean fade, boolean showEffect)` — the **type 1** banner the PvP events
/// and the Happy Hours coin grant send: free text with its own size, fade and
/// effect flags.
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
    w.write_i32(size); // FontSize
    w.write_i32(0); // FontType
    w.write_i32(0); // MsgColor: 0 is drawn white
    w.write_i32(0); // ShadowType
    w.write_i32(i32::from(show_effect)); // BackgroundType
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
    w.write_i32(0); // FontSize
    w.write_i32(0); // FontType
    w.write_i32(0); // MsgColor: 0 is drawn white
    w.write_i32(0); // ShadowType
    w.write_i32(i32::from(effect)); // BackgroundType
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

/// `ExPVPMatchCCMyRecord`: the player's own points.
pub fn ex_pvp_match_cc_my_record(points: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PVP_MATCH_CCMY_RECORD);
    w.write_i32(points);
    w.into_bytes()
}

/// `ExPVPMatchCCRetire`: the scoreboard goes away.
pub fn ex_pvp_match_cc_retire() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PVP_MATCH_CCRETIRE);
    w.into_bytes()
}

/// One team on [`ex_pvp_match_record`]: its kills, and each member's name,
/// kills and deaths.
pub type MatchTeam = (i32, Vec<(String, i32, i32)>);

/// `ExPVPMatchRecord`: the Underground Coliseum's scoreboard, blue first.
/// `state` is one of the `PVP_MATCH_*`; `winner` is 1 blue, 2 red, 0 nobody.
pub fn ex_pvp_match_record(state: i32, winner: i32, teams: &[MatchTeam; 2]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PVP_MATCH_RECORD);
    w.write_i32(state);
    w.write_i32(winner);
    w.write_i32(match winner {
        0 => 0,
        1 => 2,
        _ => 1,
    });
    for (kills, _) in teams {
        w.write_i32(*kills);
    }
    for (_, members) in teams {
        w.write_i32(members.len() as i32);
        for (name, kills, deaths) in members {
            w.write_string(name);
            w.write_i32(*kills);
            w.write_i32(*deaths);
        }
    }
    w.into_bytes()
}

/// `ExPVPMatchUserDie`: the two kill counts, blue first.
pub fn ex_pvp_match_user_die(blue: i32, red: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_PVP_MATCH_USER_DIE);
    w.write_i32(blue);
    w.write_i32(red);
    w.into_bytes()
}

// `PlaySound` for the GM `//play_sound` reuses the quest-sound builder
// (`server_packets::play_sound`) — identical wire form.

/// A raw `MagicSkillUse` for the `//effect` / `//npc_use_skill` admin command,
/// where the animation source (`caster`) may be an NPC — so the
/// [`super::magic_skill_use`] builder, which takes a `&Player`, does not apply.
/// Java calls `new MagicSkillUse(target, activeChar, skill, level, hittime,
/// reuseDelay)`: the GM's *target* creature plays the animation and the *GM*
/// is the packet's target. `reuse_group = -1` and `actionId = -1` are the
/// 6-arg constructor's defaults (no action id); `reuse_delay` is the caller's
/// own `reuseDelay` argument.
/// `ground` is the caster's `getCurrentSkillWorldPosition()`, which the
/// constructor reads for every player caster (`None` for anyone else).
pub fn magic_skill_use_raw(
    caster: (i32, i32, i32, i32), // animation source: (object_id, x, y, z)
    target: (i32, i32, i32, i32), // packet target: (object_id, x, y, z)
    skill_id: i32,
    skill_level: i32,
    hit_time: i32,
    reuse_delay: i32,
    ground: Option<(i32, i32, i32)>,
) -> Vec<u8> {
    magic_skill_use_with_action(
        caster,
        target,
        skill_id,
        skill_level,
        hit_time,
        reuse_delay,
        -1,
        -1,
        ground,
    )
}

/// [`magic_skill_use_raw`] with Java's full constructor: the reuse group and
/// the trailing `actionId` (a summon's cast names the action-bar button,
/// `ActionData.getSkillActionId`, so the owner's client shows that button's
/// reuse; `-1`, anyone else, writes `0, 0`).
#[allow(clippy::too_many_arguments)]
pub fn magic_skill_use_with_action(
    caster: (i32, i32, i32, i32),
    target: (i32, i32, i32, i32),
    skill_id: i32,
    skill_level: i32,
    hit_time: i32,
    reuse_delay: i32,
    reuse_group: i32,
    action_id: i32,
    ground: Option<(i32, i32, i32)>,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::MAGIC_SKILL_USE);
    w.write_i32(0); // casting bar: NORMAL
    w.write_i32(caster.0);
    w.write_i32(target.0);
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.write_i32(hit_time);
    w.write_i32(reuse_group);
    w.write_i32(reuse_delay);
    w.write_i32(caster.1);
    w.write_i32(caster.2);
    w.write_i32(caster.3);
    w.write_i16(0); // isGroundTargetSkill
    match ground {
        None => w.write_i16(0),
        Some((x, y, z)) => {
            w.write_i16(1);
            w.write_i32(x);
            w.write_i32(y);
            w.write_i32(z);
        }
    }
    w.write_i32(target.1);
    w.write_i32(target.2);
    w.write_i32(target.3);
    w.write_i32(i32::from(action_id >= 0)); // actionId used
    w.write_i32(action_id.max(0)); // actionId
    w.into_bytes()
}

/// `ExBrBroadcastEventState(event, state)`: an event's badge by the map.
pub fn ex_br_broadcast_event_state(event: i32, state: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_BR_BROADCAST_EVENT_STATE);
    w.write_i32(event);
    w.write_i32(state);
    for _ in 0..5 {
        w.write_i32(0);
    }
    w.write_string("");
    w.write_string("");
    w.into_bytes()
}
