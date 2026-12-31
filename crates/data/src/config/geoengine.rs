use commons::config::PropertiesParser;

pub const GEOENGINE_CONFIG_FILE: &str = "config/GeoEngine.ini";

pub struct GeoEngineConfig {
    /// 0 disables geodata checks; any other value means geodata movement checks
    /// plus cell pathfinding.
    pub path_finding: i32,
    pub geodata_path: String,
    /// Never read back: the server always loads from `geodata_path`, so a save
    /// is an export.
    pub geoedit_path: String,
    pub avoid_obstructed_path_nodes: bool,
    pub path: PathConfig,
}

impl GeoEngineConfig {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, GEOENGINE_CONFIG_FILE);
        Self {
            path_finding: p.get_int("PathFinding", 0),
            geodata_path: super::datapack_path(
                root,
                &p.get_string("GeoDataPath", "./data/geodata/"),
            ),
            geoedit_path: super::datapack_path(root, &p.get_string("GeoEditPath", "saves")),
            avoid_obstructed_path_nodes: p.get_bool("AvoidObstructedPathNodes", true),
            path: PathConfig {
                buffer_sizes: parse_buffer_sizes(&p.get_string(
                    "PathFindBuffers",
                    "100x6;128x6;192x6;256x4;320x4;384x4;500x2",
                )),
                low_weight: f64::from(p.get_float("LowWeight", 0.5)),
                medium_weight: f64::from(p.get_float("MediumWeight", 2.0)),
                high_weight: f64::from(p.get_float("HighWeight", 3.0)),
                advanced_diagonal_strategy: p.get_bool("AdvancedDiagonalStrategy", true),
                diagonal_weight: f64::from(p.get_float("DiagonalWeight", 0.707)),
                max_postfilter_passes: p.get_int("MaxPostfilterPasses", 3),
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct PathConfig {
    pub buffer_sizes: Vec<i32>,
    pub low_weight: f64,
    pub medium_weight: f64,
    pub high_weight: f64,
    pub advanced_diagonal_strategy: bool,
    pub diagonal_weight: f64,
    pub max_postfilter_passes: i32,
}

impl Default for PathConfig {
    fn default() -> Self {
        Self {
            buffer_sizes: parse_buffer_sizes("100x6;128x6;192x6;256x4;320x4;384x4;500x2"),
            low_weight: 0.5,
            medium_weight: 2.0,
            high_weight: 3.0,
            advanced_diagonal_strategy: true,
            diagonal_weight: f64::from(0.707f32),
            max_postfilter_passes: 3,
        }
    }
}

/// The first size that fits is used, so file order matters. A malformed entry
/// leaves no buffer, so every path search finds no path.
pub fn parse_buffer_sizes(spec: &str) -> Vec<i32> {
    fn java_split(s: &str, sep: char) -> Vec<&str> {
        let mut parts: Vec<&str> = s.split(sep).collect();
        while parts.len() > 1 && parts.last() == Some(&"") {
            parts.pop();
        }
        if parts == [""] && !s.is_empty() {
            parts.clear();
        }
        parts
    }
    let mut sizes = Vec::new();
    for buffer in java_split(spec, ';') {
        let args = java_split(buffer, 'x');
        let parsed = match args.as_slice() {
            [size, count] => size.parse::<i32>().ok().zip(count.parse::<i32>().ok()),
            _ => None,
        };
        let Some((size, _count)) = parsed else {
            tracing::warn!(
                "CellPathFinding: Problem during buffer init: Invalid buffer definition: {buffer}"
            );
            return Vec::new();
        };
        sizes.push(size);
    }
    sizes
}
