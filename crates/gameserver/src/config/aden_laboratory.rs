//! `AdenLaboratory.ini` (Java `AdenLaboratoryConfig`): the Aden laboratory
//! (`game_loop::character::aden_lab`).

use commons::config::PropertiesParser;

pub const ADEN_LABORATORY_CONFIG_FILE: &str = "config/AdenLaboratory.ini";

#[derive(Debug, Clone)]
pub struct AdenLaboratoryConfig {
    /// `AdenLabEnabled` (True): the data loads, the login restores, and the
    /// requests answer only with it.
    pub enabled: bool,
    /// `NormalItemFeeList`: `(item id, count)` by fee index, the malformed
    /// entries skipped without taking an index.
    pub normal_fee_items: Vec<(i32, i64)>,
    /// `NormalAdenaFeeAmount` (10,000,000).
    pub normal_adena_fee: i64,
    /// `SpecialResearchAdenaFeeAmount` (10,000,000).
    pub special_research_fee: i64,
    /// `SpecialConfirmAdenaFeeAmount` (200,000,000).
    pub special_confirm_fee: i64,
    /// `IncredibleItemFeeList`, as the normal list.
    pub incredible_fee_items: Vec<(i32, i64)>,
}

impl Default for AdenLaboratoryConfig {
    /// Java's defaults.
    fn default() -> Self {
        Self {
            enabled: true,
            normal_fee_items: parse_fees("101588,1;101567,1;101572,1"),
            normal_adena_fee: 10_000_000,
            special_research_fee: 10_000_000,
            special_confirm_fee: 200_000_000,
            incredible_fee_items: parse_fees("98039,1;98040,1;100602,1"),
        }
    }
}

/// `itemId,amount;…`, underscores allowed in the numbers.
fn parse_fees(list: &str) -> Vec<(i32, i64)> {
    list.split(';')
        .filter(|entry| !entry.is_empty())
        .filter_map(|entry| {
            let (id, amount) = entry.split_once(',')?;
            let id = id.trim().replace('_', "").parse::<i32>().ok()?;
            let amount = amount.trim().replace('_', "").parse::<i64>().ok()?;
            Some((id, amount))
        })
        .collect()
}

impl AdenLaboratoryConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(
            root,
            ADEN_LABORATORY_CONFIG_FILE,
        ))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: p.get_bool("AdenLabEnabled", d.enabled),
            normal_fee_items: parse_fees(
                &p.get_string("NormalItemFeeList", "101588,1;101567,1;101572,1"),
            ),
            normal_adena_fee: p.get_long("NormalAdenaFeeAmount", d.normal_adena_fee),
            special_research_fee: p
                .get_long("SpecialResearchAdenaFeeAmount", d.special_research_fee),
            special_confirm_fee: p.get_long("SpecialConfirmAdenaFeeAmount", d.special_confirm_fee),
            incredible_fee_items: parse_fees(
                &p.get_string("IncredibleItemFeeList", "98039,1;98040,1;100602,1"),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let c = AdenLaboratoryConfig::load_from(crate::data::DIST_GAME);
        assert!(c.enabled);
        assert_eq!(c.normal_fee_items, [(101588, 1), (101567, 1), (101572, 1)]);
        assert_eq!(
            c.incredible_fee_items,
            [(98039, 1), (98040, 1), (100602, 1)]
        );
        assert_eq!(
            (
                c.normal_adena_fee,
                c.special_research_fee,
                c.special_confirm_fee
            ),
            (10_000_000, 10_000_000, 200_000_000)
        );
    }

    #[test]
    fn a_malformed_fee_takes_no_index() {
        assert_eq!(parse_fees("1;2,x;3,4;;5_0,1_0"), [(3, 4), (50, 10)]);
    }
}
