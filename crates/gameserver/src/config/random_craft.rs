//! `RandomCraft.ini` (Java `RandomCraftConfig`): random craft
//! (`game_loop::character::random_craft`).

use commons::config::PropertiesParser;

pub const RANDOM_CRAFT_CONFIG_FILE: &str = "config/RandomCraft.ini";

#[derive(Debug, Clone)]
pub struct RandomCraftConfig {
    /// `RandomCraftEnabled` (True): the craft requests and the login's
    /// `ExCraftInfo` answer only with it.
    pub enabled: bool,
    /// `RandomCraftRefreshFee` (50,000 adena).
    pub refresh_fee: i32,
    /// `RandomCraftCreateFee` (300,000 adena).
    pub create_fee: i32,
    /// `DropRandomCraftMaterials` (True): off, the NPC data drops the
    /// materials (92908–92919) from every drop list.
    pub drop_materials: bool,
}

impl Default for RandomCraftConfig {
    /// Java's defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            refresh_fee: 50_000,
            create_fee: 300_000,
            drop_materials: true,
        }
    }
}

impl RandomCraftConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, RANDOM_CRAFT_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: p.get_bool("RandomCraftEnabled", d.enabled),
            refresh_fee: p.get_int("RandomCraftRefreshFee", d.refresh_fee),
            create_fee: p.get_int("RandomCraftCreateFee", d.create_fee),
            drop_materials: p.get_bool("DropRandomCraftMaterials", d.drop_materials),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let c = RandomCraftConfig::load_from(crate::data::DIST_GAME);
        assert!(c.enabled && c.drop_materials);
        assert_eq!((c.refresh_fee, c.create_fee), (50_000, 300_000));
    }
}
