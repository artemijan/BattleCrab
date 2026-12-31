//! Soul crystal (ensoul) server packets: the two NPC windows and the two
//! results.

use super::opcodes;
use commons::network::Opcode;
use commons::number::ToNumber;

/// `ExShowEnsoulWindow` — open the soul crystal window. Empty body.
#[must_use]
pub fn ex_show_ensoul_window() -> Vec<u8> {
    opcodes::EX_SHOW_ENSOUL_WINDOW.packet(&[])
}

/// `ExShowEnsoulExtractionWindow` — open the extraction window. Empty body.
#[must_use]
pub fn ex_show_ensoul_extraction_window() -> Vec<u8> {
    opcodes::EX_ENSOUL_EXTRACTION_SHOW.packet(&[])
}

/// `ExEnsoulResult` — the success byte, then the item's regular and special
/// options, each list a count byte and the ids.
#[must_use]
pub fn ex_ensoul_result(success: bool, regular: &[i32], special: &[i32]) -> Vec<u8> {
    let mut w = opcodes::EX_ENSOUL_RESULT.writer();
    w.write_u8(u8::from(success));
    write_options(&mut w, regular, special);
    w.into_bytes()
}

/// `ExEnSoulExtractionResult` — the success byte; only a success carries the
/// item's two option lists.
#[must_use]
pub fn ex_ensoul_extraction_result(success: bool, regular: &[i32], special: &[i32]) -> Vec<u8> {
    let mut w = opcodes::EX_ENSOUL_EXTRACTION_RESULT.writer();
    w.write_u8(u8::from(success));
    if success {
        write_options(&mut w, regular, special);
    }
    w.into_bytes()
}

fn write_options(w: &mut commons::network::PacketWriter, regular: &[i32], special: &[i32]) {
    for list in [regular, special] {
        w.write_u8(list.len().to_u8());
        for &id in list {
            w.write_i32(id);
        }
    }
}
