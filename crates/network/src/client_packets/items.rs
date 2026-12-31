use commons::network::PacketReader;
use commons::number::ToNumber;

pub struct UseItem {
    pub object_id: i32,
    pub ctrl_pressed: bool,
}

impl UseItem {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let object_id = r.read_i32()?;
        let ctrl_pressed = r.read_i32()? != 0;
        Some(Self {
            object_id,
            ctrl_pressed,
        })
    }
}

/// `order` is the slot the client wants the item stored at (`items.loc_data`).
/// Entries over `LIMIT` are silently dropped.
pub struct RequestSaveInventoryOrder {
    pub order: Vec<(i32, i32)>,
}

impl RequestSaveInventoryOrder {
    const LIMIT: usize = 125;

    #[must_use]
    pub fn read(ex_body: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(ex_body);
        // A negative count reads as a huge one, so as the limit.
        let count = (r.read_i32()?.cast_unsigned() as usize).min(Self::LIMIT);
        let mut order = Vec::with_capacity(count);
        for _ in 0..count {
            let object_id = r.read_i32()?;
            let slot = r.read_i32()?;
            order.push((object_id, slot));
        }
        Some(Self { order })
    }
}

pub struct RequestDestroyItem {
    pub object_id: i32,
    pub count: i64,
}

impl RequestDestroyItem {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let (object_id, count) = read_item_line(&mut PacketReader::new(body_after_opcode))?;
        Some(Self { object_id, count })
    }
}

pub(super) fn read_item_line(r: &mut PacketReader) -> Option<(i32, i64)> {
    Some((r.read_i32()?, r.read_i64()?))
}

/// A malformed line rejects the whole packet: taking the valid prefix of a
/// tampered list allows a partial transfer, which duplicates items. Callers
/// apply their own cap on `count`.
pub fn read_item_lines(r: &mut PacketReader, count: i32) -> Option<Vec<(i32, i64)>> {
    let mut items = Vec::with_capacity(count.min(512).to_usize());
    for _ in 0..count {
        let (object_id, cnt) = read_item_line(r)?;
        if object_id < 1 || cnt < 0 {
            return None;
        }
        items.push((object_id, cnt));
    }
    Some(items)
}

pub struct RefineRequest {
    pub target_obj: i32,
    pub mineral_obj: i32,
    pub fee_obj: i32,
    pub fee_count: i64,
}

impl RefineRequest {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        Some(Self {
            target_obj: r.read_i32()?,
            mineral_obj: r.read_i32()?,
            fee_obj: r.read_i32()?,
            fee_count: r.read_i64()?,
        })
    }
}

pub struct MultiSellChoose {
    pub list_id: i32,
    pub entry_id: i32,
    pub amount: i64,
    /// The client echoes it back; the exchange is refused when it disagrees
    /// with the item paired with that row.
    pub enchant_level: i32,
    pub augment_options: [i32; 2],
    /// Attack attribute type and power, then the fire, water, wind, earth, holy
    /// and dark defence.
    pub attributes: [i16; 8],
    pub ensoul_options: Vec<i32>,
    pub ensoul_special_options: Vec<i32>,
}

impl MultiSellChoose {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let list_id = r.read_i32()?;
        let entry_id = r.read_i32()?;
        let amount = r.read_i64()?;
        let enchant_level = i32::from(r.read_i16()?);
        let augment_options = [r.read_i32()?, r.read_i32()?];
        let mut attributes = [0i16; 8];
        for value in &mut attributes {
            *value = r.read_i16()?;
        }
        let read_ids = |r: &mut PacketReader| -> Option<Vec<i32>> {
            let count = usize::try_from(r.read_u8()?.cast_signed()).ok()?;
            (0..count).map(|_| r.read_i32()).collect()
        };
        let ensoul_options = read_ids(&mut r)?;
        let ensoul_special_options = read_ids(&mut r)?;
        Some(Self {
            list_id,
            entry_id,
            amount,
            enchant_level,
            augment_options,
            attributes,
            ensoul_options,
            ensoul_special_options,
        })
    }
}

pub struct RequestDropItem {
    pub object_id: i32,
    pub count: i64,
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl RequestDropItem {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let (object_id, count) = read_item_line(&mut r)?;
        let [x, y, z] = r.read_i32_array()?;
        Some(Self {
            object_id,
            count,
            x,
            y,
            z,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use commons::network::PacketWriter;

    fn save_order_body(count: i32, pairs: &[(i32, i32)]) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_i32(count);
        for &(object_id, order) in pairs {
            w.write_i32(object_id);
            w.write_i32(order);
        }
        w.into_bytes()
    }

    #[test]
    fn save_inventory_order_reads_the_claimed_pairs_up_to_the_limit() {
        const LIMIT: usize = RequestSaveInventoryOrder::LIMIT;
        let few = [(1000, 0), (1001, 2), (1002, 1)];
        let many: Vec<_> = (0..LIMIT.to_i32() + 10).map(|i| (2000 + i, i)).collect();
        for (case, claimed, sent, want) in [
            ("three pairs", 3, &few[..], Some(&few[..])),
            (
                "over the limit",
                many.len().to_i32(),
                &many[..],
                Some(&many[..LIMIT]),
            ),
            ("truncated", 2, &few[..1], None),
        ] {
            let read = RequestSaveInventoryOrder::read(&save_order_body(claimed, sent));
            assert_eq!(read.map(|pkt| pkt.order), want.map(<[_]>::to_vec), "{case}");
        }
    }
}
