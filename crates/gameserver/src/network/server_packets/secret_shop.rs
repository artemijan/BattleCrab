//! The Secret Shop window (Java `ExFestivalBmInfo`, `ExFestivalBmAllItemInfo`,
//! `ExFestivalBmTopItemInfo`, `ExFestivalBmGame`).

use commons::network::PacketWriter;

use super::opcodes;

fn header(op: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(op);
    w
}

/// One reward line: grade (1 top … 3 low), item id, left and total stock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FestivalBmItem {
    pub grade: u8,
    pub id: i32,
    pub current: i32,
    pub total: i32,
}

fn write_item(w: &mut PacketWriter, item: &FestivalBmItem) {
    w.write_u8(item.grade);
    w.write_i32(item.id);
    w.write_i32(item.current);
    w.write_i32(item.total);
}

/// `ExFestivalBmInfo`: the ticket, how many the player holds, and the cost
/// of a draw.
pub fn ex_festival_bm_info(ticket_id: i32, amount: i32, per_game: i32) -> Vec<u8> {
    let mut w = header(opcodes::EX_FESTIVAL_BM_INFO);
    w.write_i32(ticket_id);
    w.write_i64(amount as i64);
    w.write_i32(per_game);
    w.into_bytes()
}

/// `ExFestivalBmAllItemInfo`: the count of every reward, then the top,
/// middle and low grades in that order.
pub fn ex_festival_bm_all_item_info(items: &[FestivalBmItem]) -> Vec<u8> {
    let mut w = header(opcodes::EX_FESTIVAL_BM_ALL_ITEM_INFO);
    w.write_i32(20);
    w.write_i32(items.len() as i32);
    for grade in 1..=3 {
        for item in items.iter().filter(|i| i.grade == grade) {
            write_item(&mut w, item);
        }
    }
    w.into_bytes()
}

/// `ExFestivalBmTopItemInfo`: open (1) or closed (2), the milliseconds to
/// the next change as Java's `(int) ms / 1000`, and three top rewards,
/// padded with empty lines. `None` is Java's null list.
pub fn ex_festival_bm_top_item_info(
    time_ms: i64,
    open: bool,
    items: Option<&[FestivalBmItem]>,
) -> Vec<u8> {
    let mut w = header(opcodes::EX_FESTIVAL_BM_TOP_ITEM_INFO);
    w.write_u8(if open { 1 } else { 2 });
    w.write_i32(20);
    w.write_i32((time_ms as i32) / 1000);
    w.write_i32(3);
    let mut written = 0;
    for item in items.unwrap_or_default().iter().filter(|i| i.grade == 1) {
        written += 1;
        write_item(&mut w, item);
    }
    for _ in written..3 {
        write_item(
            &mut w,
            &FestivalBmItem {
                grade: 0,
                id: 0,
                current: 0,
                total: 0,
            },
        );
    }
    w.into_bytes()
}

/// `ExFestivalBmGame`: the draw's result.
pub fn ex_festival_bm_game(
    ticket_id: i32,
    amount: i32,
    per_game: i32,
    grade: u8,
    reward_id: i32,
    reward_count: i32,
    result: u8,
) -> Vec<u8> {
    let mut w = header(opcodes::EX_FESTIVAL_BM_GAME);
    w.write_u8(result);
    w.write_i32(ticket_id);
    w.write_i64(amount as i64);
    w.write_i32(per_game);
    w.write_u8(grade);
    w.write_i32(reward_id);
    w.write_i32(reward_count);
    w.into_bytes()
}
