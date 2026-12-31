//! `GeoEngine.ini` — port of the `GEOENGINE_CONFIG_FILE` block of `Config.java`.

use commons::config::PropertiesParser;

pub const GEOENGINE_CONFIG_FILE: &str = "config/GeoEngine.ini";

pub struct GeoEngineConfig {
    /// `PathFinding`: 0 = geodata checks disabled, 1 = path node files,
    /// 2 = cell pathfinding. The Rust port treats any non-zero value as
    /// "geodata movement checks on + cell pathfinding" (the geo-node file
    /// variant of mode 1 was never ported — Java's own default is 2).
    pub path_finding: i32,
    /// `GeoDataPath`: directory scanned for `{x}_{y}.l2j` region files.
    pub geodata_path: String,
    /// `GeoEditPath`: where `//geosave`/`//geosaveall` write edited regions
    /// (`Config.GEOEDIT_PATH`). Never read back — the server always loads from
    /// `geodata_path`, so a save is an export for the GM to move over.
    pub geoedit_path: String,
    /// `AvoidObstructedPathNodes` (default true): `canMoveToTarget` refuses a
    /// line through any cell not open on all four sides.
    pub avoid_obstructed_path_nodes: bool,
    /// The `PathFinding` tuning knobs (buffers, weights, postfilter),
    /// handed to the path worker.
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

/// The pathfinding tuning block of `GeoEngine.ini` (`Config.java` geoengine
/// section). Defaults match Java's.
#[derive(Debug, Clone)]
pub struct PathConfig {
    /// Buffer map sizes parsed from `PathFindBuffers` (counts dropped —
    /// see the `geo::path` module note), ascending.
    pub buffer_sizes: Vec<i32>,
    /// `LowWeight`: cost bias of a plain cardinal step.
    pub low_weight: f64,
    /// `MediumWeight`: step next to an obstacle.
    pub medium_weight: f64,
    /// `HighWeight`: step onto a constrained cell (missing exits / z jump).
    pub high_weight: f64,
    /// `AdvancedDiagonalStrategy`: expand diagonal neighbours too.
    pub advanced_diagonal_strategy: bool,
    /// `DiagonalWeight`: cost bias of a diagonal step.
    pub diagonal_weight: f64,
    /// `MaxPostfilterPasses`: 0 disables the LOS postfilter.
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
            // `GeoEngineConfig` reads the weights as `float`s.
            diagonal_weight: f64::from(0.707f32),
            max_postfilter_passes: 3,
        }
    }
}

/// Parse the `PathFindBuffers` value ("100x6;128x6;…") into the map sizes,
/// in file order: Java's `alloc` takes the first size that fits, so a
/// misordered list picks a larger buffer than needed there too.
///
/// A malformed entry (not exactly `size x count` after Java's `split`, or a
/// number `Integer.parseInt` refuses) makes Java's `PathFinding` constructor
/// throw `Error("CellPathFinding: load aborted")`, and every path search
/// after it fails; the port logs it and keeps no buffer, so every search
/// finds no path.
pub fn parse_buffer_sizes(spec: &str) -> Vec<i32> {
    /// Java `String.split` with no limit: trailing empty pieces are dropped.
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
