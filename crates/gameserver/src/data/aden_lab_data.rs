//! Port of `data/xml/AdenLaboratoryData`: `data/AdenLaboratoryData.xml`'s
//! bosses, each a run of pages ("slots") of three game types. Loads only
//! with `AdenLabEnabled`.
//!
//! A page holds options (numbered from 1 in file order), each a list of
//! stages by level; a stage carries its chance, its combat power and its
//! skills (the page's primary skill, and for the special and incredible
//! pages its secondary one).
//!
//! Java quirks kept:
//! - A page missing its index, a normal page missing its card count, or any
//!   page missing its success rate ends the whole file's parse.
//! - A normal page reads no combat power and no secondary skill.
//! - The normal skills "up to" a page accumulate every normal page's skills
//!   in page order, the special and incredible pages skipped.
//!
//! The bosses, pages, options and stage levels iterate in ascending order,
//! where Java's byte-keyed hash maps happen to for the shipped data.

use std::collections::BTreeMap;

use quick_xml::events::{BytesStart, Event};
use tracing::{info, warn};

use crate::data::xml;

pub const ADEN_LAB_FILE: &str = "data/AdenLaboratoryData.xml";

/// `AdenLabGameType`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum AdenLabGameType {
    Normal,
    Special,
    Incredible,
}

/// `AdenLabStageHolder`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AdenLabStage {
    pub level: i32,
    pub chance: f32,
    pub combat_power: i32,
    /// `(skill id, level)`: the primary one, then the secondary one.
    pub skills: Vec<(i32, i32)>,
}

/// `AdenLabHolder`: one page of a boss.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AdenLabPage {
    pub boss_id: i32,
    pub page_index: i32,
    pub game_type: AdenLabGameType,
    pub card_count: i32,
    pub success_rate: f32,
    /// Option index → stage level → the stages of that level.
    pub options: BTreeMap<i32, BTreeMap<i32, Vec<AdenLabStage>>>,
}

impl AdenLabPage {
    /// `getStageHolderListByLevel`.
    pub fn stages(&self, option_index: i32, level: i32) -> &[AdenLabStage] {
        self.options
            .get(&option_index)
            .and_then(|levels| levels.get(&level))
            .map_or(&[], Vec::as_slice)
    }

    /// One option's stages, by level.
    pub fn option_stages(&self, option_index: i32) -> impl Iterator<Item = &AdenLabStage> {
        self.options
            .get(&option_index)
            .into_iter()
            .flat_map(|levels| levels.values().flatten())
    }
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct AdenLabData {
    /// Boss → page index → page.
    pages: BTreeMap<i32, BTreeMap<i32, AdenLabPage>>,
    /// `_normalStageSkillsUntilSpecificPageSnapshot`: boss → normal page →
    /// every normal skill up to it.
    normal_skills: BTreeMap<i32, BTreeMap<i32, Vec<(i32, i32)>>>,
    /// `_specialStagesAndCombatPower`: boss → special page → combat power.
    special_pages: BTreeMap<i32, BTreeMap<i32, i32>>,
    /// `_transcendentStagesAndCombatPower`: boss → incredible page → stage
    /// level → combat power.
    transcendent_pages: BTreeMap<i32, BTreeMap<i32, BTreeMap<i32, i32>>>,
}

/// One `page` element as read.
struct Pending {
    page: AdenLabPage,
    primary_skill: i32,
    secondary_skill: i32,
    option_index: i32,
}

impl AdenLabData {
    pub fn load_from(file_path: &str, enabled: bool) -> Self {
        let mut data = Self::default();
        if !enabled {
            return data;
        }
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{ADEN_LAB_FILE}")) {
            data.parse(&content);
        }
        data.cache_normal_skills();
        let stages: usize = data
            .normal_skills
            .values()
            .filter_map(|pages| pages.keys().max())
            .map(|&max| max as usize)
            .sum::<usize>()
            .saturating_sub(1)
            + data
                .special_pages
                .values()
                .map(BTreeMap::len)
                .sum::<usize>();
        info!(
            "AdenLaboratoryData: Loaded {} bosses and {stages} stages.",
            data.normal_skills.len()
        );
        data
    }

    fn parse(&mut self, content: &str) {
        let mut path: Vec<String> = Vec::new();
        let mut boss_id = -1;
        let mut game_type = AdenLabGameType::Normal;
        let mut current: Option<Pending> = None;
        for event in xml::events(content) {
            let (e, empty) = match &event {
                Event::Start(e) => (e, false),
                Event::Empty(e) => (e, true),
                Event::End(e) => {
                    path.pop();
                    if e.name().as_ref() == "page"
                        && let Some(p) = current.take()
                    {
                        self.finish(p.page);
                    }
                    continue;
                }
                _ => continue,
            };
            let name = e.name().as_ref().to_string();
            let parents: Vec<&str> = path.iter().map(String::as_str).collect();
            match (name.as_str(), parents.as_slice()) {
                ("boss", ["list"]) => boss_id = xml::attr_i32(e, "index").unwrap_or(-1),
                ("game", ["list", "boss"]) => {
                    game_type = match xml::attr_str(e, "type").as_deref() {
                        Some("SPECIAL") => AdenLabGameType::Special,
                        Some("INCREDIBLE") => AdenLabGameType::Incredible,
                        _ => AdenLabGameType::Normal,
                    };
                }
                ("page", ["list", "boss", "game"]) => {
                    let Some(page) = self.read_page(e, boss_id, game_type) else {
                        return;
                    };
                    current = Some(Pending {
                        page,
                        primary_skill: xml::attr_i32(e, "primarySkillId").unwrap_or(-1),
                        secondary_skill: xml::attr_i32(e, "secondarySkillId").unwrap_or(-1),
                        option_index: 0,
                    });
                    if empty && let Some(p) = current.take() {
                        self.finish(p.page);
                    }
                }
                ("options", ["list", "boss", "game", "page"]) => {
                    if let Some(p) = current.as_mut() {
                        p.option_index += 1;
                    }
                }
                ("stage", ["list", "boss", "game", "page", "options"]) => {
                    if let Some(p) = current.as_mut() {
                        self.stage(e, p);
                    }
                }
                _ => {}
            }
            if !empty {
                path.push(name);
            }
        }
    }

    /// `handlePageIndex`, `handleCardCount` and `handleSuccessRate`; `None`
    /// ends the parse.
    fn read_page(
        &mut self,
        e: &BytesStart,
        boss_id: i32,
        game_type: AdenLabGameType,
    ) -> Option<AdenLabPage> {
        let Some(page_index) = xml::attr_i32(e, "index").filter(|&i| i != -1) else {
            warn!("Missing or incorrectly set `pageIndex` attribute in the `page` element.");
            return None;
        };
        match game_type {
            AdenLabGameType::Special => {
                self.special_pages
                    .entry(boss_id)
                    .or_default()
                    .entry(page_index)
                    .or_insert(0);
            }
            AdenLabGameType::Incredible => {
                self.transcendent_pages
                    .entry(boss_id)
                    .or_default()
                    .entry(page_index)
                    .or_default();
            }
            AdenLabGameType::Normal => {}
        }
        let card_count = xml::attr_i32(e, "cardCount").unwrap_or(-1);
        if game_type == AdenLabGameType::Normal && card_count == -1 {
            warn!("Missing `cardCount` value for page index {page_index}.");
            return None;
        }
        let Some(success_rate) = xml::attr_f64(e, "successRate").map(|r| r as f32) else {
            warn!("Missing or incorrectly set `successRate` for page index {page_index}.");
            return None;
        };
        Some(AdenLabPage {
            boss_id,
            page_index: page_index.max(0),
            game_type,
            card_count: card_count.max(0),
            success_rate: success_rate.max(0.0),
            options: BTreeMap::new(),
        })
    }

    fn stage(&mut self, e: &BytesStart, p: &mut Pending) {
        let level = xml::attr_i32(e, "level").unwrap_or(-1);
        let mut stage = AdenLabStage {
            level,
            chance: xml::attr_f64(e, "chance").map_or(-1.0, |c| c as f32),
            combat_power: 0,
            skills: Vec::new(),
        };
        if let Some(skill_level) = xml::attr_i32(e, "primarySkillLevel") {
            stage.skills.push((p.primary_skill, skill_level));
        }
        let page = &p.page;
        if page.game_type != AdenLabGameType::Normal {
            let combat_power = xml::attr_i32(e, "combatPower").unwrap_or(0);
            if combat_power > 0 {
                stage.combat_power = combat_power;
                match page.game_type {
                    AdenLabGameType::Special => {
                        self.special_pages
                            .entry(page.boss_id)
                            .or_default()
                            .insert(page.page_index, combat_power);
                    }
                    AdenLabGameType::Incredible => {
                        self.transcendent_pages
                            .entry(page.boss_id)
                            .or_default()
                            .entry(page.page_index)
                            .or_default()
                            .insert(level, combat_power);
                    }
                    AdenLabGameType::Normal => {}
                }
            }
            if let Some(skill_level) = xml::attr_i32(e, "secondarySkillLevel") {
                stage.skills.push((p.secondary_skill, skill_level));
            }
        }
        p.page
            .options
            .entry(p.option_index)
            .or_default()
            .entry(level)
            .or_default()
            .push(stage);
    }

    fn finish(&mut self, page: AdenLabPage) {
        self.pages
            .entry(page.boss_id)
            .or_default()
            .insert(page.page_index, page);
    }

    /// `initializeNormalSkillsCache`. Java builds it from its skill lookup
    /// table, which holds a boss only once one of its stages has a skill.
    fn cache_normal_skills(&mut self) {
        for (&boss_id, pages) in &self.pages {
            if !pages
                .values()
                .flat_map(|p| p.options.values())
                .flat_map(|levels| levels.values().flatten())
                .any(|s| !s.skills.is_empty())
            {
                continue;
            }
            let mut accumulated = Vec::new();
            let mut cache = BTreeMap::new();
            for (&page_index, page) in pages {
                if self.is_special_page(boss_id, page_index)
                    || self.is_transcendent_page(boss_id, page_index)
                {
                    continue;
                }
                let skills: Vec<(i32, i32)> = page
                    .options
                    .values()
                    .flat_map(|levels| levels.values().flatten())
                    .flat_map(|s| s.skills.iter().copied())
                    .collect();
                if skills.is_empty() {
                    continue;
                }
                accumulated.extend(skills);
                cache.insert(page_index, accumulated.clone());
            }
            self.normal_skills.insert(boss_id, cache);
        }
    }

    /// The bosses, by id.
    pub fn bosses(&self) -> impl Iterator<Item = (i32, &BTreeMap<i32, AdenLabPage>)> {
        self.pages.iter().map(|(&id, pages)| (id, pages))
    }

    /// `getAdenLabData(bossId) != null`.
    pub fn has_boss(&self, boss_id: i32) -> bool {
        self.pages.contains_key(&boss_id)
    }

    /// `getAdenLabDataByPageIndex`.
    pub fn page(&self, boss_id: i32, page_index: i32) -> Option<&AdenLabPage> {
        self.pages.get(&boss_id)?.get(&page_index)
    }

    /// `getNormalStageSkillsUpToPage`: the snapshot of the highest normal
    /// page up to `page_index`.
    pub fn normal_skills_up_to(&self, boss_id: i32, page_index: i32) -> &[(i32, i32)] {
        self.normal_skills
            .get(&boss_id)
            .and_then(|cache| cache.range(..=page_index).next_back())
            .map_or(&[], |(_, skills)| skills.as_slice())
    }

    /// `getSpecialStageIndicesByBossId`.
    pub fn special_pages(&self, boss_id: i32) -> impl Iterator<Item = i32> + '_ {
        self.special_pages
            .get(&boss_id)
            .into_iter()
            .flat_map(|pages| pages.keys().copied())
    }

    fn is_special_page(&self, boss_id: i32, page_index: i32) -> bool {
        self.special_pages
            .get(&boss_id)
            .is_some_and(|pages| pages.contains_key(&page_index))
    }

    /// `getTranscendentStageIndicesByBossId`.
    pub fn transcendent_pages(&self, boss_id: i32) -> impl Iterator<Item = i32> + '_ {
        self.transcendent_pages
            .get(&boss_id)
            .into_iter()
            .flat_map(|pages| pages.keys().copied())
    }

    fn is_transcendent_page(&self, boss_id: i32, page_index: i32) -> bool {
        self.transcendent_pages
            .get(&boss_id)
            .is_some_and(|pages| pages.contains_key(&page_index))
    }

    /// `getTranscendentCombatPower`.
    pub fn transcendent_combat_power(&self, boss_id: i32, page_index: i32, level: i32) -> i32 {
        self.transcendent_pages
            .get(&boss_id)
            .and_then(|pages| pages.get(&page_index))
            .and_then(|levels| levels.get(&level))
            .copied()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_lab_loads() {
        let data = AdenLabData::load_from(crate::data::DIST_GAME, true);
        assert!(data.has_boss(1));
        let first = data.page(1, 1).unwrap();
        assert_eq!(first.game_type, AdenLabGameType::Normal);
        assert_eq!((first.card_count, first.success_rate), (3, 0.3));
        assert_eq!(first.stages(1, 1)[0].skills, [(85701, 1)]);
        assert_eq!(data.special_pages(1).collect::<Vec<_>>(), [5, 10, 16, 21]);
        assert_eq!(data.transcendent_pages(1).collect::<Vec<_>>(), [25]);
        assert_eq!(data.transcendent_combat_power(1, 25, 3), 100);
        let special = data.page(1, 21).unwrap();
        assert_eq!(special.options.len(), 2);
        assert_eq!(special.stages(1, 1)[0].skills, [(85724, 1), (85725, 1)]);
        assert_eq!(special.stages(1, 1)[0].combat_power, 10);
        assert_eq!(special.option_stages(1).count(), 50);
        // Pages 1 to 4 normal; 5 special.
        assert_eq!(
            data.normal_skills_up_to(1, 5),
            [(85701, 1), (85702, 1), (85703, 1), (85704, 1)]
        );
        assert_eq!(data.normal_skills_up_to(1, 1), [(85701, 1)]);
        assert!(data.normal_skills_up_to(1, 0).is_empty());
        assert_eq!(data.normal_skills_up_to(1, 25).len(), 20);
        // Off: nothing.
        assert!(!AdenLabData::load_from(crate::data::DIST_GAME, false).has_boss(1));
    }
}
