//! The character style window (`serverpackets/characterstyle`) and
//! `ExUpgradeProb`.

use super::{ex, opcodes};

/// `ExCharacterStyleList`: the category, its swap cost, the active styles
/// by option, the favorites, and the unlocked styles with Java's zero
/// commission.
pub fn ex_character_style_list(
    category: i32,
    swap_cost: Option<(i32, i64)>,
    active: &[(i32, i32)],
    favorites: &[i32],
    unlocked: &[i32],
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHARACTER_STYLE_LIST);
    w.write_i32(category);
    let (id, count) = swap_cost.unwrap_or((0, 0));
    w.write_i32(id);
    w.write_i64(count);
    w.write_i32(active.len() as i32);
    for &(option, style) in active {
        w.write_i32(option);
        w.write_i32(style);
    }
    w.write_i32(favorites.len() as i32);
    for &style in favorites {
        w.write_i32(style);
    }
    w.write_i32(unlocked.len() as i32);
    for &style in unlocked {
        w.write_i32(style);
        w.write_i32(0);
        w.write_i64(0);
    }
    w.into_bytes()
}

/// `ExChatBackgroundList`: the unlocked chat backgrounds — 2 for yellow, 1
/// for blue — under `ExCharacterStyleList`'s id.
pub fn ex_chat_background_list(yellow: bool, blue: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHARACTER_STYLE_LIST);
    w.write_i32(yellow as i32 + blue as i32);
    if yellow {
        w.write_i32(2);
    }
    if blue {
        w.write_i32(1);
    }
    w.into_bytes()
}

/// `ExChatBackGroundSettingNotification`: the active chat background and
/// whether it is on, under `ExCharacterStyleUseItem`'s id.
pub fn ex_chat_background_setting_notification(active: i32, enabled: bool) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHARACTER_STYLE_USE_ITEM);
    w.write_i32(active);
    w.write_u8(enabled as u8);
    w.into_bytes()
}

/// `ExCharacterStyleRegister`: 0 and 0 for a failure, 1 and the style.
pub fn ex_character_style_register(result: i32, style_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHARACTER_STYLE_REGIST);
    w.write_i32(result);
    w.write_i32(style_id);
    w.into_bytes()
}

/// `ExCharacterStyleSelect`.
pub fn ex_character_style_select() -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHARACTER_STYLE_SELECT);
    w.write_u8(1);
    w.into_bytes()
}

/// `ExCharacterStyleUpdateFavorite`.
pub fn ex_character_style_update_favorite() -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHARACTER_STYLE_UPDATE_FAVORITE);
    w.write_u8(1);
    w.into_bytes()
}

/// `ExCharacterStyleUnregister`.
pub fn ex_character_style_unregister(result: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CHARACTER_STYLE_UNREGIST);
    w.write_i32(result);
    w.into_bytes()
}

/// `ExUpgradeProb`: the probability times 10000.
pub fn ex_upgrade_prob(upgrade_id: i32, probability: f64) -> Vec<u8> {
    let mut w = ex(opcodes::EX_UPGRADE_PROB);
    w.write_i32(upgrade_id);
    w.write_i32((probability * 10000.0) as i32);
    w.into_bytes()
}
