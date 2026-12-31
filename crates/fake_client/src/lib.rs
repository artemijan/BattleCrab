pub mod tls;

use commons::network::PacketWriter;

#[must_use]
pub fn auth_login(user: &str, password: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0x00);
    for text in [user, password] {
        w.write_string(text);
    }
    w.into_bytes()
}
