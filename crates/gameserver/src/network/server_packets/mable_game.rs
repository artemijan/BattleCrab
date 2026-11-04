//! The mable board game (Java `serverpackets/mablegame`).

use commons::network::PacketWriter;

use super::opcodes;

fn header(op: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(op);
    w
}

/// What `ExMableGameShowPlayerState` shows.
pub struct MableStateView<'a> {
    pub round: i32,
    pub current_cell_id: i32,
    pub remain_common_dice: i32,
    pub common_dice_limit: i32,
    pub highest_cell_id: i32,
    pub daily_available_rounds: i32,
    pub round_reward: Option<(i32, i64)>,
    pub reset_items: &'a [(i32, i64)],
}

/// `ExMableGameShowPlayerState`. Java writes the round reward once per
/// round and throws without one; here a missing one writes zeros.
pub fn ex_mable_game_show_player_state(v: &MableStateView<'_>) -> Vec<u8> {
    let mut w = header(opcodes::EX_MABLE_GAME_SHOW_PLAYER_STATE);
    w.write_i32(v.round);
    w.write_i32(v.current_cell_id);
    w.write_i32(v.remain_common_dice);
    w.write_i32(v.common_dice_limit);
    let state = if v.current_cell_id == v.highest_cell_id {
        if v.daily_available_rounds == v.round {
            6
        } else {
            5
        }
    } else {
        0
    };
    w.write_u8(state);
    w.write_i32(v.daily_available_rounds);
    let (reward_id, reward_count) = v.round_reward.unwrap_or((0, 0));
    for i in 1..=v.daily_available_rounds {
        w.write_i32(i);
        w.write_i32(reward_id);
        w.write_i64(reward_count);
    }
    w.write_i32(v.reset_items.len() as i32);
    for &(id, count) in v.reset_items {
        w.write_i32(id);
        w.write_i64(count);
    }
    w.into_bytes()
}

/// `ExMableGameDiceResult`.
pub fn ex_mable_game_dice_result(
    dice: i32,
    cell_id: i32,
    cell_type: i32,
    remain_dice: i32,
) -> Vec<u8> {
    let mut w = header(opcodes::EX_MABLE_GAME_DICE_RESULT);
    w.write_i32(dice);
    w.write_i32(cell_id);
    w.write_u8(cell_type as u8);
    w.write_i32(remain_dice);
    w.into_bytes()
}

/// `ExMableGameMove`.
pub fn ex_mable_game_move(delta: i32, cell_id: i32, cell_type: i32) -> Vec<u8> {
    let mut w = header(opcodes::EX_MABLE_GAME_MOVE);
    w.write_i32(delta);
    w.write_i32(cell_id);
    w.write_u8(cell_type as u8);
    w.into_bytes()
}

/// `ExMableGamePrison`.
pub fn ex_mable_game_prison(min_dice: i32, max_dice: i32, remain: i32) -> Vec<u8> {
    let mut w = header(opcodes::EX_MABLE_GAME_PRISON);
    w.write_i32(min_dice);
    w.write_i32(max_dice);
    w.write_i32(remain);
    w.into_bytes()
}

/// `ExMableGameRewardItem`.
pub fn ex_mable_game_reward_item(item_id: i32, count: i64) -> Vec<u8> {
    let mut w = header(opcodes::EX_MABLE_GAME_REWARD_ITEM);
    w.write_i32(item_id);
    w.write_i64(count);
    w.into_bytes()
}

/// `ExMableGameSkillInfo`.
pub fn ex_mable_game_skill_info(skill_id: i32, level: i32) -> Vec<u8> {
    let mut w = header(opcodes::EX_MABLE_GAME_SKILL_INFO);
    w.write_i32(skill_id);
    w.write_i32(level);
    w.into_bytes()
}

/// The boss fight's draw (`ExMableGameMinigame`).
pub struct MableMinigame {
    pub boss_type: i32,
    pub lucky_number: i32,
    pub dice: i32,
    pub boss_dice: i32,
    /// 0 defeat, 1 victory, 2 draw.
    pub result: u8,
    pub is_lucky: bool,
    pub item_id: i32,
    pub count: i64,
}

/// `ExMableGameMinigame`.
pub fn ex_mable_game_minigame(m: &MableMinigame) -> Vec<u8> {
    let mut w = header(opcodes::EX_MABLE_GAME_MINIGAME);
    w.write_i32(m.boss_type);
    w.write_i32(m.lucky_number);
    w.write_i32(m.dice);
    w.write_i32(m.boss_dice);
    w.write_u8(m.result);
    w.write_u8(u8::from(m.is_lucky));
    w.write_i32(m.item_id);
    w.write_i64(m.count);
    w.into_bytes()
}

/// `ExMableGameUILauncher`: the game's button.
pub fn ex_mable_game_ui_launcher() -> Vec<u8> {
    let mut w = header(opcodes::EX_MABLE_GAME_UI_LAUNCHER);
    w.write_u8(1);
    w.into_bytes()
}
