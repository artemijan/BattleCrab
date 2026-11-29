//! The handshake and character-selection packets: protocol version, auth,
//! creation, and the hardware-id block that rides along with them.

use commons::network::PacketReader;

/// A client's hardware fingerprint (Java `ClientHardwareInfoHolder`, G31),
/// reported by `RequestHardWareInfo`. Java's `equals` compares the MAC
/// address only, so callers matching clients compare `mac_address`; HWID
/// punishments key off it too.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HardwareInfo {
    pub mac_address: String,
    pub windows_platform_id: i32,
    pub windows_major_version: i32,
    pub windows_minor_version: i32,
    pub windows_build_number: i32,
    pub directx_version: i32,
    pub directx_revision: i32,
    pub cpu_name: String,
    pub cpu_speed: i32,
    pub cpu_core_count: i32,
    pub vga_count: i32,
    pub vga_pcx_speed: i32,
    pub phys_memory_slot1: i32,
    pub phys_memory_slot2: i32,
    pub phys_memory_slot3: i32,
    pub video_memory: i32,
    pub vga_version: i32,
    pub vga_name: String,
    pub vga_driver_version: String,
}

/// `AccountVariables.HWIDSLIT_VAR`: the separator of the stored form.
const HWID_SPLIT: char = '\t';

impl HardwareInfo {
    /// Parse an Essence `RequestHardWareInfo` body (`readImpl`'s layout,
    /// skipped fields included).
    pub fn read(ex_body: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(ex_body);
        let mac_address = r.read_string()?;
        let windows_platform_id = r.read_i32()?;
        let windows_major_version = r.read_i32()?;
        let windows_minor_version = r.read_i32()?;
        let windows_build_number = r.read_i32()?;
        let directx_version = r.read_i32()?;
        let directx_revision = r.read_i32()?;
        r.read_bytes(16)?;
        let cpu_name = r.read_string()?;
        let cpu_speed = r.read_i32()?;
        let cpu_core_count = i32::from(r.read_u8()? as i8);
        r.read_i32()?;
        let vga_count = r.read_i32()?;
        let vga_pcx_speed = r.read_i32()?;
        let phys_memory_slot1 = r.read_i32()?;
        let phys_memory_slot2 = r.read_i32()?;
        let phys_memory_slot3 = r.read_i32()?;
        r.read_u8()?;
        let video_memory = r.read_i32()?;
        r.read_i32()?;
        let vga_version = i32::from(r.read_i16()?);
        let vga_name = r.read_string()?;
        let vga_driver_version = r.read_string()?;
        Some(Self {
            mac_address,
            windows_platform_id,
            windows_major_version,
            windows_minor_version,
            windows_build_number,
            directx_version,
            directx_revision,
            cpu_name,
            cpu_speed,
            cpu_core_count,
            vga_count,
            vga_pcx_speed,
            phys_memory_slot1,
            phys_memory_slot2,
            phys_memory_slot3,
            video_memory,
            vga_version,
            vga_name,
            vga_driver_version,
        })
    }

    /// `store`: the 19 fields joined with a tab, the `HWID` account
    /// variable's value.
    pub fn to_stored(&self) -> String {
        [
            self.mac_address.clone(),
            self.windows_platform_id.to_string(),
            self.windows_major_version.to_string(),
            self.windows_minor_version.to_string(),
            self.windows_build_number.to_string(),
            self.directx_version.to_string(),
            self.directx_revision.to_string(),
            self.cpu_name.clone(),
            self.cpu_speed.to_string(),
            self.cpu_core_count.to_string(),
            self.vga_count.to_string(),
            self.vga_pcx_speed.to_string(),
            self.phys_memory_slot1.to_string(),
            self.phys_memory_slot2.to_string(),
            self.phys_memory_slot3.to_string(),
            self.video_memory.to_string(),
            self.vga_version.to_string(),
            self.vga_name.clone(),
            self.vga_driver_version.clone(),
        ]
        .join(&HWID_SPLIT.to_string())
    }

    /// `new ClientHardwareInfoHolder(String)`. Java throws on a malformed
    /// value; `None` here.
    pub fn from_stored(info: &str) -> Option<Self> {
        let f: Vec<&str> = info.split(HWID_SPLIT).collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse::<i32>().ok());
        Some(Self {
            mac_address: (*f.first()?).to_string(),
            windows_platform_id: n(1)?,
            windows_major_version: n(2)?,
            windows_minor_version: n(3)?,
            windows_build_number: n(4)?,
            directx_version: n(5)?,
            directx_revision: n(6)?,
            cpu_name: (*f.get(7)?).to_string(),
            cpu_speed: n(8)?,
            cpu_core_count: n(9)?,
            vga_count: n(10)?,
            vga_pcx_speed: n(11)?,
            phys_memory_slot1: n(12)?,
            phys_memory_slot2: n(13)?,
            phys_memory_slot3: n(14)?,
            video_memory: n(15)?,
            vga_version: n(16)?,
            vga_name: (*f.get(17)?).to_string(),
            vga_driver_version: (*f.get(18)?).to_string(),
        })
    }
}

/// Split an extended-packet body (after the `0xD0` opcode) into its 2-byte LE
/// sub-opcode and the remaining payload.
pub fn read_ex_opcode(body_after_opcode: &[u8]) -> Option<(u16, &[u8])> {
    if body_after_opcode.len() < 2 {
        return None;
    }
    let sub = u16::from_le_bytes([body_after_opcode[0], body_after_opcode[1]]);
    Some((sub, &body_after_opcode[2..]))
}

/// The name field of `RequestCharacterNameCreatable` (after the sub-opcode).
pub fn read_name_creatable(ex_body: &[u8]) -> Option<String> {
    PacketReader::new(ex_body).read_string()
}

/// The quest-zone id of `ExSendSelectedQuestZoneID` (`readInt`, after the
/// sub-opcode).
pub fn read_selected_quest_zone_id(ex_body: &[u8]) -> Option<i32> {
    PacketReader::new(ex_body).read_i32()
}

/// Port of `clientpackets/ProtocolVersion`. Never encrypted (first packet).
/// A missing/short version reads as 0 (Java swallows the exception → `_version = 0`).
pub struct ProtocolVersion {
    pub version: i32,
}

impl ProtocolVersion {
    /// `readImpl`: the opcode byte has already been consumed by the dispatcher.
    pub fn read(body_after_opcode: &[u8]) -> Self {
        let mut r = PacketReader::new(body_after_opcode);
        Self {
            version: r.read_i32().unwrap_or(0),
        }
    }
}

/// Port of `clientpackets/AuthLogin`. The account name and the two session-key
/// halves the client echoes from the login handoff. Field order matches
/// `readImpl`: name, playKey2, playKey1, loginKey1, loginKey2.
pub struct AuthLogin {
    pub login_name: String,
    pub play_key1: i32,
    pub play_key2: i32,
    pub login_key1: i32,
    pub login_key2: i32,
}

impl AuthLogin {
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let login_name = r.read_string()?.to_lowercase();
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

/// Port of `clientpackets/CharacterCreate` (`cSdddddddddddd`).
pub struct CharacterCreate {
    pub name: String,
    pub is_female: bool,
    pub class_id: i32,
    pub hair_style: i32,
    pub hair_color: i32,
    pub face: i32,
}

impl CharacterCreate {
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let name = r.read_string()?;
        r.read_i32()?; // race: the class's own is stored
        let is_female = r.read_i32()? != 0;
        let class_id = r.read_i32()?;
        for _ in 0..6 {
            r.read_i32()?; // int/str/con/men/dex/wit (ignored)
        }
        let hair_style = r.read_i32()? & 0xff;
        let hair_color = r.read_i32()? & 0xff;
        let face = r.read_i32()? & 0xff;
        Some(Self {
            name,
            is_female,
            class_id,
            hair_style,
            hair_color,
            face,
        })
    }
}

/// `clientpackets/CharacterDelete` / `CharacterRestore` — both carry a char
/// slot. `RequestUnEquipItem`'s single `int` field (a paperdoll index in
/// protocol 140) has the same shape, so it reuses this reader too.
pub fn read_char_slot(body_after_opcode: &[u8]) -> Option<i32> {
    PacketReader::new(body_after_opcode).read_i32()
}
