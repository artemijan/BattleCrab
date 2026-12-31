use super::opcodes;
use commons::network::{
    Field::{I32, Str},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

#[must_use]
pub fn earthquake(x: i32, y: i32, z: i32, intensity: i32, duration: i32) -> Vec<u8> {
    opcodes::EARTHQUAKE.ints(&[x, y, z, intensity, duration])
}

#[must_use]
pub fn sun_rise() -> Vec<u8> {
    vec![opcodes::SUN_RISE]
}

#[must_use]
pub fn sun_set() -> Vec<u8> {
    vec![opcodes::SUN_SET]
}

#[must_use]
pub fn ex_red_sky(duration: i32) -> Vec<u8> {
    opcodes::EX_RED_SKY.ints(&[duration])
}

/// `kind` 0 is the zone's state: 1 the Ice Queen's throne hall whole, 2 in
/// ruins.
#[must_use]
pub fn ex_change_client_effect_info(kind: i32, key: i32, value: i32) -> Vec<u8> {
    opcodes::EX_CHANGE_CLIENT_EFFECT_INFO.ints(&[kind, key, value])
}

/// `time` is in milliseconds; `position` 2 is top centre.
#[must_use]
pub fn ex_show_screen_message(text: &str, position: i32, time: i32) -> Vec<u8> {
    let mut w = screen_message_header(position, time, -1, false);
    w.write_string(text);
    w.into_bytes()
}

#[must_use]
pub fn ex_show_screen_message_styled(
    text: &str,
    position: i32,
    time: i32,
    size: i32,
    fade: bool,
    show_effect: bool,
) -> Vec<u8> {
    opcodes::EX_SHOW_SCREEN_MESSAGE.packet(&[
        I32(1),
        I32(-1),
        I32(position),
        I32(size),
        I32(0),
        I32(0),
        I32(0),
        I32(i32::from(show_effect)),
        I32(time),
        I32(i32::from(fade)),
        I32(-1),
        Str(text),
    ])
}

/// An `npc_string_id` of -1 selects the free-text form.
fn screen_message_header(
    position: i32,
    time: i32,
    npc_string_id: i32,
    effect: bool,
) -> PacketWriter {
    let mut w = opcodes::EX_SHOW_SCREEN_MESSAGE.writer();
    w.write_i32(2);
    w.write_i32(-1);
    w.write_i32(position);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(i32::from(effect));
    w.write_i32(time);
    w.write_i32(0);
    w.write_i32(npc_string_id);
    w
}

/// The text comes from the client's string table: the parameters are written in
/// place of a literal, never both.
#[must_use]
pub fn ex_show_screen_message_npc_string(
    npc_string_id: i32,
    position: i32,
    time: i32,
    params: &[&str],
) -> Vec<u8> {
    ex_show_screen_message_npc_string_effect(npc_string_id, position, time, false, params)
}

#[must_use]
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

pub const PVP_MATCH_INITIALIZE: i32 = 0;
pub const PVP_MATCH_UPDATE: i32 = 1;
pub const PVP_MATCH_FINISH: i32 = 2;

/// `state`: 0 initialize, 1 update, 2 finish. `players` are `(name, score)`,
/// sorted by the caller; the client has 25 slots.
#[must_use]
pub fn ex_pvp_match_cc_record(state: i32, players: &[(&str, i32)]) -> Vec<u8> {
    let mut w = opcodes::EX_PVP_MATCH_CCRECORD.writer();
    w.write_i32(state);
    w.write_i32(players.len().min(25).to_i32());
    for (name, score) in players.iter().take(25) {
        w.write_string(name);
        w.write_i32(*score);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_pvp_match_cc_my_record(points: i32) -> Vec<u8> {
    opcodes::EX_PVP_MATCH_CCMY_RECORD.ints(&[points])
}

#[must_use]
pub fn ex_pvp_match_cc_retire() -> Vec<u8> {
    opcodes::EX_PVP_MATCH_CCRETIRE.packet(&[])
}

/// A team's kills, then each member's name, kills and deaths.
pub type MatchTeam = (i32, Vec<(String, i32, i32)>);

/// Blue team first. `winner`: 1 blue, 2 red, 0 nobody.
#[must_use]
pub fn ex_pvp_match_record(state: i32, winner: i32, teams: &[MatchTeam; 2]) -> Vec<u8> {
    let mut w = opcodes::EX_PVP_MATCH_RECORD.writer();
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
        w.write_rows(members, |(name, kills, deaths)| {
            [Str(name), I32(*kills), I32(*deaths)]
        });
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_pvp_match_user_die(blue: i32, red: i32) -> Vec<u8> {
    opcodes::EX_PVP_MATCH_USER_DIE.ints(&[blue, red])
}

/// The `caster` creature plays the animation and `target` is the packet's
/// target. `ground` is the skill's world position, `None` for a non-player
/// caster.
#[must_use]
pub fn magic_skill_use_raw(
    caster: (i32, i32, i32, i32), // `(object_id, x, y, z)`
    target: (i32, i32, i32, i32), // `(object_id, x, y, z)`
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

/// `action_id` names the action-bar button of a summon's cast, so the owner's
/// client shows its reuse; -1 writes none.
#[allow(clippy::too_many_arguments)]
#[must_use]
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
    let mut w = opcodes::MAGIC_SKILL_USE.writer();
    w.write_i32(0);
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
    w.write_i16(0);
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
    w.write_i32(i32::from(action_id >= 0));
    w.write_i32(action_id.max(0));
    w.into_bytes()
}

#[must_use]
pub fn ex_br_broadcast_event_state(event: i32, state: i32) -> Vec<u8> {
    let mut w = opcodes::EX_BR_BROADCAST_EVENT_STATE.writer();
    w.write_i32(event);
    w.write_i32(state);
    for _ in 0..5 {
        w.write_i32(0);
    }
    w.write_string("");
    w.write_string("");
    w.into_bytes()
}
