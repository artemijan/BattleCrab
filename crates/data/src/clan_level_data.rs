//! `exp` is the reputation it costs to leave `level`. `commonMembers` caps the
//! main pledge (type 0), `eliteMembers` every other type. A level past the
//! table answers 0.

use crate::xml;
use commons::number::ToNumber;
use quick_xml::events::Event;
use tracing::info;

pub const CLAN_LEVEL_FILE: &str = "data/ClanLevelData.xml";

const EXPECTED_CLAN_LEVEL_DATA: usize = 16;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ClanLevelData {
    exp: Vec<i32>,
    common_members: Vec<i32>,
    elite_members: Vec<i32>,
    max_level: i32,
}

impl ClanLevelData {
    #[must_use]
    pub fn load_from(file_path: &str) -> Self {
        let content = xml::read_required("ClanLevelData", file_path, CLAN_LEVEL_FILE);
        Self::parse_str(&content)
    }

    fn parse_str(content: &str) -> Self {
        let mut d = Self {
            exp: vec![0; EXPECTED_CLAN_LEVEL_DATA],
            common_members: vec![0; EXPECTED_CLAN_LEVEL_DATA],
            elite_members: vec![0; EXPECTED_CLAN_LEVEL_DATA],
            max_level: 0,
        };
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "clan" => {
                    let level = xml::attr_i32(&e, "level").unwrap_or(0);
                    let exp = xml::attr_i32(&e, "exp").unwrap_or(0);
                    let common = xml::attr_i32(&e, "commonMembers").unwrap_or(0);
                    let elite = xml::attr_i32(&e, "eliteMembers").unwrap_or(0);
                    if !(0..EXPECTED_CLAN_LEVEL_DATA.to_i32()).contains(&level) {
                        continue;
                    }
                    d.max_level = d.max_level.max(level);
                    let row = level.to_usize();
                    d.exp[row] = exp;
                    d.common_members[row] = common;
                    d.elite_members[row] = elite;
                }
                _ => {}
            }
        }
        info!(
            "ClanLevelData: Loaded {} clan level data.",
            EXPECTED_CLAN_LEVEL_DATA - 1
        );
        d
    }

    fn at(v: &[i32], level: i32) -> i32 {
        usize::try_from(level)
            .ok()
            .and_then(|l| v.get(l))
            .copied()
            .unwrap_or(0)
    }

    #[must_use]
    pub fn level_exp(&self, level: i32) -> i32 {
        Self::at(&self.exp, level)
    }

    #[must_use]
    pub fn common_member_limit(&self, level: i32) -> i32 {
        Self::at(&self.common_members, level)
    }

    #[must_use]
    pub fn elite_member_limit(&self, level: i32) -> i32 {
        Self::at(&self.elite_members, level)
    }

    #[must_use]
    pub fn member_limit(&self, level: i32, pledge_type: i32) -> usize {
        let limit = if pledge_type == 0 {
            self.common_member_limit(level)
        } else {
            self.elite_member_limit(level)
        };
        limit.to_usize()
    }

    #[must_use]
    pub fn max_level(&self) -> i32 {
        self.max_level
    }
}

#[cfg(test)]
mod tests {
    use super::ClanLevelData;

    #[test]
    fn the_main_pledge_and_the_others_have_their_own_caps() {
        let d = ClanLevelData::parse_str(
            r#"<list>
            <clan level="0" exp="100" commonMembers="10" eliteMembers="0" />
            <clan level="5" exp="900" commonMembers="40" eliteMembers="8" />
            <clan level="16" exp="1" commonMembers="99" eliteMembers="99" />
            </list>"#,
        );
        assert_eq!(d.max_level(), 5, "16 is past the table");
        assert_eq!((d.level_exp(0), d.level_exp(5)), (100, 900));
        assert_eq!(d.member_limit(5, 0), 40);
        assert_eq!(d.member_limit(5, 100), 8);
        for level in [-1, 16] {
            assert_eq!(d.level_exp(level), 0);
            assert_eq!(d.member_limit(level, 0), 0);
        }
    }
}
