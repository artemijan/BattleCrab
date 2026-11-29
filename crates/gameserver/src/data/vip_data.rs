//! Port of `data/xml/VipData` — `data/Vip.xml`, the VIP tiers: the points a
//! tier needs, the points it loses when it expires, and its bonus skill.

use std::collections::BTreeMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::{info, warn};

pub const VIP_FILE: &str = "data/Vip.xml";

/// Java `VipInfo`.
#[derive(Debug, Default, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct VipTier {
    pub tier: i32,
    pub points_required: i64,
    pub points_depreciated: i64,
    /// The `bonus` skill, level 1; 0 for none (the xsd's default).
    pub skill_id: i32,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct VipData {
    tiers: BTreeMap<i32, VipTier>,
}

impl VipData {
    /// Java loads the file only with `VipEnabled`; nothing reads it
    /// otherwise.
    pub fn load_from(file_path: &str, enabled: bool) -> Self {
        let mut data = Self::default();
        if !enabled {
            return data;
        }
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{VIP_FILE}")) {
            data.parse(&content);
        }
        info!("VipData: Loaded {} vips.", data.tiers.len());
        data
    }

    fn parse(&mut self, content: &str) {
        let mut current: Option<VipTier> = None;
        for event in xml::events(content) {
            let (e, empty) = match &event {
                Event::Start(e) => (e, false),
                Event::Empty(e) => (e, true),
                Event::End(e) => {
                    if e.name().as_ref() == "vip"
                        && let Some(v) = current.take()
                    {
                        self.tiers.insert(v.tier, v);
                    }
                    continue;
                }
                _ => continue,
            };
            match e.name().as_ref() {
                "vip" => {
                    let tier = xml::attr_i32(e, "tier");
                    let required = xml::attr_i32(e, "points-required");
                    let lose = xml::attr_i32(e, "points-lose");
                    current = match (tier, required, lose) {
                        (Some(tier), Some(required), Some(lose)) => Some(VipTier {
                            tier,
                            points_required: i64::from(required),
                            points_depreciated: i64::from(lose),
                            skill_id: 0,
                        }),
                        _ => {
                            warn!("VipData: Missing attribute for vip {tier:?}, skipping");
                            None
                        }
                    };
                    if empty && let Some(v) = current.take() {
                        self.tiers.insert(v.tier, v);
                    }
                }
                "bonus" => {
                    if let Some(v) = current.as_mut() {
                        v.skill_id = xml::attr_i32(e, "skill").unwrap_or(0);
                    }
                }
                _ => {}
            }
        }
    }

    /// `getVipTiers().get(tier)`.
    pub fn get(&self, tier: i32) -> Option<&VipTier> {
        self.tiers.get(&tier)
    }

    /// `getVipTiers().size()`.
    pub fn len(&self) -> usize {
        self.tiers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tiers.is_empty()
    }

    /// `getSkillId(tier)`: 0 for a missing tier.
    pub fn skill_id(&self, tier: i32) -> i32 {
        self.get(tier).map_or(0, |v| v.skill_id)
    }
}
