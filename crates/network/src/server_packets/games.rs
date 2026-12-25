//! Packets for the "games" managers — the Monster Race board/animation
//! (`MonRaceInfo`, G26.5).

use super::{ex, opcodes};
use commons::network::PacketWriter;

/// `ServerPackets.EX_BLOCK_UP_SET_LIST` — Handy's Block Checker lobby.
const EX_BLOCK_UP_SET_LIST: i16 = 0x98;
/// `ServerPackets.EX_BLOCK_UP_SET_STATE` — Handy's Block Checker match state.
const EX_BLOCK_UP_SET_STATE: i16 = 0x99;

/// `ExCubeGameTeamList`: the lobby's two rosters. The client numbers the
/// arenas from -1, so the 0-based `arena` goes out as `arena - 1` (Java's
/// `roomNumber - 1`).
pub fn ex_cube_game_team_list(
    arena: i32,
    red: &[(i32, String)],
    blue: &[(i32, String)],
) -> Vec<u8> {
    let mut w = ex(EX_BLOCK_UP_SET_LIST);
    w.write_i32(0);
    w.write_i32(arena - 1);
    w.write_i32(-1);
    for team in [blue, red] {
        w.write_i32(team.len() as i32);
        for (oid, name) in team {
            w.write_i32(*oid);
            w.write_string(name);
        }
    }
    w.into_bytes()
}

/// `ExCubeGameAddPlayer`.
pub fn ex_cube_game_add_player(oid: i32, name: &str, red: bool) -> Vec<u8> {
    let mut w = ex(EX_BLOCK_UP_SET_LIST);
    w.write_i32(1);
    w.write_i32(-1);
    w.write_i32(red as i32);
    w.write_i32(oid);
    w.write_string(name);
    w.into_bytes()
}

/// `ExCubeGameRemovePlayer`.
pub fn ex_cube_game_remove_player(oid: i32, red: bool) -> Vec<u8> {
    let mut w = ex(EX_BLOCK_UP_SET_LIST);
    w.write_i32(2);
    w.write_i32(-1);
    w.write_i32(red as i32);
    w.write_i32(oid);
    w.into_bytes()
}

/// `ExCubeGameChangeTimeToStart`.
pub fn ex_cube_game_change_time_to_start(seconds: i32) -> Vec<u8> {
    let mut w = ex(EX_BLOCK_UP_SET_LIST);
    w.write_i32(3);
    w.write_i32(seconds);
    w.into_bytes()
}

/// `ExCubeGameRequestReady`.
pub fn ex_cube_game_request_ready() -> Vec<u8> {
    let mut w = ex(EX_BLOCK_UP_SET_LIST);
    w.write_i32(4);
    w.into_bytes()
}

/// `ExCubeGameChangeTeam`.
pub fn ex_cube_game_change_team(oid: i32, from_red: bool) -> Vec<u8> {
    let mut w = ex(EX_BLOCK_UP_SET_LIST);
    w.write_i32(5);
    w.write_i32(oid);
    w.write_i32(from_red as i32);
    w.write_i32(!from_red as i32);
    w.into_bytes()
}

/// `ExCubeGameCloseUI`.
pub fn ex_cube_game_close_ui() -> Vec<u8> {
    let mut w = ex(EX_BLOCK_UP_SET_LIST);
    w.write_i32(-1);
    w.into_bytes()
}

/// `ExCubeGameExtendedChangePoints`: the scores plus one player's own.
pub fn ex_cube_game_extended_change_points(
    time_left: i32,
    blue_points: i32,
    red_points: i32,
    red: bool,
    oid: i32,
    player_points: i32,
) -> Vec<u8> {
    let mut w = ex(EX_BLOCK_UP_SET_STATE);
    w.write_i32(0);
    w.write_i32(time_left);
    w.write_i32(blue_points);
    w.write_i32(red_points);
    w.write_i32(red as i32);
    w.write_i32(oid);
    w.write_i32(player_points);
    w.into_bytes()
}

/// `ExCubeGameEnd`.
pub fn ex_cube_game_end(red_won: bool) -> Vec<u8> {
    let mut w = ex(EX_BLOCK_UP_SET_STATE);
    w.write_i32(1);
    w.write_i32(red_won as i32);
    w.write_i32(0);
    w.into_bytes()
}

/// `ExCubeGameChangePoints`.
pub fn ex_cube_game_change_points(time_left: i32, blue_points: i32, red_points: i32) -> Vec<u8> {
    let mut w = ex(EX_BLOCK_UP_SET_STATE);
    w.write_i32(2);
    w.write_i32(time_left);
    w.write_i32(blue_points);
    w.write_i32(red_points);
    w.into_bytes()
}

/// `MonRaceInfo(code1, code2, monsters, speeds)` — the Derby Track board and
/// race animation. `code1/code2` pick the phase (`(-1,0)` set up / `(0,15322)`
/// they're off / `(13765,-1)` mid-race). `monsters[i]` is
/// `(object_id, display_id, collision_height, collision_radius)` for lane index
/// `i`; the 20 per-step speeds are written only on the setup packet
/// (`code1 == 0`), else zeroed.
pub fn mon_race_info(
    code1: i32,
    code2: i32,
    monsters: &[(i32, i32, f64, f64); 8],
    speeds: &[[i32; 20]; 8],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::MON_RACE_INFO);
    w.write_i32(code1);
    w.write_i32(code2);
    w.write_i32(8);
    for (i, &(object_id, display_id, coll_h, coll_r)) in monsters.iter().enumerate() {
        let y = 181875 + 58 * (7 - i as i32);
        w.write_i32(object_id);
        w.write_i32(display_id + 1_000_000);
        w.write_i32(14107); // origin X
        w.write_i32(y); // origin Y
        w.write_i32(-3566); // origin Z
        w.write_i32(12080); // end X
        w.write_i32(y); // end Y
        w.write_i32(-3566); // end Z
        w.write_f64(coll_h);
        w.write_f64(coll_r);
        w.write_i32(120);
        for &step in &speeds[i] {
            w.write_u8(if code1 == 0 { step as u8 } else { 0 });
        }
    }
    w.into_bytes()
}

/// `ExCursedWeaponList` — every cursed-weapon item id the server knows (the
/// client's window uses it to label the entries).
pub fn ex_cursed_weapon_list(item_ids: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CURSED_WEAPON_LIST);
    w.write_i32(item_ids.len() as i32);
    for id in item_ids {
        w.write_i32(*id);
    }
    w.into_bytes()
}

/// `ExCursedWeaponLocation` — one entry per *live* cursed weapon: its item id,
/// whether it is currently wielded (`1`) or lying on the ground (`0`), and
/// where. Java sends nothing at all when the list is empty.
pub fn ex_cursed_weapon_location(entries: &[(i32, i32, i32, i32, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CURSED_WEAPON_LOCATION);
    w.write_i32(entries.len() as i32);
    for (item_id, activated, x, y, z) in entries {
        w.write_i32(*item_id);
        w.write_i32(*activated);
        w.write_i32(*x);
        w.write_i32(*y);
        w.write_i32(*z);
    }
    w.into_bytes()
}

/// `ExCuriousHouseState`: 0 idle, 1 registration, 2 registered, 3 starting.
pub fn ex_curious_house_state(state: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_CURIOUS_HOUSE_STATE);
    w.write_i32(state);
    w.into_bytes()
}

/// `ExCuriousHouseEnter`
pub fn ex_curious_house_enter() -> Vec<u8> {
    super::ex(opcodes::EX_CURIOUS_HOUSE_ENTER).into_bytes()
}

/// `ExCuriousHouseLeave`
pub fn ex_curious_house_leave() -> Vec<u8> {
    super::ex(opcodes::EX_CURIOUS_HOUSE_LEAVE).into_bytes()
}

/// A challenger's bars in the Ceremony of Chaos.
#[derive(Debug, Clone, Copy)]
pub struct CuriousMember {
    pub object_id: i32,
    pub max_hp: i32,
    pub max_cp: i32,
    pub cur_hp: i32,
    pub cur_cp: i32,
}

impl CuriousMember {
    fn write_bars(&self, w: &mut PacketWriter) {
        w.write_i32(self.max_hp);
        w.write_i32(self.max_cp);
        w.write_i32(self.cur_hp);
        w.write_i32(self.cur_cp);
    }
}

/// `ExCuriousHouseMemberList`
pub fn ex_curious_house_member_list(max_players: i32, members: &[CuriousMember]) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_CURIOUS_HOUSE_MEMBER_LIST);
    w.write_i32(0); // arena
    w.write_i32(max_players);
    w.write_i32(members.len() as i32);
    for (position, member) in members.iter().enumerate() {
        w.write_i32(member.object_id);
        w.write_i32(position as i32);
        member.write_bars(&mut w);
    }
    w.into_bytes()
}

/// `ExCuriousHouseMemberUpdate`
pub fn ex_curious_house_member_update(member: &CuriousMember) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_CURIOUS_HOUSE_MEMBER_UPDATE);
    w.write_i32(member.object_id);
    member.write_bars(&mut w);
    w.into_bytes()
}

/// `ExCuriousHouseRemainTime`, in seconds.
pub fn ex_curious_house_remain_time(time: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_CURIOUS_HOUSE_REMAIN_TIME);
    w.write_i32(time);
    w.into_bytes()
}

/// `ExCuriousHouseResult`: 0 a tie, 1 won, 2 lost; then the winners with
/// their class and kills.
pub fn ex_curious_house_result(
    result: i16,
    max_players: i32,
    winners: &[(i32, i32, i32)],
    time: i32,
) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_CURIOUS_HOUSE_RESULT);
    w.write_i32(0); // arena
    w.write_i16(result);
    w.write_i32(max_players);
    w.write_i32(winners.len() as i32);
    for (position, (object_id, class_id, score)) in winners.iter().enumerate() {
        w.write_i32(*object_id);
        w.write_i32(position as i32);
        w.write_i32(*class_id);
        w.write_i32(time);
        w.write_i32(*score);
    }
    w.into_bytes()
}

/// `ExCuriousHouseObserveMode`: the byte is 0 while watching.
pub fn ex_curious_house_observe_mode(watching: bool) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_CURIOUS_HOUSE_OBSERVE_MODE);
    w.write_u8(u8::from(!watching));
    w.into_bytes()
}

/// Port of `serverpackets/ExBrLoadEventTopRankers` — the event ranking
/// answer to `BrEventRankerList`.
pub fn ex_br_load_event_top_rankers(
    event_id: i32,
    day: i32,
    count: i32,
    best_score: i32,
    my_score: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_BR_LOAD_EVENT_TOP_RANKERS);
    for v in [event_id, day, count, best_score, my_score] {
        w.write_i32(v);
    }
    w.into_bytes()
}
