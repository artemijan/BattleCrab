use commons::network::PacketReader;

const MAX_HARDWARE_ID: usize = 128;

#[derive(Debug, Clone, Default)]
pub struct HardwareInfo {
    pub mac_address: String,
    pub windows_platform_id: i32,
    pub windows_major_version: i32,
    pub windows_minor_version: i32,
    pub windows_build_number: i32,
    pub cpu_name: String,
    pub cpu_speed: i32,
    pub cpu_core_count: i32,
    pub vga_name: String,
    pub vga_driver_version: String,
}

impl HardwareInfo {
    #[must_use]
    pub fn read(ex_body: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(ex_body);
        // Security: the id becomes a word of `admin_punishment_add` commands,
        // where a space or `$` would reshape the command, so only id characters
        // are kept.
        let mac_address = r
            .read_string()?
            .chars()
            .take(MAX_HARDWARE_ID)
            .map(|c| match c {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | ':' | '.' | '_' => c,
                _ => '_',
            })
            .collect();
        let windows_platform_id = r.read_i32()?;
        let windows_major_version = r.read_i32()?;
        let windows_minor_version = r.read_i32()?;
        let windows_build_number = r.read_i32()?;
        r.read_i32()?;
        r.read_i32()?;
        r.read_bytes(16)?;
        let cpu_name = r.read_string()?;
        let cpu_speed = r.read_i32()?;
        let cpu_core_count = i32::from(r.read_u8()?.cast_signed());
        r.read_i32()?;
        r.read_i32()?;
        r.read_i32()?;
        r.read_i32()?;
        r.read_i32()?;
        r.read_i32()?;
        r.read_u8()?;
        r.read_i32()?;
        r.read_i32()?;
        r.read_i16()?;
        let vga_name = r.read_string()?;
        let vga_driver_version = r.read_string()?;
        Some(Self {
            mac_address,
            windows_platform_id,
            windows_major_version,
            windows_minor_version,
            windows_build_number,
            cpu_name,
            cpu_speed,
            cpu_core_count,
            vga_name,
            vga_driver_version,
        })
    }
}

#[must_use]
pub fn read_ex_opcode(body_after_opcode: &[u8]) -> Option<(u16, &[u8])> {
    if body_after_opcode.len() < 2 {
        return None;
    }
    let sub = u16::from_le_bytes([body_after_opcode[0], body_after_opcode[1]]);
    Some((sub, &body_after_opcode[2..]))
}

#[must_use]
pub fn read_name_creatable(ex_body: &[u8]) -> Option<String> {
    PacketReader::new(ex_body).read_string()
}

#[must_use]
pub fn read_2nd_password_verify(ex_body: &[u8]) -> Option<String> {
    PacketReader::new(ex_body).read_string()
}

/// `(op, pin, new_pin)`: op 0 sets a PIN, 2 changes it; `new_pin` only for a
/// change.
#[must_use]
pub fn read_2nd_password_req(ex_body: &[u8]) -> Option<(u8, String, Option<String>)> {
    let mut r = PacketReader::new(ex_body);
    let change = r.read_u8()?;
    let password = r.read_string()?;
    let new_password = if change == 2 {
        Some(r.read_string()?)
    } else {
        None
    };
    Some((change, password, new_password))
}

#[must_use]
pub fn read_selected_quest_zone_id(ex_body: &[u8]) -> Option<i32> {
    PacketReader::new(ex_body).read_i32()
}

/// A missing or short version reads as 0.
pub struct ProtocolVersion {
    pub version: i32,
}

impl ProtocolVersion {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Self {
        let mut r = PacketReader::new(body_after_opcode);
        Self {
            version: r.read_i32().unwrap_or(0),
        }
    }
}

/// Field order: name, playKey2, playKey1, loginKey1, loginKey2. A name no
/// account can have fails to parse, before it reaches the login server or the
/// logs.
pub struct AuthLogin {
    pub login_name: String,
    pub play_key1: i32,
    pub play_key2: i32,
    pub login_key1: i32,
    pub login_key2: i32,
}

impl AuthLogin {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        // Trimmed as the login server does, or its session key is not found.
        let login_name = commons::crypt::trim_credential(&r.read_string()?).to_lowercase();
        if !commons::crypt::is_account_name(&login_name) {
            return None;
        }
        let play_key2 = r.read_i32()?;
        let play_key1 = r.read_i32()?;
        let login_key1 = r.read_i32()?;
        let login_key2 = r.read_i32()?;
        Some(Self {
            login_name,
            play_key1,
            play_key2,
            login_key1,
            login_key2,
        })
    }
}

pub struct CharacterCreate {
    pub name: String,
    /// What the client claims; the stored race comes from the class template.
    pub race: i32,
    pub is_female: bool,
    pub class_id: i32,
    pub hair_style: i32,
    pub hair_color: i32,
    pub face: i32,
}

impl CharacterCreate {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let name = r.read_string()?;
        let race = r.read_i32()?;
        let is_female = r.read_i32()? != 0;
        let class_id = r.read_i32()?;
        for _ in 0..6 {
            r.read_i32()?;
        }
        let hair_style = r.read_i32()? & 0xff;
        let hair_color = r.read_i32()? & 0xff;
        let face = r.read_i32()? & 0xff;
        Some(Self {
            name,
            race,
            is_female,
            class_id,
            hair_style,
            hair_color,
            face,
        })
    }
}

/// Also reads `RequestUnEquipItem`, whose single int (a paperdoll index) has
/// the same shape.
#[must_use]
pub fn read_char_slot(body_after_opcode: &[u8]) -> Option<i32> {
    PacketReader::new(body_after_opcode).read_i32()
}

#[cfg(test)]
mod tests {
    use super::*;
    use commons::network::PacketWriter;

    fn auth_login(name: &str) -> Option<AuthLogin> {
        let mut w = PacketWriter::new();
        w.write_string(name);
        for key in [1, 2, 3, 4] {
            w.write_i32(key);
        }
        AuthLogin::read(&w.into_bytes())
    }

    #[test]
    fn auth_login_takes_only_names_an_account_can_have() {
        assert_eq!(auth_login(" Tester ").unwrap().login_name, "tester");
        let longest = "a".repeat(64);
        assert_eq!(auth_login(&longest).unwrap().login_name, longest);

        assert!(auth_login(&"a".repeat(65)).is_none());
        assert!(auth_login(&"a".repeat(32_000)).is_none());
        assert!(auth_login("a\nWARN forged line").is_none());
    }
}
