//! The captcha (Java `serverpackets/captcha`).

use commons::network::PacketWriter;

use super::opcodes;

/// `ReceiveBotCaptchaImage`: the captcha's id, the seconds left and its
/// `.dds`.
pub fn receive_bot_captcha_image(id: i32, time: i32, data: &[u8]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CAPTCHA_IMAGE);
    w.write_i64(i64::from(id));
    w.write_u8(2); // unk
    w.write_i32(time);
    w.write_bytes(data);
    w.into_bytes()
}

/// `ReceiveBotCaptchaResult`: 1 solved, 0 failed.
pub fn receive_bot_captcha_result(ok: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_CAPTCHA_ANSWER_RESULT);
    w.write_i32(i32::from(ok));
    w.into_bytes()
}
