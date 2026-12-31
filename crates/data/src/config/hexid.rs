use commons::config::PropertiesParser;
use commons::util::{generate_hex, hexid_from_string, hexid_to_string};

pub const HEXID_FILE: &str = "config/hexid.txt";

pub struct HexId {
    pub hex_id: Vec<u8>,
    pub server_id: i32,
    pub path: String,
}

impl HexId {
    #[must_use]
    pub fn load(request_id: i32) -> Self {
        Self::load_from("", request_id)
    }

    #[must_use]
    pub fn load_from(root: &str, request_id: i32) -> Self {
        let path = format!("{root}{HEXID_FILE}");
        if std::path::Path::new(&path).exists() {
            let p = PropertiesParser::load_rel(root, HEXID_FILE);
            if p.contains_key("ServerID")
                && p.contains_key("HexID")
                && let Some(hex_id) = hexid_from_string(&p.get_string("HexID", ""))
            {
                return Self {
                    hex_id,
                    server_id: p.get_int("ServerID", 1),
                    path,
                };
            }
        }
        Self {
            hex_id: generate_hex(16),
            server_id: request_id,
            path,
        }
    }

    pub fn save(&self, server_id: i32) {
        save_hexid(&self.path, &self.hex_id, server_id);
    }
}

pub fn save_hexid(path: &str, hex_id: &[u8], server_id: i32) {
    let content = format!(
        "#The HexId to Auth into LoginServer\nHexID={}\nServerID={}\n",
        hexid_to_string(hex_id),
        server_id
    );
    if let Err(e) = std::fs::write(path, content) {
        tracing::warn!("Failed to save {path}: {e}");
    }
}
