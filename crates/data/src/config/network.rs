use commons::config::{IniSection, PropertiesParser};

#[derive(Debug, Clone)]
pub struct NetworkConfig {
    pub drop_packets: bool,
    pub drop_packet_threshold: usize,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            drop_packets: false,
            drop_packet_threshold: 250,
        }
    }
}

impl IniSection for NetworkConfig {
    const FILE: &'static str = "config/Network.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            drop_packets: p.get_bool("DropPackets", d.drop_packets),
            drop_packet_threshold: p.get_number("DropPacketThreshold", d.drop_packet_threshold),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parser(body: &str) -> PropertiesParser {
        PropertiesParser::from_content("Network.ini", body)
    }

    #[test]
    fn an_absent_file_mirrors_javas_code_defaults() {
        let cfg = NetworkConfig::from_parser(&parser(""));
        assert!(!cfg.drop_packets);
        assert_eq!(cfg.drop_packet_threshold, 250);
    }

    #[test]
    fn the_dist_values_are_read() {
        let cfg =
            NetworkConfig::from_parser(&parser("DropPackets = True\nDropPacketThreshold = 2500\n"));
        assert!(cfg.drop_packets);
        assert_eq!(cfg.drop_packet_threshold, 2500);
    }
}
