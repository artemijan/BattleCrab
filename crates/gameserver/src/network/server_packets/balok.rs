//! The Balok battle (Java `serverpackets/balok`).

use commons::network::PacketWriter;

use super::opcodes;

fn header(op: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(op);
    w
}

/// `BalrogWarHud`: the state, the stage and the seconds left.
pub fn balrog_war_hud(state: i32, stage: i32, seconds: i32) -> Vec<u8> {
    let mut w = header(opcodes::EX_BALROGWAR_HUD);
    w.write_i32(state);
    w.write_i32(stage);
    w.write_i32(seconds);
    w.into_bytes()
}

/// What `BalrogWarBossInfo` shows: the final boss's id and state, the five
/// intermediate bosses' states, and the manager's points and stage.
pub struct BalrogBossInfoView {
    pub final_boss_id: i32,
    pub final_state: i32,
    pub boss_states: [i32; 5],
    pub global_points: i64,
    pub global_stage: i32,
}

/// `BalrogWarBossInfo`. Below 320,000 points and up to stage 2 it is ten
/// placeholder ints with no final boss.
pub fn balrog_war_boss_info(v: &BalrogBossInfoView) -> Vec<u8> {
    let mut w = header(opcodes::EX_BALROGWAR_BOSSINFO);
    if v.global_points < 320_000 && v.global_stage <= 2 {
        for i in 0..10 {
            w.write_i32(if i < 5 { 1 } else { 0 });
        }
        return w.into_bytes();
    }
    let (boss4, boss5) = if v.global_points >= 800_000 && v.global_stage >= 3 {
        (25959 + 1_000_000, 25960 + 1_000_000)
    } else {
        (0, 0)
    };
    for id in [
        25956 + 1_000_000,
        25957 + 1_000_000,
        25958 + 1_000_000,
        boss4,
        boss5,
    ] {
        w.write_i32(id);
    }
    for s in v.boss_states {
        w.write_i32(s);
    }
    w.write_i32(v.final_boss_id + 1_000_000);
    w.write_i32(v.final_state);
    w.into_bytes()
}

/// `BalrogWarShowUI`.
pub fn balrog_war_show_ui(
    rank: i32,
    personal_points: i32,
    global_points: i64,
    active: i32,
    reward: i32,
) -> Vec<u8> {
    let mut w = header(opcodes::EX_BALROGWAR_SHOW_UI);
    w.write_i32(rank);
    w.write_i32(personal_points);
    w.write_i64(global_points);
    w.write_i32(active);
    w.write_i32(reward);
    w.write_i64(1);
    w.into_bytes()
}

/// `BalrogWarShowRanking`: `(rank, name, points)` each. Java's holder takes
/// its arguments swapped, so each row goes out as points, name, rank.
pub fn balrog_war_show_ranking(rows: &[(i32, String, i32)]) -> Vec<u8> {
    let mut w = header(opcodes::EX_BALROGWAR_SHOW_RANKING);
    w.write_i32(rows.len() as i32);
    for (rank, name, points) in rows {
        w.write_i32(*points);
        w.write_sized_string(name);
        w.write_i32(*rank);
    }
    w.into_bytes()
}

/// `BalrogWarGetReward`.
pub fn balrog_war_get_reward(available: bool) -> Vec<u8> {
    let mut w = header(opcodes::EX_BALROGWAR_GET_REWARD);
    w.write_u8(u8::from(available));
    w.into_bytes()
}
