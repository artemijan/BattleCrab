use super::items::{read_item_line, read_item_lines};
use commons::network::PacketReader;
use commons::number::ToNumber;

/// `None` for a count under 1, lines that do not fill the rest of the packet,
/// or a line `read_line` refuses.
fn read_lines<'a, T>(
    r: &mut PacketReader<'a>,
    count: i32,
    line_length: usize,
    read_line: impl Fn(&mut PacketReader<'a>) -> Option<T>,
) -> Option<Vec<T>> {
    if count <= 0 || count.to_usize() * line_length != r.remaining() {
        return None;
    }
    let mut lines = Vec::with_capacity(count.to_usize());
    for _ in 0..count {
        lines.push(read_line(r)?);
    }
    Some(lines)
}

/// `(object id, count, price)` lines.
fn read_priced_lines(r: &mut PacketReader, count: i32) -> Option<Vec<(i32, i64, i64)>> {
    const BATCH_LENGTH: usize = 20;
    read_lines(r, count, BATCH_LENGTH, |r| {
        let (object_id, cnt, price) = r.read::<(i32, i64, i64)>()?;
        (object_id >= 1 && cnt >= 1 && price >= 0).then_some((object_id, cnt, price))
    })
}

fn skip_soul_crystal_options(r: &mut PacketReader) -> Option<()> {
    for _ in 0..2 {
        for _ in 0..r.read_u8()? {
            r.read_i32()?;
        }
    }
    Some(())
}

pub struct BuyLine {
    pub item_id: i32,
    pub count: i64,
}

/// Any id or count that is not positive refuses the whole request.
pub struct RequestBuyItem {
    pub list_id: i32,
    /// `None` on a bad size or line; the handler answers `ActionFailed` and
    /// applies the `MAX_ITEM_IN_PACKET` cap.
    pub items: Option<Vec<BuyLine>>,
}

impl RequestBuyItem {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        const BATCH_LENGTH: usize = 12;
        let mut r = PacketReader::new(body_after_opcode);
        let (list_id, size) = r.read::<(i32, i32)>()?;
        let items = read_lines(&mut r, size, BATCH_LENGTH, |r| {
            let (item_id, count) = r.read::<(i32, i64)>()?;
            (item_id >= 1 && count >= 1).then_some(BuyLine { item_id, count })
        });
        Some(Self { list_id, items })
    }
}

pub struct WarehouseItemList {
    pub items: Vec<(i32, i64)>,
}

impl WarehouseItemList {
    /// The handlers apply the `MAX_ITEM_IN_PACKET` cap, and deposit also
    /// refuses a zero count.
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        const BATCH_LENGTH: usize = 12;
        let mut r = PacketReader::new(body_after_opcode);
        let count = r.read_i32()?;
        if count <= 0 || count.to_usize() * BATCH_LENGTH != r.remaining() {
            return None;
        }
        let items = read_item_lines(&mut r, count)?;
        Some(Self { items })
    }
}

pub struct AddTradeItem {
    pub object_id: i32,
    pub count: i64,
}

impl AddTradeItem {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        r.read_i32()?;
        let (object_id, count) = read_item_line(&mut r)?;
        Some(Self { object_id, count })
    }
}

pub struct StoreSellLine {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub price: i64,
}

/// `object_id` on a line is the 1-based slot in the store's wanted list.
pub struct StoreSellRequest {
    pub store_player: i32,
    pub items: Option<Vec<StoreSellLine>>,
}

pub struct StoreBuyRequest {
    pub store_player: i32,
    pub items: Option<Vec<(i32, i64, i64)>>,
}

pub struct WantedLine {
    pub item_id: i32,
    pub enchant: i32,
    pub count: i64,
    pub price: i64,
}

impl WantedLine {
    fn read(r: &mut PacketReader) -> Option<Self> {
        let (item_id, enchant, _unknown, count, price) = r.read::<(i32, i16, i16, i64, i64)>()?;
        Some(Self {
            item_id,
            enchant: i32::from(enchant),
            count,
            price,
        })
    }

    fn is_valid(&self) -> bool {
        self.item_id >= 1 && self.count >= 1 && self.price >= 0
    }
}

pub struct PrivateStoreItemList;

impl PrivateStoreItemList {
    /// The flag is package sale: 1 opens a package store. The lines are
    /// `(object id, count, price)`, `None` on a bad count or line; the handler
    /// applies the `MAX_ITEM_IN_PACKET` cap.
    #[must_use]
    pub fn read_set_list(body_after_opcode: &[u8]) -> Option<(bool, Option<Vec<(i32, i64, i64)>>)> {
        let mut r = PacketReader::new(body_after_opcode);
        let packaged = r.read_i32()? == 1;
        let count = r.read_i32()?;
        Some((packaged, read_priced_lines(&mut r, count)))
    }

    #[must_use]
    pub fn read_buy(body_after_opcode: &[u8]) -> Option<StoreBuyRequest> {
        let mut r = PacketReader::new(body_after_opcode);
        let store_player = r.read_i32()?;
        let count = r.read_i32()?;
        Some(StoreBuyRequest {
            store_player,
            items: read_priced_lines(&mut r, count),
        })
    }

    /// Wanted lines are keyed by item id. The two ensoul arrays must be read
    /// past, or every line after the first is misread.
    #[must_use]
    pub fn read_set_list_buy(body_after_opcode: &[u8]) -> Option<Vec<WantedLine>> {
        let mut r = PacketReader::new(body_after_opcode);
        let count = r.read_i32()?;
        if count < 1 {
            return None;
        }
        let mut items = Vec::with_capacity(count.min(500).to_usize());
        for _ in 0..count {
            let line = WantedLine::read(&mut r)?;
            let _option1 = r.read_i32()?;
            let _option2 = r.read_i32()?;
            for _ in 0..8 {
                r.read_i16()?;
            }
            let _visual_id = r.read_i32()?;
            skip_soul_crystal_options(&mut r)?;
            if !line.is_valid() {
                return None;
            }
            items.push(line);
        }
        Some(items)
    }

    /// The soul crystal tail makes lines vary in length, so a count the bytes
    /// left cannot hold is refused before anything is allocated.
    #[must_use]
    pub fn read_store_sell(body_after_opcode: &[u8]) -> Option<StoreSellRequest> {
        const MIN_LINE_LENGTH: usize = 42;
        let mut r = PacketReader::new(body_after_opcode);
        let store_player = r.read_i32()?;
        let count = r.read_i32()?;
        let refused = Some(StoreSellRequest {
            store_player,
            items: None,
        });
        if count <= 0 || count.to_usize() > r.remaining() / MIN_LINE_LENGTH {
            return refused;
        }
        let mut items = Vec::with_capacity(count.to_usize());
        for _ in 0..count {
            let object_id = r.read_i32()?;
            let line = WantedLine::read(&mut r)?;
            let _visual = r.read_i32()?;
            let _option1 = r.read_i32()?;
            let _option2 = r.read_i32()?;
            skip_soul_crystal_options(&mut r)?;
            if !line.is_valid() {
                return refused;
            }
            items.push(StoreSellLine {
                object_id,
                item_id: line.item_id,
                count: line.count,
                price: line.price,
            });
        }
        Some(StoreSellRequest {
            store_player,
            items: Some(items),
        })
    }
}

pub struct RequestSellItem {
    pub list_id: i32,
    /// `(object id, item id, count)` per line; `None` on a bad line, answered
    /// with `ActionFailed`. The handler applies the `MAX_ITEM_IN_PACKET` cap.
    pub items: Option<Vec<(i32, i32, i64)>>,
}

impl RequestSellItem {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        const BATCH_LENGTH: usize = 16;
        let mut r = PacketReader::new(body_after_opcode);
        let (list_id, size) = r.read::<(i32, i32)>()?;
        let items = read_lines(&mut r, size, BATCH_LENGTH, |r| {
            let (object_id, item_id, count) = r.read::<(i32, i32, i64)>()?;
            (object_id >= 1 && item_id >= 1 && count >= 1).then_some((object_id, item_id, count))
        });
        Some(Self { list_id, items })
    }
}

/// `indexes` are positions in the refund list.
pub struct RequestRefundItem {
    pub list_id: i32,
    /// `None` on a bad count; the handler applies the `MAX_ITEM_IN_PACKET` cap.
    pub indexes: Option<Vec<i32>>,
}

impl RequestRefundItem {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        const BATCH_LENGTH: usize = 4;
        let mut r = PacketReader::new(body_after_opcode);
        let (list_id, count) = r.read::<(i32, i32)>()?;
        let indexes = read_lines(
            &mut r,
            count,
            BATCH_LENGTH,
            commons::network::PacketReader::read_i32,
        );
        Some(Self { list_id, indexes })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ManufactureLine {
    pub recipe_id: i32,
    pub cost: i64,
}

/// `None`, which the handler answers rather than drops, for a count that is not
/// positive or does not match the bytes left, or a negative cost. The handler
/// applies the `MAX_ITEM_IN_PACKET` cap.
#[must_use]
pub fn read_recipe_shop_list_set(body: &[u8]) -> Option<Vec<ManufactureLine>> {
    const BATCH_LENGTH: usize = 12;
    let mut r = PacketReader::new(body);
    let count = r.read_i32()?;
    read_lines(&mut r, count, BATCH_LENGTH, |r| {
        let (recipe_id, cost) = r.read::<(i32, i64)>()?;
        (cost >= 0).then_some(ManufactureLine { recipe_id, cost })
    })
}

/// Offerings are items given up for a better success chance; nothing is read
/// past a count that is not positive.
fn read_offerings(r: &mut PacketReader) -> Option<Vec<(i32, i64)>> {
    let count = r.read_i32()?;
    let mut offerings = Vec::new();
    for _ in 0..count.max(0) {
        offerings.push(read_item_line(r)?);
    }
    Some(offerings)
}

#[must_use]
pub fn read_recipe_item_make_self(body: &[u8]) -> Option<(i32, Vec<(i32, i64)>)> {
    let mut r = PacketReader::new(body);
    let id = r.read_i32()?;
    Some((id, read_offerings(&mut r)?))
}

#[derive(Debug, Clone)]
pub struct RecipeShopMakeItem {
    pub manufacturer: i32,
    pub recipe_id: i32,
    /// The price the buyer saw; the craft is refused when it no longer matches
    /// the shop's.
    pub price: i64,
    pub offerings: Vec<(i32, i64)>,
}

#[must_use]
pub fn read_recipe_shop_make_item(body: &[u8]) -> Option<RecipeShopMakeItem> {
    let mut r = PacketReader::new(body);
    Some(RecipeShopMakeItem {
        manufacturer: r.read_i32()?,
        recipe_id: r.read_i32()?,
        price: r.read_i64()?,
        offerings: read_offerings(&mut r)?,
    })
}

#[must_use]
pub fn read_recipe_shop_make_info(body: &[u8]) -> Option<(i32, i32)> {
    let mut r = PacketReader::new(body);
    Some((r.read_i32()?, r.read_i32()?))
}

#[must_use]
pub fn read_recipe_single_int(body: &[u8]) -> Option<i32> {
    PacketReader::new(body).read_i32()
}

#[must_use]
pub fn read_recipe_shop_message_set(body: &[u8]) -> Option<String> {
    PacketReader::new(body).read_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use commons::network::PacketWriter;

    fn store_sell(count: i32, tails: &[u8]) -> Option<StoreSellRequest> {
        let mut w = PacketWriter::new();
        w.write_i32(77);
        w.write_i32(count);
        for &options in tails {
            w.write_i32(1);
            w.write_i32(1458);
            w.write_i16(0);
            w.write_i16(0);
            w.write_i64(3);
            w.write_i64(100);
            for _ in 0..3 {
                w.write_i32(0);
            }
            w.write_u8(options);
            for _ in 0..options {
                w.write_i32(7);
            }
            w.write_u8(0);
        }
        PrivateStoreItemList::read_store_sell(&w.into_bytes())
    }

    #[test]
    fn a_store_sell_count_is_held_to_the_bytes_sent() {
        for tails in [&[0][..], &[0, 0], &[2, 0]] {
            let lines = store_sell(tails.len().to_i32(), tails).unwrap().items;
            assert_eq!(lines.unwrap().len(), tails.len());
        }
        for count in [2, i32::MAX, 0, -1] {
            let request = store_sell(count, &[0]).unwrap();
            assert_eq!(request.store_player, 77);
            assert!(request.items.is_none(), "{count} lines claimed, one sent");
        }
    }

    #[test]
    fn buy_list_lines_skip_their_ensoul_arrays() {
        let mut w = PacketWriter::new();
        w.write_i32(2);
        for (item_id, regular, special) in [(1458, 2, 1), (1459, 0, 0)] {
            w.write_i32(item_id);
            w.write_i16(0);
            w.write_i16(0);
            w.write_i64(3);
            w.write_i64(100);
            w.write_i32(0);
            w.write_i32(0);
            for _ in 0..8 {
                w.write_i16(0);
            }
            w.write_i32(0);
            w.write_u8(regular);
            for _ in 0..regular {
                w.write_i32(7);
            }
            w.write_u8(special);
            for _ in 0..special {
                w.write_i32(8);
            }
        }
        let lines = PrivateStoreItemList::read_set_list_buy(&w.into_bytes()).unwrap();
        assert_eq!(
            lines.iter().map(|l| l.item_id).collect::<Vec<_>>(),
            [1458, 1459]
        );
        assert!(lines.iter().all(|l| l.count == 3 && l.price == 100));
    }
}
