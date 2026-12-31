//! Manor / crop packets plus the compass-zone, UI-setting, auto-soulshot and
//! world-map UI packets.

use super::opcodes;
use commons::network::{
    Field::{I32, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

/// `ExSetCompassZoneCode` values this slice can produce (Java declares
/// seven; the siege/PvP/altered codes wait for their zone types).
pub mod compass_zone {
    /// `ALTEREDZONE`: inside an effect zone.
    pub const ALTERED: i32 = 0x08;
    /// `SIEGEWARZONE2`: inside a siege zone while its siege runs.
    pub const SIEGE_WAR: i32 = 0x0B;
    pub const PEACE: i32 = 0x0C;
    /// `PVPZONE`: an arena or other combat zone.
    pub const PVP: i32 = 0x0E;
    pub const GENERAL: i32 = 0x0F;
}

/// Port of `serverpackets/ExSetCompassZoneCode` — the client's compass zone
/// indicator (peace icon vs general), sent by `Player.revalidateZone` when
/// the code changes.
#[must_use]
pub fn ex_set_compass_zone_code(code: i32) -> Vec<u8> {
    opcodes::EX_SET_COMPASS_ZONE_CODE.ints(&[code])
}

/// Port of `serverpackets/ExSendManorList` — the castle ids that have a manor
/// (Java writes the count then each `getResidenceId()`). Empty when manor is
/// disabled (`AllowManor = False`).
#[must_use]
pub fn ex_send_manor_list(castle_ids: &[i32]) -> Vec<u8> {
    opcodes::EX_SEND_MANOR_LIST.rows(castle_ids, |&id| [I32(id)])
}

/// One line of [`ex_show_seed_setting`] or [`ex_show_crop_setting`], the
/// owner's editable setup. The static half comes from the seed catalogue + item
/// reference prices; `current`/`next` are what the owner has set for each
/// period (`None` = unset, written as zeros).
pub struct ManorSettingEntry<T> {
    /// The seed or the crop.
    pub item_id: i32,
    pub level: i32,
    pub reward1_item_id: i32,
    pub reward2_item_id: i32,
    /// `Seed.getSeedLimit` / `getCropLimit` — the max sales or buys the owner
    /// may set next period.
    pub limit: i32,
    /// `Seed.getSeedReferencePrice` / `DefaultCropPrice`, per unit.
    pub reference_price: i32,
    pub min_price: i32,
    pub max_price: i32,
    pub current: Option<T>,
    pub next: Option<T>,
}

impl<T> ManorSettingEntry<T> {
    /// The static half, before the two periods' settings.
    fn write_catalogue_fields(&self, w: &mut PacketWriter) {
        w.write_i32(self.item_id);
        w.write_i32(self.level);
        w.write_u8(1);
        w.write_i32(self.reward1_item_id);
        w.write_u8(1);
        w.write_i32(self.reward2_item_id);
        w.write_i32(self.limit);
        w.write_i32(self.reference_price); // Java writes 0 for a crop
        w.write_i32(self.min_price);
        w.write_i32(self.max_price);
    }
}

/// `(start_amount, price)`.
pub type SeedSetting = (i64, i64);
/// `(start_amount, price, reward)`.
pub type CropSetting = (i64, i64, u8);

/// Port of `serverpackets/ExShowSeedSetting` — the owner's "Edit Seed Setup"
/// window (`manor_menu_select` request 7). One line per seed the castle can
/// farm.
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

/// Port of `serverpackets/ExShowCropSetting` — the owner's "Edit Crop Setup"
/// window (`manor_menu_select` request 8).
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

/// One reference-crop line for [`ex_show_manor_default_info`] — the static seed
/// catalogue view (Java resolves the two reference prices from item data).
pub struct ManorDefaultEntry {
    pub crop_id: i32,
    pub level: i32,
    /// `Seed.getSeedReferencePrice()` = the seed item's reference price.
    pub seed_reference_price: i32,
    /// `Seed.getCropReferencePrice()` = the crop item's reference price.
    pub crop_reference_price: i32,
    /// `Seed.getReward(1)` / `getReward(2)` item ids.
    pub reward1_item_id: i32,
    pub reward2_item_id: i32,
}

/// Port of `serverpackets/ExShowManorDefaultInfo` — the "Seed/Crop reference"
/// table the manor menu opens (`manor_menu_select` request 5). Java builds it
/// from `CastleManorManager.getCrops()` (one seed per distinct crop id). The
/// two per-line prices are the seed/crop items' reference prices, resolved from
/// item data by the caller.
#[must_use]
pub fn ex_show_manor_default_info(crops: &[ManorDefaultEntry], hide_buttons: bool) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_MANOR_DEFAULT_INFO.writer();
    w.write_u8(u8::from(hide_buttons)); // hide "Seed Purchase" / "Crop Sales"
    w.write_i32(crops.len().to_i32());
    for crop in crops {
        w.write_i32(crop.crop_id);
        w.write_i32(crop.level);
        w.write_i32(crop.seed_reference_price);
        w.write_i32(crop.crop_reference_price);
        w.write_u8(1); // reward 1 type
        w.write_i32(crop.reward1_item_id);
        w.write_u8(1); // reward 2 type
        w.write_i32(crop.reward2_item_id);
    }
    w.into_bytes()
}

/// One seed-production line for [`ex_show_seed_info`], flattening the fields
/// Java reads from a `SeedProduction` plus its resolved `Seed`. Unknown seed ⇒
/// `seed_level = 0` and both reward item ids `0` (Java's `s == null` branch).
pub struct SeedInfoEntry {
    pub seed_id: i32,
    /// `SeedProduction.getAmount` — quantity left to sell.
    pub amount: i64,
    /// `SeedProduction.getStartAmount` — the quantity originally set up.
    pub start_amount: i64,
    pub price: i64,
    pub seed_level: i32,
    pub reward1_item_id: i32,
    pub reward2_item_id: i32,
}

/// Port of `serverpackets/ExShowSeedInfo` — the "Seed Purchase" manor dialog
/// (`OnNpcManorBypass` request 3), listing what the castle's manor currently
/// sells. `seeds = None` mirrors Java's `_seeds == null` (a next-period view
/// with no setup): the header is written with a `0` count and nothing else.
#[must_use]
pub fn ex_show_seed_info(
    manor_id: i32,
    hide_buttons: bool,
    seeds: Option<&[SeedInfoEntry]>,
) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_SEED_INFO.writer();
    w.write_u8(u8::from(hide_buttons)); // hide "Seed Purchase" button
    w.write_i32(manor_id);
    w.write_i32(0); // unused: the client reads this int and drops it
    let Some(seeds) = seeds else {
        w.write_i32(0);
        return w.into_bytes();
    };
    w.write_i32(seeds.len().to_i32());
    for seed in seeds {
        w.write_i32(seed.seed_id);
        w.write_i64(seed.amount); // left to buy
        w.write_i64(seed.start_amount); // started amount
        w.write_i64(seed.price); // sell price
        write_seed(
            &mut w,
            seed.seed_level,
            seed.reward1_item_id,
            seed.reward2_item_id,
        );
    }
    w.into_bytes()
}

/// A seed as every manor list shows it: its level and its two rewards, each
/// behind a byte that says it is there.
fn write_seed(w: &mut PacketWriter, level: i32, first_reward: i32, second_reward: i32) {
    w.write_i32(level);
    for reward in [first_reward, second_reward] {
        w.write_u8(1);
        w.write_i32(reward);
    }
}

/// One crop-procurement line for [`ex_show_crop_info`], flattening the fields
/// Java reads from a `CropProcure` plus its resolved `Seed`. When the seed
/// can't be resolved Java writes `seed_level = 0` and both reward item ids as
/// `0`, so a caller with no seed data supplies those defaults directly.
pub struct CropInfoEntry {
    pub crop_id: i32,
    /// `CropProcure.getAmount` — remaining quantity the manor will still buy.
    pub amount: i64,
    /// `CropProcure.getStartAmount` — the quantity originally offered.
    pub start_amount: i64,
    pub price: i64,
    /// `CropProcure.getReward` — the reward-type id (0/1/2).
    pub reward: u8,
    /// `Seed.getLevel`, or 0 when the seed is unknown.
    pub seed_level: i32,
    /// `Seed.getReward(1)` / `getReward(2)` item ids, or 0 when unknown.
    pub reward1_item_id: i32,
    pub reward2_item_id: i32,
}

/// Port of `serverpackets/ExShowCropInfo` — the "Crop Sales" manor dialog a
/// castle owner opens through the chamberlain (`OnNpcManorBypass` request 4).
/// `crops = None` mirrors Java's `_crops == null` (next-period view while the
/// manor isn't yet approved): the header is written without a crop count.
/// Sent from `game_loop::manor` off the castle's `CropProcure` state.
#[must_use]
pub fn ex_show_crop_info(
    manor_id: i32,
    hide_buttons: bool,
    crops: Option<&[CropInfoEntry]>,
) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_CROP_INFO.writer();
    w.write_u8(u8::from(hide_buttons)); // hide "Crop Sales" button
    w.write_i32(manor_id);
    w.write_i32(0);
    if let Some(crops) = crops {
        w.write_i32(crops.len().to_i32());
        for crop in crops {
            w.write_i32(crop.crop_id);
            w.write_i64(crop.amount); // buy residual
            w.write_i64(crop.start_amount); // buy
            w.write_i64(crop.price); // buy price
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

/// One seed line of [`buy_list_seed`]: `(seed_id, amount, price)`.
pub type SeedForSale = (i32, i64, i64);

/// Port of `serverpackets/BuyListSeed` — the Manor Manager's seed shop: the
/// castle's current production with stock and a price.
#[must_use]
pub fn buy_list_seed(money: i64, manor_id: i32, seeds: &[SeedForSale]) -> Vec<u8> {
    let mut w = opcodes::BUY_LIST_SEED.writer();
    w.write_i64(money);
    w.write_i32(0);
    w.write_i32(manor_id);
    w.write_i16(seeds.len().to_i16());
    for &(seed_id, amount, price) in seeds {
        w.write_u8(0); // minimum item information
        w.write_i32(seed_id); // object id
        w.write_i32(seed_id); // item id
        w.write_u8(0xFF);
        w.write_i64(amount);
        w.write_u8(5); // item type 2: item
        w.write_u8(0);
        w.write_i16(0); // equipped
        w.write_i64(0); // slot
        w.write_i16(0); // enchant
        w.write_i32(-1);
        w.write_i32(-9999);
        w.write_u8(1);
        w.write_i64(price);
    }
    w.into_bytes()
}

/// One crop the player carries, for [`ex_show_sell_crop_list`].
#[derive(Debug, Clone)]
pub struct SellCropEntry {
    pub object_id: i32,
    pub crop_id: i32,
    pub seed_level: i32,
    pub reward1_item_id: i32,
    pub reward2_item_id: i32,
    /// The manor's procure of this crop: `(amount, price, reward)`, if it
    /// buys any.
    pub procure: Option<(i64, i64, u8)>,
    pub count: i64,
}

/// Port of `serverpackets/ExShowSellCropList` — the crops in the player's
/// bag, with what this manor pays for each.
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

/// Port of `serverpackets/ExShowProcureCropDetail` — every castle that buys
/// `crop_id`: `(castle_id, amount, price, reward)`.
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

/// Port of `serverpackets/ExPCCafePointInfo` — updates the client's PC-cafe
/// point display. Mirrors the 3-arg Java ctor `(points, pointsToAdd, time)`
/// used by `//pccafepoints`: `periodType = 1` (acquisition window),
/// `remainTime = 0`, `pointType` red when spending (`add < 0`) else cyan, and
/// the trailing `time * 3` seconds value.
#[must_use]
pub fn ex_pccafe_point_info(points: i32, add_point: i32, time: i32) -> Vec<u8> {
    // Period type 1 = acquisition; colour 2 = red, 1 = cyan.
    pccafe_point_info(
        points,
        add_point,
        1,
        if add_point < 0 { 2 } else { 1 },
        time,
    )
}

/// `new ExPCCafePointInfo()`: every field 0, period 0 ("don't show the
/// window"). `EnterWorld` sends it to a player with no points.
#[must_use]
pub fn ex_pccafe_point_info_empty() -> Vec<u8> {
    pccafe_point_info(0, 0, 0, 0, 0)
}

/// The packet body: points, the change, the period (0 hidden, 1 acquisition),
/// the hours left (always 0), the change's colour and the seconds × 3.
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

/// Port of `serverpackets/settings/ExUISetting` — the player's stored UI key
/// mapping, replayed verbatim (`game_loop::client::settings` stores the save, the
/// lobby feeds the stored blob back in here; an empty slice = never saved).
#[must_use]
pub fn ex_ui_setting(key_mapping: &[u8]) -> Vec<u8> {
    opcodes::EX_UI_SETTING.rows(key_mapping, |&byte| [U8(byte)])
}

/// Port of `serverpackets/ShowMiniMap` — opens the world-map window.
/// `map_id` 0 = the base world map (1665 = the Seven Signs variant, unused).
/// The trailing byte is the Seven Signs period state (always 0 here).
#[must_use]
pub fn show_mini_map(map_id: i32) -> Vec<u8> {
    opcodes::SHOW_MINI_MAP.packet(&[I32(map_id), U8(0)])
}

/// `serverpackets/ShowCalculator` — opens the calculator window.
#[must_use]
pub fn show_calculator(calculator_id: i32) -> Vec<u8> {
    opcodes::SHOW_CALC.ints(&[calculator_id])
}

/// `serverpackets/ShowXMasSeal` — opens the Christmas seal window.
#[must_use]
pub fn show_xmas_seal(item_id: i32) -> Vec<u8> {
    opcodes::SHOW_XMAS_SEAL.ints(&[item_id])
}

/// Port of `serverpackets/ExAutoSoulShot`: acks a `RequestAutoSoulShot`
/// toggle so the client updates the shortcut's auto-use glow (`itemId`,
/// `enable` 1/0, `type`).
#[must_use]
pub fn ex_auto_soul_shot(item_id: i32, enable: bool, shot_type: i32) -> Vec<u8> {
    opcodes::EX_AUTO_SOUL_SHOT.ints(&[item_id, i32::from(enable), shot_type])
}

#[cfg(test)]
mod tests {
    use super::{CropInfoEntry, ex_show_crop_info};
    use crate::server_packets::opcodes;
    use commons::network::PacketWriter;

    /// `ExShowCropInfo` as far as the crops.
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
        // One crop line, buttons hidden. Byte layout hand-computed against
        // `ExShowCropInfo.writeImpl`.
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
        exp.write_i32(1); // crop count
        exp.write_i32(5000);
        exp.write_i64(10);
        exp.write_i64(40);
        exp.write_i64(999);
        exp.write_u8(2); // reward type
        exp.write_i32(3); // seed level
        exp.write_u8(1);
        exp.write_i32(6000);
        exp.write_u8(1);
        exp.write_i32(6001);
        assert_eq!(bytes, exp.into_bytes());

        // `crops = None` (Java `_crops == null`): header only, no crop count.
        let none = ex_show_crop_info(7, false, None);
        assert_eq!(none, crop_info_head(0, 7).into_bytes());
    }
}
