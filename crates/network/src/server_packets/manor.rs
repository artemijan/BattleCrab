use super::opcodes;
use commons::network::{
    Field::{I32, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

pub mod compass_zone {
    pub const ALTERED: i32 = 0x08;
    pub const SIEGE_WAR: i32 = 0x0B;
    pub const PEACE: i32 = 0x0C;
    pub const PVP: i32 = 0x0E;
    pub const GENERAL: i32 = 0x0F;
}

#[must_use]
pub fn ex_set_compass_zone_code(code: i32) -> Vec<u8> {
    opcodes::EX_SET_COMPASS_ZONE_CODE.ints(&[code])
}

#[must_use]
pub fn ex_send_manor_list(castle_ids: &[i32]) -> Vec<u8> {
    opcodes::EX_SEND_MANOR_LIST.rows(castle_ids, |&id| [I32(id)])
}

pub struct ManorSettingEntry<T> {
    pub item_id: i32,
    pub level: i32,
    pub reward1_item_id: i32,
    pub reward2_item_id: i32,
    /// The most the owner may set to sell or buy next period.
    pub limit: i32,
    pub reference_price: i32,
    pub min_price: i32,
    pub max_price: i32,
    pub current: Option<T>,
    pub next: Option<T>,
}

impl<T> ManorSettingEntry<T> {
    fn write_catalogue_fields(&self, w: &mut PacketWriter) {
        w.write_i32(self.item_id);
        w.write_i32(self.level);
        w.write_u8(1);
        w.write_i32(self.reward1_item_id);
        w.write_u8(1);
        w.write_i32(self.reward2_item_id);
        w.write_i32(self.limit);
        w.write_i32(self.reference_price);
        w.write_i32(self.min_price);
        w.write_i32(self.max_price);
    }
}

/// `(start_amount, price)`.
pub type SeedSetting = (i64, i64);
/// `(start_amount, price, reward)`.
pub type CropSetting = (i64, i64, u8);

#[must_use]
pub fn ex_show_seed_setting(manor_id: i32, seeds: &[ManorSettingEntry<SeedSetting>]) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_SEED_SETTING.writer();
    w.write_i32(manor_id);
    w.write_i32(seeds.len().to_i32());
    for s in seeds {
        s.write_catalogue_fields(&mut w);
        let (cur_sales, cur_price) = s.current.unwrap_or((0, 0));
        w.write_i64(cur_sales);
        w.write_i64(cur_price);
        let (next_sales, next_price) = s.next.unwrap_or((0, 0));
        w.write_i64(next_sales);
        w.write_i64(next_price);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_show_crop_setting(manor_id: i32, crops: &[ManorSettingEntry<CropSetting>]) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_CROP_SETTING.writer();
    w.write_i32(manor_id);
    w.write_i32(crops.len().to_i32());
    for c in crops {
        c.write_catalogue_fields(&mut w);
        let (cur_buy, cur_price, cur_reward) = c.current.unwrap_or((0, 0, 0));
        w.write_i64(cur_buy);
        w.write_i64(cur_price);
        w.write_u8(cur_reward);
        let (next_buy, next_price, next_reward) = c.next.unwrap_or((0, 0, 0));
        w.write_i64(next_buy);
        w.write_i64(next_price);
        w.write_u8(next_reward);
    }
    w.into_bytes()
}

pub struct ManorDefaultEntry {
    pub crop_id: i32,
    pub level: i32,
    pub seed_reference_price: i32,
    pub crop_reference_price: i32,
    pub reward1_item_id: i32,
    pub reward2_item_id: i32,
}

#[must_use]
pub fn ex_show_manor_default_info(crops: &[ManorDefaultEntry], hide_buttons: bool) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_MANOR_DEFAULT_INFO.writer();
    w.write_u8(u8::from(hide_buttons));
    w.write_i32(crops.len().to_i32());
    for crop in crops {
        w.write_i32(crop.crop_id);
        w.write_i32(crop.level);
        w.write_i32(crop.seed_reference_price);
        w.write_i32(crop.crop_reference_price);
        w.write_u8(1);
        w.write_i32(crop.reward1_item_id);
        w.write_u8(1);
        w.write_i32(crop.reward2_item_id);
    }
    w.into_bytes()
}

/// An unknown seed has level 0 and both reward item ids 0.
pub struct SeedInfoEntry {
    pub seed_id: i32,
    /// The quantity left to sell.
    pub amount: i64,
    pub start_amount: i64,
    pub price: i64,
    pub seed_level: i32,
    pub reward1_item_id: i32,
    pub reward2_item_id: i32,
}

#[must_use]
pub fn ex_show_seed_info(
    manor_id: i32,
    hide_buttons: bool,
    seeds: Option<&[SeedInfoEntry]>,
) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_SEED_INFO.writer();
    w.write_u8(u8::from(hide_buttons));
    w.write_i32(manor_id);
    w.write_i32(0);
    let Some(seeds) = seeds else {
        w.write_i32(0);
        return w.into_bytes();
    };
    w.write_i32(seeds.len().to_i32());
    for seed in seeds {
        w.write_i32(seed.seed_id);
        w.write_i64(seed.amount);
        w.write_i64(seed.start_amount);
        w.write_i64(seed.price);
        write_seed(
            &mut w,
            seed.seed_level,
            seed.reward1_item_id,
            seed.reward2_item_id,
        );
    }
    w.into_bytes()
}

fn write_seed(w: &mut PacketWriter, level: i32, first_reward: i32, second_reward: i32) {
    w.write_i32(level);
    for reward in [first_reward, second_reward] {
        w.write_u8(1);
        w.write_i32(reward);
    }
}

pub struct CropInfoEntry {
    pub crop_id: i32,
    /// The quantity the manor will still buy.
    pub amount: i64,
    pub start_amount: i64,
    pub price: i64,
    /// Reward type: 0, 1 or 2.
    pub reward: u8,
    /// 0 when the seed is unknown.
    pub seed_level: i32,
    /// 0 when unknown.
    pub reward1_item_id: i32,
    pub reward2_item_id: i32,
}

/// `crops = None` writes the header with no crop count at all.
#[must_use]
pub fn ex_show_crop_info(
    manor_id: i32,
    hide_buttons: bool,
    crops: Option<&[CropInfoEntry]>,
) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_CROP_INFO.writer();
    w.write_u8(u8::from(hide_buttons));
    w.write_i32(manor_id);
    w.write_i32(0);
    if let Some(crops) = crops {
        w.write_i32(crops.len().to_i32());
        for crop in crops {
            w.write_i32(crop.crop_id);
            w.write_i64(crop.amount);
            w.write_i64(crop.start_amount);
            w.write_i64(crop.price);
            w.write_u8(crop.reward);
            write_seed(
                &mut w,
                crop.seed_level,
                crop.reward1_item_id,
                crop.reward2_item_id,
            );
        }
    }
    w.into_bytes()
}

/// `(seed_id, amount, price)`.
pub type SeedForSale = (i32, i64, i64);

#[must_use]
pub fn buy_list_seed(money: i64, manor_id: i32, seeds: &[SeedForSale]) -> Vec<u8> {
    let mut w = opcodes::BUY_LIST_SEED.writer();
    w.write_i64(money);
    w.write_i32(0);
    w.write_i32(manor_id);
    w.write_i16(seeds.len().to_i16());
    for &(seed_id, amount, price) in seeds {
        w.write_u8(0);
        w.write_i32(seed_id);
        w.write_i32(seed_id);
        w.write_u8(0xFF);
        w.write_i64(amount);
        w.write_u8(5);
        w.write_u8(0);
        w.write_i16(0);
        w.write_i64(0);
        w.write_i16(0);
        w.write_i32(-1);
        w.write_i32(-9999);
        w.write_u8(1);
        w.write_i64(price);
    }
    w.into_bytes()
}

#[derive(Debug, Clone)]
pub struct SellCropEntry {
    pub object_id: i32,
    pub crop_id: i32,
    pub seed_level: i32,
    pub reward1_item_id: i32,
    pub reward2_item_id: i32,
    /// `(amount, price, reward)`; `None` if the manor does not buy this crop.
    pub procure: Option<(i64, i64, u8)>,
    pub count: i64,
}

#[must_use]
pub fn ex_show_sell_crop_list(manor_id: i32, crops: &[SellCropEntry]) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_SELL_CROP_LIST.writer();
    w.write_i32(manor_id);
    w.write_i32(crops.len().to_i32());
    for c in crops {
        w.write_i32(c.object_id);
        w.write_i32(c.crop_id);
        write_seed(&mut w, c.seed_level, c.reward1_item_id, c.reward2_item_id);
        if let Some((amount, price, reward)) = c.procure {
            w.write_i32(manor_id);
            w.write_i64(amount);
            w.write_i64(price);
            w.write_u8(reward);
        } else {
            w.write_i32(-1);
            w.write_i64(0);
            w.write_i64(0);
            w.write_u8(0);
        }
        w.write_i64(c.count);
    }
    w.into_bytes()
}

/// `castles` holds `(castle_id, amount, price, reward)`.
#[must_use]
pub fn ex_show_procure_crop_detail(crop_id: i32, castles: &[(i32, i64, i64, u8)]) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_PROCURE_CROP_DETAIL.writer();
    w.write_i32(crop_id);
    w.write_i32(castles.len().to_i32());
    for &(castle_id, amount, price, reward) in castles {
        w.write_i32(castle_id);
        w.write_i64(amount);
        w.write_i64(price);
        w.write_u8(reward);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_pccafe_point_info(points: i32, add_point: i32, time: i32) -> Vec<u8> {
    // Period 1 is acquisition; colour 2 is red, 1 cyan.
    pccafe_point_info(
        points,
        add_point,
        1,
        if add_point < 0 { 2 } else { 1 },
        time,
    )
}

/// Period 0 keeps the window hidden.
#[must_use]
pub fn ex_pccafe_point_info_empty() -> Vec<u8> {
    pccafe_point_info(0, 0, 0, 0, 0)
}

/// `period`: 0 hidden, 1 acquisition. The hours left are always 0, and the last
/// field is seconds × 3.
fn pccafe_point_info(points: i32, add_point: i32, period: u8, color: u8, time: i32) -> Vec<u8> {
    opcodes::EX_PCCAFE_POINT_INFO.packet(&[
        I32(points),
        I32(add_point),
        U8(period),
        I32(0),
        U8(color),
        I32(time * 3),
    ])
}

/// An empty `key_mapping` means the player never saved one.
#[must_use]
pub fn ex_ui_setting(key_mapping: &[u8]) -> Vec<u8> {
    opcodes::EX_UI_SETTING.rows(key_mapping, |&byte| [U8(byte)])
}

/// `map_id` 0 is the base world map.
#[must_use]
pub fn show_mini_map(map_id: i32) -> Vec<u8> {
    opcodes::SHOW_MINI_MAP.packet(&[I32(map_id), U8(0)])
}

#[must_use]
pub fn show_calculator(calculator_id: i32) -> Vec<u8> {
    opcodes::SHOW_CALC.ints(&[calculator_id])
}

#[must_use]
pub fn show_xmas_seal(item_id: i32) -> Vec<u8> {
    opcodes::SHOW_XMAS_SEAL.ints(&[item_id])
}

#[must_use]
pub fn ex_auto_soul_shot(item_id: i32, enable: bool, shot_type: i32) -> Vec<u8> {
    opcodes::EX_AUTO_SOUL_SHOT.ints(&[item_id, i32::from(enable), shot_type])
}

#[cfg(test)]
mod tests {
    use super::{CropInfoEntry, ex_show_crop_info};
    use crate::server_packets::opcodes;
    use commons::network::PacketWriter;

    fn crop_info_head(hide_buttons: u8, manor_id: i32) -> PacketWriter {
        let mut w = PacketWriter::new();
        w.write_u8(opcodes::EX);
        w.write_i16(opcodes::EX_SHOW_CROP_INFO);
        w.write_u8(hide_buttons);
        w.write_i32(manor_id);
        w.write_i32(0);
        w
    }

    #[test]
    fn ex_show_crop_info_layout_matches_java() {
        let crops = [CropInfoEntry {
            crop_id: 5000,
            amount: 10,
            start_amount: 40,
            price: 999,
            reward: 2,
            seed_level: 3,
            reward1_item_id: 6000,
            reward2_item_id: 6001,
        }];
        let bytes = ex_show_crop_info(1, true, Some(&crops));

        let mut exp = crop_info_head(1, 1);
        exp.write_i32(1);
        exp.write_i32(5000);
        exp.write_i64(10);
        exp.write_i64(40);
        exp.write_i64(999);
        exp.write_u8(2);
        exp.write_i32(3);
        exp.write_u8(1);
        exp.write_i32(6000);
        exp.write_u8(1);
        exp.write_i32(6001);
        assert_eq!(bytes, exp.into_bytes());

        let none = ex_show_crop_info(7, false, None);
        assert_eq!(none, crop_info_head(0, 7).into_bytes());
    }
}
