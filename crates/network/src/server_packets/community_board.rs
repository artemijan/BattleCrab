use super::opcodes;
use commons::network::Opcode;

/// The client needs all eight of these strings before the content.
const NAV_BYPASSES: [&str; 8] = [
    "bypass _bbshome",
    "bypass _bbsgetfav",
    "bypass _bbsloc",
    "bypass _bbsclan",
    "bypass _bbsmemo",
    "bypass _bbsmail",
    "bypass _bbsfriends",
    "bypass bbs_add_fav",
];

/// `id` is the client's reassembly tag: "101", "102", "103", or "1001" for the
/// multi-edit window. A `None` chunk is sent as the literal "null", which the
/// client treats as an empty continuation.
#[must_use]
pub fn show_board(id: &str, html: Option<&str>) -> Vec<u8> {
    write(1, &format!("{id}\u{0008}{}", html.unwrap_or("null")))
}

#[must_use]
pub fn show_board_hide() -> Vec<u8> {
    write(0, "")
}

fn write(show_board: u8, content: &str) -> Vec<u8> {
    let mut w = opcodes::SHOW_BOARD.writer();
    w.write_u8(show_board);
    for s in NAV_BYPASSES {
        w.write_string(s);
    }
    w.write_string(content);
    w.into_bytes()
}

/// `show_radar`: 0 show, 1 delete, 2 add.
#[must_use]
pub fn radar_control(show_radar: i32, radar_type: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    opcodes::RADAR_CONTROL.ints(&[show_radar, radar_type, x, y, z])
}
