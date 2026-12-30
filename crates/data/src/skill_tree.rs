//! Port of `data/xml/SkillTreeData` — the skill trees under
//! `data/stats/players/skillTrees/**`, driving character creation
//! (`initNewChar`), `RequestAcquireSkill`'s `CLASS` learn path, and
//! `Player.rewardSkills` / `checkPlayerSkills` on level and class change.
//!
//! Salvation's loader walks the whole directory and files every
//! `<skillTree>` by its `type` attribute, not by file name; this port does the
//! same. The `classSkillTree` entries live in the tier directories
//! (`StartingClass/`, `1stClass/` … `4rthClass/`, `Ertheia/`) and
//! `BalthusKnightSkillTree.xml`, each `<skillTree>` carrying its `classId` and
//! (for non-base classes) a `parentClassId`. Java's `getCompleteClassSkillTree`
//! walks that parent chain and unions in the class-agnostic `Commons.xml` tree,
//! so a Warlord (3 → Warrior 1 → Human Fighter 0) reaches its own skills *and*
//! every ancestor's plus the common ones. [`SkillTreeData::complete_entries`]
//! reproduces that union; all the per-class queries below run through it.
//!
//! Every tree type Salvation reads is loaded — transfer, collect, race,
//! revelation, sub-class, ability, alchemy, dual-class and awakening-save
//! included — together with every `SkillLearn` attribute and child. Most of
//! those have no consumer in this port yet (S8: awakening, dual class, ability
//! points). The pledge and sub-pledge trees are read by
//! [`crate::pledge_skill_tree`].
//!
//! `autoGet` is the attribute and nothing else, as in Java's `SkillLearn`: the
//! Interlude port also treated every `getLevel <= 1`, `skillLevel == 1` entry
//! as auto-granted, which on this dist would hand Orc Mystics Chill Flame.

use rustc_hash::{FxHashMap, FxHashSet};

use crate::xml;
use crate::xml::{attr_i32, attr_i64, attr_str};
use quick_xml::events::Event;
use tracing::{info, warn};

pub const SKILL_TREES_DIR: &str = "data/stats/players/skillTrees";
/// The deepest `parentClassId` chain the complete-tree walk follows: a
/// fourth-class (awakened) id → 3rd → 2nd → 1st → starting class is five, and
/// the bound only exists to stop a malformed cycle.
const MAX_CLASS_DEPTH: usize = 8;

/// Java `CommonSkill.EXPERTISE` (239): the one skill `checkPlayerSkills`
/// verifies with no level grace — its level *is* the wearable grade, so it may
/// not outrank the character even by the usual 9 levels.
const EXPERTISE_SKILL_ID: i32 = 239;

/// Java `CommonSkill.DIVINE_INSPIRATION` (1405): an item-gated class skill the
/// auto-learn path withholds unless `AutoLearnDivineInspiration` is set, and
/// the one skill `DivineInspirationSpBookNeeded` can waive the book for.
pub const DIVINE_INSPIRATION_SKILL_ID: i32 = 1405;

/// Java `AcquireSkillType`, by its wire id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcquireSkillType {
    Class,
    Dummy,
    Pledge,
    Subpledge,
    Transform,
    Transfer,
    Subclass,
    Collect,
    Fishing,
    Revelation,
    RevelationDualclass,
    Dualclass,
    Alchemy,
}

impl AcquireSkillType {
    /// `getAcquireSkillType(id)`; `None` where Java answers null.
    pub fn from_id(id: i32) -> Option<Self> {
        Some(match id {
            0 => Self::Class,
            1 => Self::Dummy,
            2 => Self::Pledge,
            3 => Self::Subpledge,
            4 => Self::Transform,
            5 => Self::Transfer,
            6 => Self::Subclass,
            7 => Self::Collect,
            10 => Self::Fishing,
            11 => Self::Revelation,
            12 => Self::RevelationDualclass,
            13 => Self::Dualclass,
            140 => Self::Alchemy,
            _ => return None,
        })
    }

    pub fn id(self) -> i32 {
        match self {
            Self::Class => 0,
            Self::Dummy => 1,
            Self::Pledge => 2,
            Self::Subpledge => 3,
            Self::Transform => 4,
            Self::Transfer => 5,
            Self::Subclass => 6,
            Self::Collect => 7,
            Self::Fishing => 10,
            Self::Revelation => 11,
            Self::RevelationDualclass => 12,
            Self::Dualclass => 13,
            Self::Alchemy => 140,
        }
    }
}

/// `oldSkill == null ? level == 1 : oldSkill.level == level - 1`.
fn next_level_of(known: &FxHashMap<i32, i32>, s: &SkillLearn) -> bool {
    match known.get(&s.skill_id) {
        Some(&old) => old == s.skill_level - 1,
        None => s.skill_level == 1,
    }
}

/// `skill.getRaces().isEmpty() || skill.getRaces().contains(race)`.
fn race_allowed(s: &SkillLearn, race: i32) -> bool {
    s.races.is_empty() || s.races.iter().any(|r| r.ordinal() == race)
}

fn find_learn(tree: &[SkillLearn], id: i32, level: i32) -> Option<&SkillLearn> {
    tree.iter()
        .find(|s| s.skill_id == id && s.skill_level == level)
}

/// What `getAvailableSkills` / `getNextAvailableSkills` read off the player.
pub struct Learner<'a> {
    pub class_id: i32,
    pub level: i32,
    /// `player.getSkills()`: id → level.
    pub known: &'a FxHashMap<i32, i32>,
    /// `isInCategory(SIXTH_CLASS_GROUP) && (race != ERTHEIA ||
    /// isDualClassActive())`.
    pub awakened: bool,
}

impl Learner<'_> {
    /// `oldSkill.getLevel() == skillLevel - 1`, or `skillLevel == 1` for an
    /// unknown skill.
    fn is_next_level(&self, s: &SkillLearn) -> bool {
        next_level_of(self.known, s)
    }
}

/// The private `getAvailableSkills` switches (`includeByFs`,
/// `includeAutoGet`, `includeRequiredItems`), plus Divine Inspiration's
/// `!AUTO_LEARN_DIVINE_INSPIRATION && includeAutoGet && !isGM`.
#[derive(Clone, Copy)]
struct AvailableFlags {
    include_by_fs: bool,
    include_auto_get: bool,
    include_required_items: bool,
    skip_divine_inspiration: bool,
}

/// A skill a character knows: `(skill_id, skill_level)`.
pub type Skill = (i32, i32);

/// One `<skill>` entry from a skill tree (Java `SkillLearn`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SkillLearn {
    pub skill_id: i32,
    pub skill_level: i32,
    pub name: String,
    /// Minimum character level to learn this entry (`getLevel` attribute).
    pub get_level: i32,
    /// SP cost (0 for autoGet skills, which are granted free at creation).
    pub level_up_sp: i64,
    pub auto_get: bool,
    /// The `<item id count/>` children — books learning this entry consumes
    /// (Java `SkillLearn.getRequiredItems`, an `ItemHolder` list). The
    /// `AutoLearnSkills` path skips entries with any, unless
    /// `AutoLearnSkillsWithoutItems`; the manual `RequestAcquireSkill` path
    /// lists them in `AcquireSkillList` and verifies + consumes them.
    pub required_items: Vec<(i32, i64)>,
    /// `getDualClassLevel` (Java `_getDualClassLevel`).
    pub get_dual_class_level: i32,
    /// `residenceSkill`, `learnedByNpc`, `learnedByFS`.
    pub residence_skill: bool,
    pub learned_by_npc: bool,
    pub learned_by_fs: bool,
    /// The ability-tree layout: `treeId`, `row`, `column` (Java reads the
    /// column from the `row` attribute too — upstream's typo, kept) and
    /// `pointsRequired`.
    pub tree_id: i32,
    pub row: i32,
    pub column: i32,
    pub points_required: i32,
    /// `<preRequisiteSkill id lvl/>` children (Java `getPreReqSkills`).
    pub pre_req_skills: Vec<(i32, i32)>,
    /// `<race>` children (Java `getRaces`).
    pub races: Vec<crate::enums::Race>,
    /// `<residenceId>` children (Java `getResidenceIds`).
    pub residence_ids: Vec<i32>,
    /// `<socialClass>` (Java `getSocialClass`), as the enum constant's name.
    pub social_class: Option<String>,
    /// `<removeSkill id onlyReplaceByLearn/>` children: the id, and whether it
    /// stays out of Java's `_removeSkillCache`.
    pub remove_skills: Vec<(i32, bool)>,
}

impl SkillLearn {
    /// Whether learning this entry costs a book (Java
    /// `!getRequiredItems().isEmpty()`).
    pub fn requires_item(&self) -> bool {
        !self.required_items.is_empty()
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SkillTreeData {
    /// Every `<skill>` entry per class id, in document order (Java
    /// `_classSkillTrees`). Holds only the class's *own* tier entries — the
    /// parent chain and common tree are merged on lookup by [`complete_entries`].
    trees: FxHashMap<i32, Vec<SkillLearn>>,
    /// `classId → parentClassId` from each `<skillTree parentClassId=…>` (Java
    /// `_parentClassMap`), walked by [`complete_entries`].
    parents: FxHashMap<i32, i32>,
    /// The class-agnostic tree unioned into every class (Java `_commonSkillTree`,
    /// from `Commons.xml`): Lucky, the Expertise grades, weapon masteries, …
    common: Vec<SkillLearn>,
    /// The hero skill tree (Java `getHeroSkillTree`) — a flat `(id, level)`
    /// list from `heroSkillTree.xml`, granted/removed by `//sethero`.
    hero_skills: Vec<Skill>,
    /// The noble skill tree (Java `getNobleSkillTree`) — 8 skills from
    /// `nobleSkillTree.xml` (Noblesse Blessing, the three Noblesse songs,
    /// Build Advanced Headquarters, …), granted/removed with nobless status.
    noble_skills: Vec<Skill>,
    /// `gameMasterSkillTree.xml` / `gameMasterAuraSkillTree.xml` — the GM
    /// convenience kits (Super Haste, the Master's Blessing buffs, and their
    /// party-wide aura twins), handed out at enter-world under
    /// `GMGiveSpecialSkills` / `GMGiveSpecialAuraSkills`.
    ///
    /// Flat lists like the hero/noble trees: Java's `addSkills` ignores every
    /// learn condition and grants outright.
    gm_skills: Vec<Skill>,
    gm_aura_skills: Vec<Skill>,
    /// `(skill_id, skill_level, races)` from `fishingSkillTree.xml` and
    /// `transformSkillTree.xml` — the input to Java's `_skillsByRaceHashCodes`
    /// (entries that name races) and the race-less part of
    /// `_allSkillsHashCodes`. Read by [`Self::is_skill_allowed`] and nothing
    /// else: this port teaches neither tree.
    check_only_entries: Vec<(i32, i32, Vec<crate::enums::Race>)>,
    /// `fishingSkillTree` and `transformSkillTree` as learnable entries (Java
    /// `_fishingSkillTree`, `_transformSkillTree`).
    fishing: Vec<SkillLearn>,
    transform: Vec<SkillLearn>,
    /// `transferSkillTree` per `classId` (Java `_transferSkillTrees`).
    transfer: FxHashMap<i32, Vec<SkillLearn>>,
    /// `raceSkillTree` per race ordinal (Java `_raceSkillTree`).
    race_trees: FxHashMap<i32, Vec<SkillLearn>>,
    /// `revelationSkillTree` per `subType` (`BASECLASS`/`DUALCLASS`).
    revelation: FxHashMap<String, Vec<SkillLearn>>,
    /// The flat trees: `collectSkillTree`, `subClassSkillTree`,
    /// `abilitySkillTree`, `alchemySkillTree`, `dualClassSkillTree`.
    collect: Vec<SkillLearn>,
    sub_class: Vec<SkillLearn>,
    ability: Vec<SkillLearn>,
    alchemy: Vec<SkillLearn>,
    dual_class: Vec<SkillLearn>,
    /// `awakeningSaveSkillTree`: class → skill ids kept through awakening
    /// (Java `_awakeningSaveSkillTree`).
    awakening_save: FxHashMap<i32, FxHashSet<i32>>,
    /// Java `_removeSkillCache`: class → `<removeSkill>` ids not marked
    /// `onlyReplaceByLearn`.
    remove_skill_cache: FxHashMap<i32, FxHashSet<i32>>,
}

impl SkillTreeData {
    pub fn load() -> Self {
        Self::load_from("")
    }
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::empty();
        // Java's `playerClass` local is not reset by a `<skillTree>` without a
        // `classId`, so the class-keyed caches of such a block land on the
        // previous block's class. Kept: it is where Java files them.
        let mut player_class: Option<i32> = None;
        for path in xml::xml_files_under(format!("{file_path}{SKILL_TREES_DIR}")) {
            for block in parse_file(&path) {
                if let Some(cid) = block.class_id {
                    player_class = Some(cid);
                }
                let cid = block.class_id.unwrap_or(-1);
                if let Some(parent) = block.parent_class_id
                    && cid > -1
                    && parent > -1
                    && parent != cid
                {
                    data.parents.entry(cid).or_insert(parent);
                }
                if let Some(pc) = player_class {
                    for learn in &block.skills {
                        for &(id, only_replace) in &learn.remove_skills {
                            if !only_replace {
                                data.remove_skill_cache.entry(pc).or_default().insert(id);
                            }
                        }
                    }
                }
                data.file_block(block, cid, player_class);
            }
        }
        let total: usize = data.trees.values().map(|v| v.len()).sum();
        info!(
            "SkillTreeData: Loaded skill trees for {} classes ({total} skill levels), {} common + {} hero skills.",
            data.trees.len(),
            data.common.len(),
            data.hero_skills.len()
        );
        info!(
            "SkillTreeData: Loaded {} noble, {} transfer, {} race, {} revelation, {} collect, {} sub-class, {} ability, {} alchemy, {} dual-class skills.",
            data.noble_skills.len(),
            data.transfer.values().map(Vec::len).sum::<usize>(),
            data.race_trees.values().map(Vec::len).sum::<usize>(),
            data.revelation.values().map(Vec::len).sum::<usize>(),
            data.collect.len(),
            data.sub_class.len(),
            data.ability.len(),
            data.alchemy.len(),
            data.dual_class.len()
        );
        data
    }

    /// Java `parseDocument`'s `switch (type)` and the per-block puts after it.
    fn file_block(&mut self, block: TreeBlock, cid: i32, player_class: Option<i32>) {
        let flat = |skills: &[SkillLearn]| -> Vec<Skill> {
            skills.iter().map(|l| (l.skill_id, l.skill_level)).collect()
        };
        match block.kind.as_str() {
            "classSkillTree" if cid != -1 => {
                self.trees.entry(cid).or_default().extend(block.skills);
            }
            "classSkillTree" => self.common.extend(block.skills),
            "transferSkillTree" => {
                if let Some(pc) = player_class {
                    self.transfer.insert(pc, block.skills);
                }
            }
            "collectSkillTree" => self.collect.extend(block.skills),
            "raceSkillTree" => {
                if let Some(race) = block.race {
                    self.race_trees
                        .entry(race.ordinal())
                        .or_default()
                        .extend(block.skills);
                }
            }
            "revelationSkillTree" => {
                if let Some(sub_type) = block.sub_type {
                    self.revelation
                        .entry(sub_type)
                        .or_default()
                        .extend(block.skills);
                }
            }
            "fishingSkillTree" | "transformSkillTree" => {
                self.check_only_entries.extend(
                    block
                        .skills
                        .iter()
                        .map(|l| (l.skill_id, l.skill_level, l.races.clone())),
                );
                if block.kind == "fishingSkillTree" {
                    self.fishing.extend(block.skills);
                } else {
                    self.transform.extend(block.skills);
                }
            }
            // Read by `PledgeSkillTreeData`, which keeps its own narrower view.
            "pledgeSkillTree" | "subPledgeSkillTree" => {}
            "subClassSkillTree" => self.sub_class.extend(block.skills),
            "nobleSkillTree" => self.noble_skills.extend(flat(&block.skills)),
            "abilitySkillTree" => self.ability.extend(block.skills),
            "alchemySkillTree" => self.alchemy.extend(block.skills),
            "heroSkillTree" => self.hero_skills.extend(flat(&block.skills)),
            "gameMasterSkillTree" => self.gm_skills.extend(flat(&block.skills)),
            "gameMasterAuraSkillTree" => self.gm_aura_skills.extend(flat(&block.skills)),
            "dualClassSkillTree" => self.dual_class.extend(block.skills),
            "awakeningSaveSkillTree" => {
                if let Some(pc) = player_class {
                    self.awakening_save
                        .entry(pc)
                        .or_default()
                        .extend(block.skills.iter().map(|l| l.skill_id));
                }
            }
            other => warn!("SkillTreeData: Unknown Skill Tree type: {other}!"),
        }
    }

    /// Java `getCompleteClassSkillTree`: the class's own `<skill>` entries, then
    /// every ancestor's (following `parentClassId`), then the common tree —
    /// deduped by `(skill_id, skill_level)` so the most-derived definition wins
    /// (child before parent before common, matching Java's `putAll` layering
    /// where the earliest-inserted key survives an identical re-put). Returns
    /// borrowed entries so the per-class queries can filter without cloning.
    pub fn complete_entries(&self, class_id: i32) -> Vec<&SkillLearn> {
        let mut out: Vec<&SkillLearn> = Vec::new();
        let mut seen: FxHashSet<(i32, i32)> = FxHashSet::default();
        let mut current = Some(class_id);
        // Guard against a malformed `parentClassId` cycle in the data.
        for _ in 0..MAX_CLASS_DEPTH {
            let Some(cid) = current else { break };
            if let Some(entries) = self.trees.get(&cid) {
                for s in entries {
                    if seen.insert((s.skill_id, s.skill_level)) {
                        out.push(s);
                    }
                }
            }
            current = self.parents.get(&cid).copied();
        }
        for s in &self.common {
            if seen.insert((s.skill_id, s.skill_level)) {
                out.push(s);
            }
        }
        out
    }

    /// Java `SkillTreeData.getHeroSkillTree` — the `(skill_id, level)` list
    /// granted while a player holds hero status.
    pub fn hero_skills(&self) -> &[Skill] {
        &self.hero_skills
    }

    /// Every skill id some tree here can put on a character: the class trees,
    /// the common tree, and the hero and noble grants.
    ///
    /// Used by the boot-time skill-gap report to tell a parser gap that touches
    /// a skill a player can actually hold from one that only touches datapack
    /// content no skill tree references. **GM skills are excluded on
    /// purpose** — they are handed to staff by config rather than learned, so
    /// counting them would inflate "reachable" with skills no player holds.
    ///
    /// A boot-time approximation for a *log line*, not the parity gate:
    /// `coverage_census::datapack_skill_coverage_census` scans the
    /// `skillTrees/**` XML directly, deliberately not through these loaders, so
    /// that it cannot measure the port against itself.
    pub fn all_learnable_skill_ids(&self) -> std::collections::BTreeSet<i32> {
        self.trees
            .values()
            .chain(self.transfer.values())
            .chain(self.race_trees.values())
            .chain(self.revelation.values())
            .flatten()
            .chain(self.common.iter())
            .chain(self.fishing.iter())
            .chain(self.transform.iter())
            .chain(self.collect.iter())
            .chain(self.sub_class.iter())
            .chain(self.ability.iter())
            .chain(self.alchemy.iter())
            .chain(self.dual_class.iter())
            .map(|l| l.skill_id)
            .chain(self.hero_skills.iter().map(|&(id, _)| id))
            .chain(self.noble_skills.iter().map(|&(id, _)| id))
            .collect()
    }

    /// Java `SkillTreeData.addSkills(gm, auraSkills)` — the whole tree, no
    /// conditions.
    pub fn gm_skills(&self, aura: bool) -> &[Skill] {
        if aura {
            &self.gm_aura_skills
        } else {
            &self.gm_skills
        }
    }

    /// Java's `isSkillAllowed`, the whole allow-list.
    ///
    /// The question it answers is narrow and worth stating exactly: **may this
    /// `character_skills` row exist for this character?** Not "can they cast it",
    /// not "have they met the level" — those are other gates. A `false` here means
    /// the row could never have been produced legitimately.
    ///
    /// Java's seven arms, in order, and what each is on this dist:
    ///
    /// 1. `skill.isExcludedFromCheck()` — the datapack's own opt-out.
    /// 2. GM holding a GM-tree skill.
    /// 3. `_loading` — a reload guard with no counterpart here: the port's trees
    ///    are built once at boot, before any character loads.
    /// 4. The complete class tree (class chain ∪ commons).
    /// 5. The race-scoped fishing/transform entries.
    /// 6. The race-less fishing/transform/commons entries, plus the whole
    ///    collect, ability and alchemy trees (races or not). 5 and 6 read
    ///    `Self::check_only_entries` plus those three trees; the commons are
    ///    already in the class tree.
    /// 7. The class's transfer tree, then the race tree.
    ///
    /// Java clamps the level to `SkillData.getMaxLevel(skillId)` before hashing,
    /// which is what lets an *enchanted* skill (level 100+) match its level-`max`
    /// tree entry. `max_skill_level` supplies that clamp.
    pub fn is_skill_allowed(
        &self,
        class_id: i32,
        race: Option<crate::enums::Race>,
        is_gm: bool,
        skill_id: i32,
        skill_level: i32,
        max_skill_level: i32,
    ) -> bool {
        if is_gm && self.is_gm_skill(skill_id) {
            return true;
        }
        let level = skill_level.min(max_skill_level.max(1));
        if self
            .complete_entries(class_id)
            .iter()
            .any(|e| e.skill_id == skill_id && e.skill_level == level)
        {
            return true;
        }
        if self.check_only_entries.iter().any(|(id, lvl, races)| {
            *id == skill_id
            && *lvl == level
            // Java splits these into two arrays — race-scoped entries are
            // matched against the player's race, race-less ones against
            // everyone — and both are consulted, so one predicate covers it.
            && (races.is_empty() || race.is_some_and(|r| races.contains(&r)))
        }) {
            return true;
        }
        let matches = |l: &SkillLearn| l.skill_id == skill_id && l.skill_level == level;
        if self
            .collect
            .iter()
            .chain(&self.ability)
            .chain(&self.alchemy)
            .any(matches)
        {
            return true;
        }
        if self
            .transfer
            .get(&class_id)
            .is_some_and(|tree| tree.iter().any(matches))
        {
            return true;
        }
        race.and_then(|r| self.race_trees.get(&r.ordinal()))
            .is_some_and(|tree| tree.iter().any(matches))
    }

    /// Whether `skill_id` is a hero or noble grant — the two other trees Java
    /// hands out with `addSkill(skill, false)` (`Player.setHero` carries the
    /// comment *"Don't persist hero skills into database"* verbatim).
    ///
    /// Both are **derived state**: hero from the `heroes` table at enter-world,
    /// nobless from the character's `nobless` column at load. Persisting them
    /// as learned rows is not merely redundant, it is wrong in the direction
    /// that matters — a hero stripped of the crown while offline, or a nobless
    /// revoked, would keep the skills forever, because nothing re-derives a row
    /// that is already there.
    pub fn is_hero_or_noble_skill(&self, skill_id: i32) -> bool {
        self.hero_skills
            .iter()
            .chain(&self.noble_skills)
            .any(|(id, _)| *id == skill_id)
    }

    /// Whether `skill_id` came from a GM tree. Read by the persistence flush:
    /// Java grants these with `addSkill(skill, false)` — **not saved** — so a
    /// GM who logs in once must not carry Super Haste in `character_skills`
    /// forever, least of all after the config is turned back off. Same shape
    /// as the transform-skill filter that flush already has.
    pub fn is_gm_skill(&self, skill_id: i32) -> bool {
        self.gm_skills
            .iter()
            .chain(&self.gm_aura_skills)
            .any(|(id, _)| *id == skill_id)
    }

    /// `PlayerClass.getNextClasses()`: the classes that advance from this
    /// one, lowest id first.
    pub fn next_classes(&self, class_id: i32) -> Vec<i32> {
        let mut out: Vec<i32> = self
            .parents
            .iter()
            .filter(|&(_, &p)| p == class_id)
            .map(|(&c, _)| c)
            .collect();
        out.sort_unstable();
        out
    }

    /// `cleanSkillUponAwakening`'s keep test, short of its item-skill
    /// search: the skill at its datapack `max_level` is in the class's own
    /// tree (`isCurrentClassSkillNoParent`), on its `removeSkill` list, on its
    /// awakening-save list, or is an alchemy skill at its current `level`.
    pub fn kept_upon_awakening(
        &self,
        class_id: i32,
        skill_id: i32,
        max_level: i32,
        level: i32,
    ) -> bool {
        let in_tree = |tree: &[SkillLearn], lvl: i32| {
            tree.iter()
                .any(|l| l.skill_id == skill_id && l.skill_level == lvl)
        };
        self.trees
            .get(&class_id)
            .is_some_and(|t| in_tree(t, max_level))
            || self
                .remove_skill_cache
                .get(&class_id)
                .is_some_and(|ids| ids.contains(&skill_id))
            || self
                .awakening_save
                .get(&class_id)
                .is_some_and(|ids| ids.contains(&skill_id))
            || in_tree(&self.alchemy, level)
    }

    /// `getRaceSkillTree(race)`, by race ordinal.
    pub fn race_skill_tree(&self, race: i32) -> &[SkillLearn] {
        self.race_trees.get(&race).map_or(&[], Vec::as_slice)
    }

    /// The class this one advanced from (`ClassId.getParent`), if any.
    pub fn parent_class(&self, class_id: i32) -> Option<i32> {
        self.parents.get(&class_id).copied()
    }

    /// Walk up to the class's root (1st-occupation) ancestor, inclusive.
    pub fn class_lineage(&self, class_id: i32) -> Vec<i32> {
        let mut out = vec![class_id];
        let mut cur = class_id;
        while let Some(p) = self.parents.get(&cur).copied() {
            if out.contains(&p) {
                break;
            }
            out.push(p);
            cur = p;
        }
        out
    }

    /// Test hook: install a synthetic noble tree.
    #[doc(hidden)]
    pub fn set_noble_skills_for_test(&mut self, skills: Vec<Skill>) {
        self.noble_skills = skills;
    }

    /// Test hook: install a synthetic hero tree.
    #[doc(hidden)]
    pub fn set_hero_skills_for_test(&mut self, skills: Vec<Skill>) {
        self.hero_skills = skills;
    }

    /// Java `SkillTreeData.getNobleSkillTree`.
    pub fn noble_skills(&self) -> &[Skill] {
        &self.noble_skills
    }

    /// The skills a freshly created character of `class_id` starts with
    /// (Java `getAvailableSkills(..., includeAutoGet=true)` at level 1).
    pub fn initial_skills(&self, class_id: i32) -> Vec<Skill> {
        self.trees
            .get(&class_id)
            .map(|entries| {
                entries
                    .iter()
                    .filter(|s| s.auto_get)
                    .map(|s| (s.skill_id, s.skill_level))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Java `SkillTreeData.getAvailableSkills(player, playerClass, false,
    /// false)` — the public overload, so required-item entries stay in. Every
    /// complete-tree entry the learner's level reaches whose `skillLevel` is
    /// one past what they know (1 for an unknown skill), skipping autoGet and
    /// forgotten-scroll entries, the class's `<removeSkill>` ids, levels past
    /// the skill's highest loaded one, and — for an awakened learner — any
    /// entry neither in the class's own tree nor in its awakening-save list.
    /// Ends with `Self::drop_removed_by_known`.
    ///
    /// `max_skill_level` is `SkillData.getMaxLevel`. `hasReplacedSkill` is
    /// applied by the caller (`acquire_skill_list`, `reward_skills`).
    pub fn available_skills(
        &self,
        learner: &Learner,
        max_skill_level: impl Fn(i32) -> i32,
    ) -> Vec<&SkillLearn> {
        self.available_with(
            learner,
            learner.known,
            AvailableFlags {
                include_by_fs: false,
                include_auto_get: false,
                include_required_items: true,
                skip_divine_inspiration: false,
            },
            &|_| false,
            &max_skill_level,
        )
    }

    /// The private `getAvailableSkills(player, playerClass, includeByFs,
    /// includeAutoGet, includeRequiredItems, existingSkills)`: the next-level
    /// test reads `existing`, the unlearn tail the learner's own skills.
    /// `replaced` is `player.hasReplacedSkill`.
    fn available_with<'a>(
        &'a self,
        learner: &Learner,
        existing: &FxHashMap<i32, i32>,
        flags: AvailableFlags,
        replaced: &dyn Fn(i32) -> bool,
        max_skill_level: &dyn Fn(i32) -> i32,
    ) -> Vec<&'a SkillLearn> {
        let class_id = learner.class_id;
        let removed = self.remove_skill_cache.get(&class_id);
        let own = self.trees.get(&class_id);
        let saved = self.awakening_save.get(&class_id);
        let mut out: Vec<&SkillLearn> = self
            .complete_entries(class_id)
            .into_iter()
            .filter(|s| {
                !(flags.skip_divine_inspiration && s.skill_id == DIVINE_INSPIRATION_SKILL_ID)
                    && (flags.include_auto_get || !s.auto_get)
                    && (flags.include_by_fs || !s.learned_by_fs)
            })
            .filter(|s| !removed.is_some_and(|r| r.contains(&s.skill_id)))
            // "Forgotten Scroll requirements checked above."
            .filter(|s| flags.include_required_items || !s.requires_item() || s.learned_by_fs)
            .filter(|s| {
                !learner.awakened
                    || own.is_some_and(|t| {
                        t.iter()
                            .any(|o| o.skill_id == s.skill_id && o.skill_level == s.skill_level)
                    })
                    || saved.is_some_and(|k| k.contains(&s.skill_id))
            })
            .filter(|s| !replaced(s.skill_id))
            .filter(|s| learner.level >= s.get_level)
            .filter(|s| s.skill_level <= max_skill_level(s.skill_id))
            .filter(|s| next_level_of(existing, s))
            .collect();
        self.drop_removed_by_known(class_id, learner.known, &mut out);
        out
    }

    /// Java `SkillTreeData.hasAvailableSkills`: some complete-tree entry the
    /// level reaches is one level past what is known. No auto-get, forgotten
    /// scroll or Divine Inspiration entry counts.
    pub fn has_available_skills(
        &self,
        class_id: i32,
        level: i32,
        known: &FxHashMap<i32, i32>,
    ) -> bool {
        self.complete_entries(class_id).into_iter().any(|s| {
            s.skill_id != DIVINE_INSPIRATION_SKILL_ID
                && !s.auto_get
                && !s.learned_by_fs
                && s.get_level <= level
                && known.get(&s.skill_id).copied().unwrap_or(0) == s.skill_level - 1
        })
    }

    /// Java `SkillTreeData.getNextAvailableSkills(player, playerClass, false,
    /// false)` — what the learner will be offered later. From
    /// `getMinLevelForNewSkill` (the lowest `getLevel` above theirs, over the
    /// whole complete tree) up, every non-autoGet, non-forgotten-scroll entry
    /// one level past what they know, up to `PLAYER_MAXIMUM_LEVEL`. No
    /// remove-skill, awakening or max-level filter, as in Java. Ends with
    /// `Self::drop_removed_by_known`.
    pub fn next_available_skills(
        &self,
        learner: &Learner,
        max_player_level: i32,
    ) -> Vec<&SkillLearn> {
        let class_id = learner.class_id;
        let entries = self.complete_entries(class_id);
        let min_level = entries
            .iter()
            .map(|s| s.get_level)
            .filter(|&g| learner.level < g)
            .min()
            .unwrap_or(0);
        let mut out: Vec<&SkillLearn> = if min_level > 0 {
            entries
                .into_iter()
                .filter(|s| s.get_level <= max_player_level)
                .filter(|s| !s.auto_get && !s.learned_by_fs)
                .filter(|s| min_level <= s.get_level)
                .filter(|s| learner.is_next_level(s))
                .collect()
        } else {
            Vec::new()
        };
        self.drop_removed_by_known(class_id, learner.known, &mut out);
        out
    }

    /// The "Manage skill unlearn" tail both selections share: a known skill
    /// whose class-tree entry (or, above level 1, its level-1 entry) lists
    /// `<removeSkill>` ids takes the first offered entry of each id out.
    fn drop_removed_by_known(
        &self,
        class_id: i32,
        known: &FxHashMap<i32, i32>,
        out: &mut Vec<&SkillLearn>,
    ) {
        let entries = self.complete_entries(class_id);
        let class_skill = |id: i32, level: i32| {
            entries
                .iter()
                .find(|s| s.skill_id == id && s.skill_level == level)
                .copied()
        };
        for (&id, &level) in known {
            let Some(mut learn) = class_skill(id, level) else {
                continue;
            };
            if learn.remove_skills.is_empty() {
                if level <= 1 {
                    continue;
                }
                match class_skill(id, 1) {
                    Some(first) if !first.remove_skills.is_empty() => learn = first,
                    _ => continue,
                }
            }
            for &(remove_id, _) in &learn.remove_skills {
                if let Some(i) = out.iter().position(|s| s.skill_id == remove_id) {
                    out.remove(i);
                }
            }
        }
    }

    /// Java `SkillTreeData.getAvailableAutoGetSkills(player)`. For an awakened
    /// learner (plain `SIXTH_CLASS_GROUP`, no Ertheia exception here) the
    /// race tree's unknown skills come first. Then every autoGet entry of the
    /// complete tree the level reaches and `race` may hold: above the known
    /// level for a known skill; for an unknown one only when the learner is
    /// not awakened, or the class's own tree holds the skill at its highest
    /// loaded level (`isCurrentClassSkillNoParent`), or the awakening-save
    /// list names it. Ends with `Self::drop_removed_by_known`. Nothing for
    /// a class with no tree.
    ///
    /// `max_skill_level` is `SkillData.getMaxLevel`; `hasReplacedSkill` is
    /// applied by the caller (`reward_skills`).
    pub fn auto_get_skills(
        &self,
        learner: &Learner,
        race: i32,
        max_skill_level: impl Fn(i32) -> i32,
    ) -> Vec<&SkillLearn> {
        let class_id = learner.class_id;
        let entries = self.complete_entries(class_id);
        if entries.is_empty() {
            return Vec::new();
        }
        let own = self.trees.get(&class_id);
        let saved = self.awakening_save.get(&class_id);
        let mut out: Vec<&SkillLearn> = Vec::new();
        if learner.awakened {
            out.extend(
                self.race_skill_tree(race)
                    .iter()
                    .filter(|s| !learner.known.contains_key(&s.skill_id)),
            );
        }
        out.extend(
            entries
                .into_iter()
                .filter(|s| s.auto_get && s.get_level <= learner.level)
                .filter(|s| race_allowed(s, race))
                .filter(|s| match learner.known.get(&s.skill_id) {
                    Some(&old) => old < s.skill_level,
                    None => {
                        !learner.awakened
                            || own.is_some_and(|t| {
                                let max = max_skill_level(s.skill_id);
                                t.iter()
                                    .any(|o| o.skill_id == s.skill_id && o.skill_level == max)
                            })
                            || saved.is_some_and(|k| k.contains(&s.skill_id))
                    }
                }),
        );
        self.drop_removed_by_known(class_id, learner.known, &mut out);
        out
    }

    /// Every skill of the complete class tree at the highest `skill_level`
    /// whose `get_level` the player has reached, when that beats what they
    /// already know: `Player.addSubClass`'s loop over
    /// `getCompleteClassSkillTree` (`new_slot_skills`). The `AutoLearnSkills`
    /// path is [`Self::auto_learn_skills`].
    /// `include_required_items` (Java `AutoLearnSkillsWithoutItems`) keeps
    /// book-gated skills; `include_divine_inspiration` (Java
    /// `AutoLearnDivineInspiration`, or GM) keeps Divine Inspiration — both
    /// otherwise withheld from the free auto-learn grant.
    pub fn all_available_skills(
        &self,
        class_id: i32,
        level: i32,
        known: &FxHashMap<i32, i32>,
        include_required_items: bool,
        include_divine_inspiration: bool,
    ) -> Vec<Skill> {
        let mut best: FxHashMap<i32, i32> = FxHashMap::default();
        for s in self
            .complete_entries(class_id)
            .into_iter()
            .filter(|s| s.get_level <= level)
        {
            if !include_required_items && s.requires_item() {
                continue;
            }
            if s.skill_id == DIVINE_INSPIRATION_SKILL_ID && !include_divine_inspiration {
                continue;
            }
            let slot = best.entry(s.skill_id).or_insert(0);
            *slot = (*slot).max(s.skill_level);
        }
        best.into_iter()
            .filter(|&(id, lvl)| lvl > known.get(&id).copied().unwrap_or(0))
            .collect()
    }

    /// Java `SkillTreeData.getAllAvailableSkills(player, playerClass,
    /// includeByFs, includeAutoGet = true, includeRequiredItems)`, the
    /// `AutoLearnSkills` path of `rewardSkills` (off on this dist).
    ///
    /// Starts from the known skills `allowed` keeps (`isSkillAllowed`), then
    /// repeats the private `getAvailableSkills` against that holder until it
    /// comes back empty, unchanged, or holding only removed ids: each round
    /// every learnable entry's `<removeSkill>` ids are marked removed and
    /// taken out of the holder, and the entry itself goes in unless its id was
    /// removed. Returns the holder's `(id, level)` pairs that differ from
    /// `learner.known` (Java's `oldSkill == skill` skip), and the known ids a
    /// `<removeSkill>` took away (Java's `player.removeSkill(skill)`, stored).
    ///
    /// Round 13: the port granted the highest reachable level per id of the
    /// whole complete tree, so an awakened class got its parents' skills
    /// back, a book-gated level in the middle did not stop the chain, and no
    /// `<removeSkill>` ever applied.
    #[allow(clippy::too_many_arguments)]
    pub fn auto_learn_skills(
        &self,
        learner: &Learner,
        include_by_fs: bool,
        include_required_items: bool,
        skip_divine_inspiration: bool,
        allowed: impl Fn(i32, i32) -> bool,
        replaced: impl Fn(i32) -> bool,
        max_skill_level: impl Fn(i32) -> i32,
    ) -> (Vec<Skill>, Vec<i32>) {
        let flags = AvailableFlags {
            include_by_fs,
            include_auto_get: true,
            include_required_items,
            skip_divine_inspiration,
        };
        let mut result: FxHashMap<i32, i32> = learner
            .known
            .iter()
            .filter(|&(&id, &level)| allowed(id, level))
            .map(|(&id, &level)| (id, level))
            .collect();
        let mut player_known = learner.known.clone();
        let mut removed: FxHashSet<i32> = FxHashSet::default();
        let mut removed_known: Vec<i32> = Vec::new();
        let mut previous: Option<FxHashSet<(i32, i32)>> = None;
        loop {
            let round = Learner {
                class_id: learner.class_id,
                level: learner.level,
                known: &player_known,
                awakened: learner.awakened,
            };
            let learnable =
                self.available_with(&round, &result, flags, &replaced, &max_skill_level);
            if learnable.is_empty() {
                break;
            }
            let set: FxHashSet<(i32, i32)> = learnable
                .iter()
                .map(|s| (s.skill_id, s.skill_level))
                .collect();
            if previous.as_ref() == Some(&set) {
                break;
            }
            if learnable.iter().all(|s| removed.contains(&s.skill_id)) {
                break;
            }
            for learn in &learnable {
                for &(remove_id, _) in &learn.remove_skills {
                    removed.insert(remove_id);
                    if player_known.remove(&remove_id).is_some() {
                        removed_known.push(remove_id);
                    }
                    result.remove(&remove_id);
                }
                if !removed.contains(&learn.skill_id) {
                    result.insert(learn.skill_id, learn.skill_level);
                }
            }
            previous = Some(set);
        }
        let grants = result
            .into_iter()
            .filter(|(id, level)| learner.known.get(id) != Some(level))
            .collect();
        (grants, removed_known)
    }

    /// Java `getSkillLearn(skillType, id, lvl, player)` for every tree but the
    /// pledge ones, which `PledgeSkillTreeData` keeps.
    pub fn typed_skill_learn(
        &self,
        kind: AcquireSkillType,
        class_id: i32,
        id: i32,
        level: i32,
    ) -> Option<&SkillLearn> {
        match kind {
            AcquireSkillType::Class => self.skill_learn(class_id, id, level),
            AcquireSkillType::Transform => find_learn(&self.transform, id, level),
            AcquireSkillType::Fishing => find_learn(&self.fishing, id, level),
            AcquireSkillType::Transfer => find_learn(self.transfer.get(&class_id)?, id, level),
            AcquireSkillType::Subclass => find_learn(&self.sub_class, id, level),
            AcquireSkillType::Collect => find_learn(&self.collect, id, level),
            AcquireSkillType::Revelation => {
                find_learn(self.revelation.get("BASECLASS")?, id, level)
            }
            AcquireSkillType::RevelationDualclass => {
                find_learn(self.revelation.get("DUALCLASS")?, id, level)
            }
            AcquireSkillType::Alchemy => find_learn(&self.alchemy, id, level),
            AcquireSkillType::Dualclass => find_learn(&self.dual_class, id, level),
            AcquireSkillType::Dummy | AcquireSkillType::Pledge | AcquireSkillType::Subpledge => {
                None
            }
        }
    }

    /// `getAvailableFishingSkills`.
    pub fn available_fishing(
        &self,
        known: &FxHashMap<i32, i32>,
        level: i32,
        race: i32,
    ) -> Vec<&SkillLearn> {
        self.fishing
            .iter()
            .filter(|s| race_allowed(s, race))
            .filter(|s| s.learned_by_npc && level >= s.get_level && next_level_of(known, s))
            .collect()
    }

    /// `getAvailableRevelationSkills(player, BASECLASS | DUALCLASS)`: every
    /// entry of a skill the player does not know.
    pub fn available_revelation(
        &self,
        known: &FxHashMap<i32, i32>,
        dual: bool,
    ) -> Vec<&SkillLearn> {
        self.revelation
            .get(if dual { "DUALCLASS" } else { "BASECLASS" })
            .map(|t| {
                t.iter()
                    .filter(|s| !known.contains_key(&s.skill_id))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `getAllRevelationSkills`.
    pub fn all_revelation(&self, dual: bool) -> &[SkillLearn] {
        self.revelation
            .get(if dual { "DUALCLASS" } else { "BASECLASS" })
            .map_or(&[], Vec::as_slice)
    }

    /// `getAbilitySkillTree().values()`.
    pub fn ability_tree(&self) -> &[SkillLearn] {
        &self.ability
    }

    /// `getAbilitySkill(id, level)`.
    pub fn ability_skill(&self, id: i32, level: i32) -> Option<&SkillLearn> {
        find_learn(&self.ability, id, level)
    }

    /// The ability-tree entries `known` holds at exactly their level: the
    /// count and list `ExAcquireAPSkillList` and `restoreSkills` take.
    pub fn known_ability_skills(&self, known: &FxHashMap<i32, i32>) -> Vec<(i32, i32)> {
        self.ability
            .iter()
            .filter(|s| known.get(&s.skill_id) == Some(&s.skill_level))
            .map(|s| (s.skill_id, s.skill_level))
            .collect()
    }

    /// `getAvailableAlchemySkills`.
    pub fn available_alchemy(&self, known: &FxHashMap<i32, i32>, level: i32) -> Vec<&SkillLearn> {
        self.alchemy
            .iter()
            .filter(|s| s.learned_by_npc && level >= s.get_level && next_level_of(known, s))
            .collect()
    }

    /// `getAvailableCollectSkills`.
    pub fn available_collect(&self, known: &FxHashMap<i32, i32>) -> Vec<&SkillLearn> {
        self.collect
            .iter()
            .filter(|s| next_level_of(known, s))
            .collect()
    }

    /// `getAvailableTransferSkills`: the class's transfer entries for skills
    /// the player does not know.
    pub fn available_transfer(
        &self,
        known: &FxHashMap<i32, i32>,
        class_id: i32,
    ) -> Vec<&SkillLearn> {
        self.transfer
            .get(&class_id)
            .map(|t| {
                t.iter()
                    .filter(|s| !known.contains_key(&s.skill_id))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether the class has a transfer tree (`_transferSkillTrees.containsKey`).
    pub fn has_transfer_tree(&self, class_id: i32) -> bool {
        self.transfer.contains_key(&class_id)
    }

    /// The class's whole transfer tree.
    pub fn transfer_tree(&self, class_id: i32) -> &[SkillLearn] {
        self.transfer.get(&class_id).map_or(&[], Vec::as_slice)
    }

    /// `getAvailableTransformSkills`.
    pub fn available_transform(
        &self,
        known: &FxHashMap<i32, i32>,
        level: i32,
        race: i32,
    ) -> Vec<&SkillLearn> {
        self.transform
            .iter()
            .filter(|s| level >= s.get_level && race_allowed(s, race) && next_level_of(known, s))
            .collect()
    }

    /// `getMinLevelForNewSkill(player, tree)`: the lowest `getLevel` above the
    /// player's level among the entries, 0 when none (fishing / transform).
    pub fn min_level_for_new(&self, fishing: bool, level: i32) -> i32 {
        let tree = if fishing {
            &self.fishing
        } else {
            &self.transform
        };
        tree.iter()
            .map(|s| s.get_level)
            .filter(|&l| l > level)
            .min()
            .unwrap_or(0)
    }

    /// A sub- or dual-class certification skill: learned with `store =
    /// false` and granted again from `SubSkillList` / `DualSkillList`, so no
    /// class's skill rows keep it.
    pub fn is_certification_skill(&self, skill_id: i32) -> bool {
        self.sub_class.iter().any(|s| s.skill_id == skill_id)
            || self.dual_class.iter().any(|s| s.skill_id == skill_id)
    }

    /// `isAlchemySkill(id, level)`.
    pub fn is_alchemy_skill(&self, skill_id: i32, level: i32) -> bool {
        find_learn(&self.alchemy, skill_id, level).is_some()
    }

    /// The whole `collectSkillTree`.
    pub fn all_collect(&self) -> &[SkillLearn] {
        &self.collect
    }

    /// `getMinLevelForNewSkill(player, getCompleteClassSkillTree(class))`.
    pub fn min_class_level_for_new(&self, class_id: i32, level: i32) -> i32 {
        self.complete_entries(class_id)
            .into_iter()
            .map(|s| s.get_level)
            .filter(|&l| l > level)
            .min()
            .unwrap_or(0)
    }

    /// `getAvailableSubClassSkills`.
    pub fn available_sub_class(&self, known: &FxHashMap<i32, i32>) -> Vec<&SkillLearn> {
        self.sub_class
            .iter()
            .filter(|s| next_level_of(known, s))
            .collect()
    }

    /// `getAvailableDualClassSkills`, sorted by skill id.
    pub fn available_dual_class(&self, known: &FxHashMap<i32, i32>) -> Vec<&SkillLearn> {
        let mut out: Vec<&SkillLearn> = self
            .dual_class
            .iter()
            .filter(|s| next_level_of(known, s))
            .collect();
        out.sort_by_key(|s| s.skill_id);
        out
    }

    /// The `SkillLearn` for a specific `(class_id, skill_id, skill_level)`,
    /// used by `RequestAcquireSkill` to re-validate the client's request.
    pub fn skill_learn(
        &self,
        class_id: i32,
        skill_id: i32,
        skill_level: i32,
    ) -> Option<&SkillLearn> {
        self.complete_entries(class_id)
            .into_iter()
            .find(|s| s.skill_id == skill_id && s.skill_level == skill_level)
    }

    /// Java `Player.checkPlayerSkills` + `deacreaseSkillLevel`: given the
    /// player's current `level` and the skills they `known` (id → level),
    /// decide the corrective action for every skill whose learn level the
    /// player has fallen below. Returns, sorted by skill id for determinism:
    /// `(skill_id, Some(new_level))` to downgrade to the highest still-reachable
    /// level, or `(skill_id, None)` to remove the skill (no reachable level
    /// remains). Skills absent from this class tree are left untouched (Java
    /// `getClassSkill` → null → skip).
    ///
    /// A 9-level grace applies to every skill but Expertise, which has none.
    pub fn delevel_skill_changes(
        &self,
        class_id: i32,
        level: i32,
        known: &FxHashMap<i32, i32>,
    ) -> Vec<(i32, Option<i32>)> {
        let entries = self.complete_entries(class_id);
        if entries.is_empty() {
            return Vec::new();
        }
        let level_diff_of = |skill_id: i32| {
            if skill_id == EXPERTISE_SKILL_ID { 0 } else { 9 }
        };
        let mut out = Vec::new();
        for (&skill_id, &skill_level) in known {
            // Java keys the lookup on `getLevel() % 100` — enchanted skills
            // carry the enchant route in the hundreds digit.
            let base_level = skill_level % 100;
            let Some(learn) = entries
                .iter()
                .find(|s| s.skill_id == skill_id && s.skill_level == base_level)
            else {
                continue;
            };
            let level_diff = level_diff_of(skill_id);
            if level >= (learn.get_level - level_diff) {
                continue; // still within range — keep as is
            }
            // deacreaseSkillLevel: highest level of this skill still reachable.
            let mut next = -1;
            for s in entries.iter() {
                if s.skill_id == skill_id
                    && s.skill_level > next
                    && level >= (s.get_level - level_diff)
                {
                    next = s.skill_level;
                }
            }
            out.push((skill_id, (next != -1).then_some(next)));
        }
        out.sort_by_key(|&(id, _)| id);
        out
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self {
            trees: FxHashMap::default(),
            parents: FxHashMap::default(),
            common: Vec::new(),
            hero_skills: Vec::new(),
            gm_skills: Vec::new(),
            gm_aura_skills: Vec::new(),
            noble_skills: Vec::new(),
            check_only_entries: Vec::new(),
            fishing: Vec::new(),
            transform: Vec::new(),
            transfer: FxHashMap::default(),
            race_trees: FxHashMap::default(),
            revelation: FxHashMap::default(),
            collect: Vec::new(),
            sub_class: Vec::new(),
            ability: Vec::new(),
            alchemy: Vec::new(),
            dual_class: Vec::new(),
            awakening_save: FxHashMap::default(),
            remove_skill_cache: FxHashMap::default(),
        }
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, class_id: i32, learn: SkillLearn) {
        self.trees.entry(class_id).or_default().push(learn);
    }

    #[doc(hidden)]
    pub fn set_parent_for_test(&mut self, class_id: i32, parent_class_id: i32) {
        self.parents.insert(class_id, parent_class_id);
    }
}

/// One `<skillTree>` block as Java's `parseDocument` sees it: the `type`, the
/// header attributes, and its `<skill>` entries with their children read.
struct TreeBlock {
    kind: String,
    class_id: Option<i32>,
    parent_class_id: Option<i32>,
    race: Option<crate::enums::Race>,
    sub_type: Option<String>,
    skills: Vec<SkillLearn>,
}

/// `new SkillLearn(StatSet)` over the `<skill>` attributes.
fn new_learn(e: &quick_xml::events::BytesStart) -> SkillLearn {
    let flag = |key: &str| attr_str(e, key).as_deref() == Some("true");
    // Java reads `_column` from the `row` attribute (`set.getInt("row", 0)`),
    // a typo; the `column` attribute is read here (J, fixed).
    let row = attr_i32(e, "row").unwrap_or(0);
    SkillLearn {
        skill_id: attr_i32(e, "skillId").unwrap_or(-1),
        skill_level: attr_i32(e, "skillLevel").unwrap_or(0),
        name: attr_str(e, "skillName").unwrap_or_default(),
        get_level: attr_i32(e, "getLevel").unwrap_or(0),
        get_dual_class_level: attr_i32(e, "getDualClassLevel").unwrap_or(0),
        level_up_sp: attr_i64(e, "levelUpSp").unwrap_or(0),
        auto_get: flag("autoGet"),
        residence_skill: flag("residenceSkill"),
        learned_by_npc: flag("learnedByNpc"),
        learned_by_fs: flag("learnedByFS"),
        tree_id: attr_i32(e, "treeId").unwrap_or(0),
        row,
        column: attr_i32(e, "column").unwrap_or(0),
        points_required: attr_i32(e, "pointsRequired").unwrap_or(0),
        ..SkillLearn::default()
    }
}

/// Every `<skillTree>` block of one file, in document order.
fn parse_file(path: &std::path::Path) -> Vec<TreeBlock> {
    let Ok(content) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut blocks: Vec<TreeBlock> = Vec::new();
    // The `<skill>` whose children are still being read: an entry with
    // children is only filed at its `</skill>`, after Java's child loop.
    let mut pending: Option<SkillLearn> = None;
    // The text-bodied child being read (`race`, `residenceId`, `socialClass`).
    let mut text_child: Option<String> = None;
    for event in xml::events(&content) {
        match event {
            Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "skillTree" => {
                blocks.push(TreeBlock {
                    kind: attr_str(&e, "type").unwrap_or_default(),
                    class_id: attr_i32(&e, "classId"),
                    parent_class_id: attr_i32(&e, "parentClassId"),
                    race: attr_str(&e, "race").and_then(|r| crate::enums::Race::from_name(&r)),
                    sub_type: attr_str(&e, "subType"),
                    skills: Vec::new(),
                });
            }
            Event::Empty(e) if e.name().as_ref() == "skill" => {
                if let Some(block) = blocks.last_mut() {
                    block.skills.push(new_learn(&e));
                }
            }
            Event::Start(e) if e.name().as_ref() == "skill" => pending = Some(new_learn(&e)),
            Event::End(e) if e.name().as_ref() == "skill" => {
                if let (Some(learn), Some(block)) = (pending.take(), blocks.last_mut()) {
                    block.skills.push(learn);
                }
            }
            Event::Start(e) | Event::Empty(e) if pending.is_some() => {
                let learn = pending.as_mut().expect("checked");
                match e.name().as_ref() {
                    "item" => {
                        if let Some(id) = attr_i32(&e, "id") {
                            learn
                                .required_items
                                .push((id, attr_i64(&e, "count").unwrap_or(1)));
                        }
                    }
                    "preRequisiteSkill" => {
                        if let Some(id) = attr_i32(&e, "id") {
                            learn
                                .pre_req_skills
                                .push((id, attr_i32(&e, "lvl").unwrap_or(0)));
                        }
                    }
                    "removeSkill" => {
                        if let Some(id) = attr_i32(&e, "id") {
                            let only_replace =
                                attr_str(&e, "onlyReplaceByLearn").as_deref() == Some("true");
                            learn.remove_skills.push((id, only_replace));
                        }
                    }
                    name @ ("race" | "residenceId" | "socialClass") => {
                        text_child = Some(name.to_string());
                    }
                    _ => {}
                }
            }
            Event::Text(t) if text_child.is_some() => {
                let Some(learn) = pending.as_mut() else {
                    continue;
                };
                let text = t.into_inner();
                let text = text.trim();
                match text_child.as_deref() {
                    Some("race") => {
                        if let Some(race) = crate::enums::Race::from_name(text) {
                            learn.races.push(race);
                        }
                    }
                    Some("residenceId") => {
                        if let Ok(id) = text.parse() {
                            learn.residence_ids.push(id);
                        }
                    }
                    Some("socialClass") => learn.social_class = Some(text.to_string()),
                    _ => {}
                }
            }
            Event::End(e)
                if matches!(e.name().as_ref(), "race" | "residenceId" | "socialClass") =>
            {
                text_child = None;
            }
            _ => {}
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dist;
    use crate::enums::Race;

    fn learn(skill_id: i32, skill_level: i32, get_level: i32, level_up_sp: i64) -> SkillLearn {
        SkillLearn {
            skill_id,
            skill_level,
            name: String::new(),
            get_level,
            level_up_sp,
            auto_get: false,
            required_items: Vec::new(),
            ..Default::default()
        }
    }

    /// The boot gap report claims that of everything the skill parser drops,
    /// only a named handful sits on a skill a player can actually learn — the
    /// rest is later-chronicle datapack content. That claim is the whole point
    /// of the report, so it is asserted against the real dist rather than left
    /// to the log to state.
    ///
    /// The last survivor was **42 Sweeper**'s `OpSweeper`, once a recorded
    /// decision and ported as a cast condition in S7, so none is left.
    ///
    /// **173 Acrobatics used to be the second**, on the grounds that
    /// `SafeFallHeight` fed a stat with no consumer. Fall damage landed with
    /// `General.ini`'s `EnableFallingDamage`, so the consumer exists
    /// (`game_loop::space::falling`) and the effect is
    /// registered — a reminder that "the stat has no consumer" is a statement
    /// about today, not a decision.
    ///
    /// A new name appearing here means a parser gap became reachable, which is
    /// exactly the moment someone should look — the count alone would not say
    /// which skill or why.
    #[test]
    fn only_the_recorded_gap_is_reachable_from_a_skill_tree() {
        let trees = dist::skill_trees();
        let skills = dist::skills();
        let learnable = trees.all_learnable_skill_ids();
        assert!(
            learnable.len() > 500,
            "sanity: the class trees should yield hundreds of ids, got {}",
            learnable.len()
        );

        let mut reachable: Vec<String> = Vec::new();
        for (label, map) in skills.gaps().categories() {
            for (name, ids) in map {
                let mut hit: Vec<i32> = ids
                    .iter()
                    .copied()
                    .filter(|id| learnable.contains(id))
                    .collect();
                hit.sort_unstable();
                if !hit.is_empty() {
                    reachable.push(format!("{label}/{name} {hit:?}"));
                }
            }
        }
        reachable.sort();
        assert_eq!(
            reachable,
            Vec::<String>::new(),
            "the set of parser gaps reachable from a skill tree changed"
        );
    }

    /// [`SkillTreeData::load_from`] over one made-up tree file.
    fn load_trees(name: &str, xml: &str) -> SkillTreeData {
        let root = std::env::temp_dir().join(format!("l2r_trees_{name}_{}", std::process::id()));
        let dir = root.join(SKILL_TREES_DIR);
        std::fs::create_dir_all(&dir).expect("temp dir");
        std::fs::write(dir.join("trees.xml"), xml).expect("temp file");
        let data = SkillTreeData::load_from(&format!("{}/", root.display()));
        let _ = std::fs::remove_dir_all(&root);
        data
    }

    /// `isSkillAllowed`: may this stored skill row exist for this character?
    /// Class 0 is the parent of class 1; every skill has 10 levels.
    ///
    /// Hero and noble skills are in **no** arm: Java grants both with
    /// `addSkill(skill, false)` and never stores them, so a stored one is the
    /// garbage the check looks for. The persistence filter
    /// (`is_hero_or_noble_skill`) knows them instead.
    #[test]
    fn is_skill_allowed_by_tree_race_and_gm_state() {
        let trees = load_trees(
            "allowed",
            r#"<list>
                <skillTree type="classSkillTree">
                    <skill skillId="20" skillLevel="1" />
                </skillTree>
                <skillTree type="classSkillTree" classId="0">
                    <skill skillId="10" skillLevel="1" />
                    <skill skillId="10" skillLevel="10" />
                </skillTree>
                <skillTree type="classSkillTree" classId="1" parentClassId="0">
                    <skill skillId="11" skillLevel="1" />
                </skillTree>
                <skillTree type="transferSkillTree" classId="1">
                    <skill skillId="50" skillLevel="1" />
                </skillTree>
                <skillTree type="fishingSkillTree">
                    <skill skillId="30" skillLevel="1"><race>DWARF</race></skill>
                    <skill skillId="31" skillLevel="1" />
                </skillTree>
                <skillTree type="collectSkillTree">
                    <skill skillId="40" skillLevel="1" />
                </skillTree>
                <skillTree type="abilitySkillTree">
                    <skill skillId="41" skillLevel="1" />
                </skillTree>
                <skillTree type="alchemySkillTree">
                    <skill skillId="42" skillLevel="1" />
                </skillTree>
                <skillTree type="raceSkillTree" race="ELF">
                    <skill skillId="60" skillLevel="1" />
                </skillTree>
                <skillTree type="gameMasterSkillTree">
                    <skill skillId="70" skillLevel="1" />
                </skillTree>
                <skillTree type="gameMasterAuraSkillTree">
                    <skill skillId="71" skillLevel="1" />
                </skillTree>
                <skillTree type="heroSkillTree">
                    <skill skillId="80" skillLevel="1" />
                </skillTree>
                <skillTree type="nobleSkillTree">
                    <skill skillId="81" skillLevel="1" />
                </skillTree>
            </list>"#,
        );

        let human = (0, Race::Human, false);
        let gm = (0, Race::Human, true);
        let second_class = (1, Race::Human, false);
        let dwarf = (0, Race::Dwarf, false);
        let elf = (0, Race::Elf, false);
        for (why, (class_id, race, is_gm), id, level, allowed) in [
            ("its own class skill", human, 10, 1, true),
            ("a skill no tree grants", human, 999, 1, false),
            ("a level the tree does not list", human, 10, 5, false),
            ("another class's skill", human, 11, 1, false),
            ("the parent class's skill", second_class, 10, 1, true),
            ("the common tree", human, 20, 1, true),
            (
                "an enchanted level counts as the highest one",
                human,
                10,
                101,
                true,
            ),
            ("a fishing entry of its race", dwarf, 30, 1, true),
            ("a fishing entry of another race", human, 30, 1, false),
            ("a fishing entry that names no race", human, 31, 1, true),
            ("the same for a dwarf", dwarf, 31, 1, true),
            ("the collect tree", human, 40, 1, true),
            ("the ability tree", human, 41, 1, true),
            ("the alchemy tree", human, 42, 1, true),
            ("the class's transfer tree", second_class, 50, 1, true),
            ("another class's transfer tree", human, 50, 1, false),
            ("its race's tree", elf, 60, 1, true),
            ("another race's tree", human, 60, 1, false),
            ("a GM skill on a GM", gm, 70, 1, true),
            ("a GM aura skill on a GM", gm, 71, 1, true),
            ("a GM skill on a player", human, 70, 1, false),
            ("a hero skill", human, 80, 1, false),
            ("a noble skill", human, 81, 1, false),
        ] {
            assert_eq!(
                trees.is_skill_allowed(class_id, Some(race), is_gm, id, level, 10),
                allowed,
                "{why} ({id}/{level})"
            );
        }

        for (id, derived) in [(80, true), (81, true), (10, false)] {
            assert_eq!(trees.is_hero_or_noble_skill(id), derived, "skill {id}");
        }
    }

    /// `available_skills` for class 0 with every skill capped at level 99,
    /// as sorted `(id, level)` pairs.
    fn avail(data: &SkillTreeData, level: i32, known: &FxHashMap<i32, i32>) -> Vec<(i32, i32)> {
        let learner = Learner {
            class_id: 0,
            level,
            known,
            awakened: false,
        };
        let mut v: Vec<(i32, i32)> = data
            .available_skills(&learner, |_| 99)
            .iter()
            .map(|s| (s.skill_id, s.skill_level))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn available_skills_gates_by_level_and_next_skill_level_only() {
        let mut data = SkillTreeData::empty();
        data.insert_for_test(0, learn(91, 1, 5, 100));
        data.insert_for_test(0, learn(91, 2, 10, 200));
        data.insert_for_test(0, learn(3, 1, 5, 50));

        // Below the level gate: nothing learnable.
        assert!(avail(&data, 4, &FxHashMap::default()).is_empty());

        // At the gate: both level-1 entries, not the level-2 (still gated by
        // its own getLevel *and* by not knowing level 1 yet).
        assert_eq!(avail(&data, 5, &FxHashMap::default()), [(3, 1), (91, 1)]);

        // Already knowing skill 91 at level 1: level 5 no longer offers 91
        // level 1 again (would need level 10 for the next level); skill 3
        // (still unknown) stays available regardless.
        let known = FxHashMap::from_iter([(91, 1)]);
        assert_eq!(avail(&data, 5, &known), [(3, 1)]);
        assert_eq!(
            avail(&data, 10, &known),
            [(3, 1), (91, 2)],
            "91's next level (getLevel=10) now shows up alongside still-unlearned 3"
        );
    }

    /// `getAvailableSkills`' skips: autoGet and forgotten-scroll entries, the
    /// class's `<removeSkill>` cache, and a level above the skill's highest.
    #[test]
    fn available_skills_skips_auto_get_fs_removed_and_over_max() {
        let mut data = SkillTreeData::empty();
        data.insert_for_test(0, learn(1, 1, 1, 0));
        data.insert_for_test(
            0,
            SkillLearn {
                auto_get: true,
                ..learn(2, 1, 1, 0)
            },
        );
        data.insert_for_test(
            0,
            SkillLearn {
                learned_by_fs: true,
                ..learn(3, 1, 1, 0)
            },
        );
        data.insert_for_test(0, learn(4, 1, 1, 0));
        data.insert_for_test(0, learn(5, 1, 1, 0));
        data.remove_skill_cache.insert(0, FxHashSet::from_iter([4]));
        let learner = Learner {
            class_id: 0,
            level: 10,
            known: &FxHashMap::default(),
            awakened: false,
        };
        let ids: Vec<i32> = data
            .available_skills(&learner, |id| if id == 5 { 0 } else { 99 })
            .iter()
            .map(|s| s.skill_id)
            .collect();
        assert_eq!(ids, [1]);
    }

    /// An awakened learner is offered only the class's own entries and its
    /// awakening-save skills — not the parent or common trees'.
    #[test]
    fn awakened_learners_see_only_their_own_tree_and_saved_skills() {
        let mut data = SkillTreeData::empty();
        data.insert_for_test(10, learn(100, 1, 1, 0));
        data.insert_for_test(1, learn(200, 1, 1, 0));
        data.insert_for_test(1, learn(300, 1, 1, 0));
        data.set_parent_for_test(10, 1);
        data.awakening_save.insert(10, FxHashSet::from_iter([300]));
        let known = FxHashMap::default();
        let ids = |awakened| {
            let learner = Learner {
                class_id: 10,
                level: 10,
                known: &known,
                awakened,
            };
            let mut v: Vec<i32> = data
                .available_skills(&learner, |_| 99)
                .iter()
                .map(|s| s.skill_id)
                .collect();
            v.sort();
            v
        };
        assert_eq!(ids(false), [100, 200, 300]);
        assert_eq!(ids(true), [100, 300]);
    }

    /// `getNextAvailableSkills`: from the lowest `getLevel` above the
    /// learner's, every next level, but nothing past `PLAYER_MAXIMUM_LEVEL`
    /// and nothing at all once no entry lies above them.
    #[test]
    fn next_available_skills_lists_the_levels_still_ahead() {
        let mut data = SkillTreeData::empty();
        data.insert_for_test(0, learn(91, 1, 5, 0));
        data.insert_for_test(0, learn(91, 2, 20, 0));
        data.insert_for_test(0, learn(92, 1, 40, 0));
        data.insert_for_test(0, learn(93, 1, 90, 0));
        let next = |level, known: &FxHashMap<i32, i32>| {
            let learner = Learner {
                class_id: 0,
                level,
                known,
                awakened: false,
            };
            let mut v: Vec<(i32, i32)> = data
                .next_available_skills(&learner, 86)
                .iter()
                .map(|s| (s.skill_id, s.skill_level))
                .collect();
            v.sort();
            v
        };
        // 91/2 needs 91/1 first; 93 is past the level cap.
        assert_eq!(next(10, &FxHashMap::default()), [(92, 1)]);
        assert_eq!(
            next(10, &FxHashMap::from_iter([(91, 1)])),
            [(91, 2), (92, 1)]
        );
        assert!(next(95, &FxHashMap::default()).is_empty());
    }

    /// The unlearn tail: a known skill whose entry (or level-1 entry) lists a
    /// `<removeSkill>` takes that id out of the offer.
    #[test]
    fn a_known_skills_remove_list_drops_the_offered_entry() {
        let mut data = SkillTreeData::empty();
        data.insert_for_test(
            0,
            SkillLearn {
                remove_skills: vec![(7, true)],
                ..learn(50, 1, 1, 0)
            },
        );
        data.insert_for_test(0, learn(50, 2, 1, 0));
        data.insert_for_test(0, learn(7, 1, 1, 0));
        data.insert_for_test(0, learn(8, 1, 1, 0));
        assert_eq!(
            avail(&data, 10, &FxHashMap::default()),
            [(7, 1), (8, 1), (50, 1)]
        );
        // Knowing 50 at level 2: its own entry has no list, so level 1's counts.
        assert_eq!(avail(&data, 10, &FxHashMap::from_iter([(50, 2)])), [(8, 1)]);
    }

    #[test]
    fn all_available_skills_returns_highest_reachable_level_per_skill() {
        let mut data = SkillTreeData::empty();
        data.insert_for_test(0, learn(91, 1, 5, 100));
        data.insert_for_test(0, learn(91, 2, 10, 200));
        data.insert_for_test(0, learn(91, 3, 20, 300));
        data.insert_for_test(0, learn(3, 1, 5, 50));
        let auto = SkillLearn {
            auto_get: true,
            ..learn(1000, 1, 1, 0)
        };
        data.insert_for_test(0, auto);

        // Level below any gate: nothing but the level-1 autoGet skill.
        let mut got: Vec<(i32, i32)> =
            data.all_available_skills(0, 1, &FxHashMap::default(), true, true);
        got.sort();
        assert_eq!(got, vec![(1000, 1)]);

        // At level 10, skill 91 jumps straight to its level-2 max (not 1), plus
        // skill 3 and the autoGet — all in one pass (Java's holder loop).
        let mut got: Vec<(i32, i32)> =
            data.all_available_skills(0, 10, &FxHashMap::default(), true, true);
        got.sort();
        assert_eq!(got, vec![(3, 1), (91, 2), (1000, 1)]);

        // Already knowing 91 at level 2 and the autoGet: only the still-missing
        // skill 3, and — at level 20 — 91's level-3 upgrade.
        let mut known = FxHashMap::default();
        known.insert(91, 2);
        known.insert(1000, 1);
        let mut got: Vec<(i32, i32)> = data.all_available_skills(0, 20, &known, true, true);
        got.sort();
        assert_eq!(got, vec![(3, 1), (91, 3)]);
    }

    #[test]
    fn delevel_skill_changes_downgrades_or_removes_past_the_grace() {
        let mut data = SkillTreeData::empty();
        // Skill 91: level 1 @ getLevel 20, level 2 @ getLevel 40.
        data.insert_for_test(0, learn(91, 1, 20, 100));
        data.insert_for_test(0, learn(91, 2, 40, 200));
        // Expertise (239): level 1 @ getLevel 20 — checked with no 9-lvl grace.
        data.insert_for_test(0, learn(EXPERTISE_SKILL_ID, 1, 20, 0));

        let known = |pairs: &[(i32, i32)]| pairs.iter().copied().collect::<FxHashMap<i32, i32>>();

        // Within the grace (skill-2 getLevel 40, level 31 ≥ 40-9): keep.
        assert!(
            data.delevel_skill_changes(0, 31, &known(&[(91, 2)]))
                .is_empty()
        );

        // Below grace for level 2 (30 < 40-9) but still fine for level 1
        // (30 ≥ 20-9): downgrade 91 to level 1.
        assert_eq!(
            data.delevel_skill_changes(0, 30, &known(&[(91, 2)])),
            vec![(91, Some(1))]
        );

        // Below grace even for level 1 (10 < 20-9): remove 91 entirely.
        assert_eq!(
            data.delevel_skill_changes(0, 10, &known(&[(91, 2)])),
            vec![(91, None)]
        );

        // Expertise has no grace: at level 19 (< 20)
        // it's removed, even though a 9-level grace would have kept it.
        assert_eq!(
            data.delevel_skill_changes(0, 19, &known(&[(EXPERTISE_SKILL_ID, 1)])),
            vec![(EXPERTISE_SKILL_ID, None)]
        );
        assert!(
            data.delevel_skill_changes(0, 20, &known(&[(EXPERTISE_SKILL_ID, 1)]))
                .is_empty()
        );

        // A skill not in this class tree is left untouched.
        assert!(
            data.delevel_skill_changes(0, 1, &known(&[(777, 5)]))
                .is_empty()
        );
    }

    /// `complete_entries` (Java `getCompleteClassSkillTree`) unions the class's
    /// own tree with every ancestor's (via `parentClassId`) and the common tree,
    /// so a query on a derived class reaches inherited + common skills.
    #[test]
    fn complete_entries_walk_parents_and_common() {
        let mut data = SkillTreeData::empty();
        // 3 (child) → 1 (parent) → 0 (grandparent); plus a common skill.
        data.insert_for_test(0, learn(10, 1, 5, 100)); // grandparent skill
        data.insert_for_test(1, learn(20, 1, 20, 100)); // parent skill
        data.insert_for_test(3, learn(30, 1, 40, 100)); // child skill
        data.set_parent_for_test(3, 1);
        data.set_parent_for_test(1, 0);
        data.common.push(learn(999, 1, 1, 0));

        let mut ids: Vec<i32> = data
            .all_available_skills(3, 40, &FxHashMap::default(), true, true)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        ids.sort();
        assert_eq!(
            ids,
            vec![10, 20, 30, 999],
            "child reaches parent + grandparent + common skills"
        );

        // The parent (class 1) reaches only its own + grandparent + common, not
        // the child's skill 30.
        let mut pids: Vec<i32> = data
            .all_available_skills(1, 40, &FxHashMap::default(), true, true)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        pids.sort();
        assert_eq!(pids, vec![10, 20, 999]);
    }

    /// The auto-learn path (`all_available_skills`) withholds book-gated skills
    /// unless `include_required_items`, and Divine Inspiration (1405) unless
    /// `include_divine_inspiration` — matching Java's `giveAvailableSkills` gates.
    #[test]
    fn all_available_skills_gates_item_and_divine_inspiration() {
        let mut data = SkillTreeData::empty();
        data.insert_for_test(0, learn(50, 1, 5, 100)); // ordinary skill
        data.insert_for_test(
            0,
            SkillLearn {
                required_items: vec![(8618, 1)],
                ..learn(60, 1, 5, 100)
            },
        ); // book-gated
        data.insert_for_test(0, learn(DIVINE_INSPIRATION_SKILL_ID, 1, 5, 100)); // Divine Inspiration

        let ids = |items: bool, di: bool| {
            let mut v: Vec<i32> = data
                .all_available_skills(0, 40, &FxHashMap::default(), items, di)
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            v.sort();
            v
        };
        // Dist config (both on): everything.
        assert_eq!(ids(true, true), vec![50, 60, DIVINE_INSPIRATION_SKILL_ID]);
        // No required items: drop the book-gated 60 (DI is also item-gated in the
        // real data, but here 1405 has no item child, so its own flag governs).
        assert_eq!(ids(false, true), vec![50, DIVINE_INSPIRATION_SKILL_ID]);
        // No Divine Inspiration: drop 1405.
        assert_eq!(ids(true, false), vec![50, 60]);
        // Neither: only the ordinary skill.
        assert_eq!(ids(false, false), vec![50]);
    }

    /// Each `<skillTree>` is filed by its `type` (one skill per type here), and
    /// a `<skill>` keeps its attributes and children.
    #[test]
    fn trees_are_filed_by_type() {
        let data = load_trees(
            "types",
            r#"<list>
                <skillTree type="classSkillTree"><skill skillId="1" skillLevel="1" /></skillTree>
                <skillTree type="classSkillTree" classId="7" parentClassId="4">
                    <skill skillId="2" skillLevel="3" skillName="Two" getLevel="40"
                        levelUpSp="5000" autoGet="true" learnedByNpc="true">
                        <item id="100" count="4" />
                        <preRequisiteSkill id="1" lvl="2" />
                        <removeSkill id="8" />
                        <removeSkill id="9" onlyReplaceByLearn="true" />
                        <race>ELF</race>
                        <residenceId>81</residenceId>
                        <socialClass>BARON</socialClass>
                    </skill>
                </skillTree>
                <skillTree type="transferSkillTree" classId="97">
                    <skill skillId="3" skillLevel="1" />
                </skillTree>
                <skillTree type="raceSkillTree" race="HUMAN">
                    <skill skillId="4" skillLevel="1" />
                </skillTree>
                <skillTree type="revelationSkillTree" subType="BASECLASS">
                    <skill skillId="5" skillLevel="1" />
                </skillTree>
                <skillTree type="revelationSkillTree" subType="DUALCLASS">
                    <skill skillId="6" skillLevel="1" />
                </skillTree>
                <skillTree type="fishingSkillTree"><skill skillId="7" skillLevel="1" /></skillTree>
                <skillTree type="transformSkillTree"><skill skillId="8" skillLevel="1" /></skillTree>
                <skillTree type="collectSkillTree"><skill skillId="9" skillLevel="1" /></skillTree>
                <skillTree type="subClassSkillTree"><skill skillId="10" skillLevel="1" /></skillTree>
                <skillTree type="abilitySkillTree">
                    <skill skillId="11" skillLevel="1" treeId="2" row="3" column="1" pointsRequired="8" />
                </skillTree>
                <skillTree type="alchemySkillTree"><skill skillId="12" skillLevel="1" /></skillTree>
                <skillTree type="dualClassSkillTree">
                    <skill skillId="13" skillLevel="1" getDualClassLevel="85" />
                </skillTree>
                <skillTree type="awakeningSaveSkillTree" classId="148">
                    <skill skillId="14" skillLevel="1" />
                </skillTree>
                <skillTree type="heroSkillTree"><skill skillId="15" skillLevel="1" /></skillTree>
                <skillTree type="nobleSkillTree"><skill skillId="16" skillLevel="1" /></skillTree>
                <skillTree type="gameMasterSkillTree"><skill skillId="17" skillLevel="1" /></skillTree>
                <skillTree type="gameMasterAuraSkillTree">
                    <skill skillId="18" skillLevel="1" />
                </skillTree>
                <skillTree type="pledgeSkillTree"><skill skillId="19" skillLevel="1" /></skillTree>
            </list>"#,
        );

        let ids = |tree: &[SkillLearn]| tree.iter().map(|l| l.skill_id).collect::<Vec<_>>();
        for (tree, got, want) in [
            ("common", ids(&data.common), 1),
            ("class 7", ids(&data.trees[&7]), 2),
            ("transfer 97", ids(&data.transfer[&97]), 3),
            ("race", ids(data.race_skill_tree(Race::Human.ordinal())), 4),
            ("base revelation", ids(data.all_revelation(false)), 5),
            ("dual revelation", ids(data.all_revelation(true)), 6),
            ("fishing", ids(&data.fishing), 7),
            ("transform", ids(&data.transform), 8),
            ("collect", ids(&data.collect), 9),
            ("sub-class", ids(&data.sub_class), 10),
            ("ability", ids(&data.ability), 11),
            ("alchemy", ids(&data.alchemy), 12),
            ("dual class", ids(&data.dual_class), 13),
        ] {
            assert_eq!(got, [want], "the {tree} tree");
        }
        assert_eq!(data.awakening_save[&148], FxHashSet::from_iter([14]));
        assert_eq!(data.hero_skills(), [(15, 1)]);
        assert_eq!(data.noble_skills(), [(16, 1)]);
        assert_eq!(data.gm_skills(false), [(17, 1)]);
        assert_eq!(data.gm_skills(true), [(18, 1)]);

        assert_eq!(data.parent_class(7), Some(4));
        assert_eq!(
            data.remove_skill_cache[&7],
            FxHashSet::from_iter([8]),
            "an onlyReplaceByLearn removal stays out of the cache"
        );

        let learn = &data.trees[&7][0];
        assert_eq!((learn.skill_level, learn.name.as_str()), (3, "Two"));
        assert_eq!((learn.get_level, learn.level_up_sp), (40, 5000));
        assert!(learn.auto_get && learn.learned_by_npc && !learn.learned_by_fs);
        assert!(learn.requires_item());
        assert_eq!(learn.required_items, [(100, 4)]);
        assert_eq!(learn.pre_req_skills, [(1, 2)]);
        assert_eq!(learn.remove_skills, [(8, false), (9, true)]);
        assert_eq!(learn.races, [Race::Elf]);
        assert_eq!(learn.residence_ids, [81]);
        assert_eq!(learn.social_class.as_deref(), Some("BARON"));

        let ability = &data.ability[0];
        assert_eq!(
            (
                ability.tree_id,
                ability.row,
                ability.column,
                ability.points_required
            ),
            (2, 3, 1, 8)
        );
        assert_eq!(data.dual_class[0].get_dual_class_level, 85);
    }

    /// `getAvailableAutoGetSkills`: an awakened learner takes the race tree
    /// and, of the autoGet entries it does not know, only its own class's
    /// (at the skill's highest level) or the awakening-save list's; an
    /// entry's races bind; a known skill's `<removeSkill>` drops the entry.
    #[test]
    fn auto_get_filters_for_an_awakened_learner() {
        let auto = |id: i32, level: i32| SkillLearn {
            auto_get: true,
            ..learn(id, level, 1, 0)
        };
        let human = Race::Human.ordinal();
        let mut data = SkillTreeData::empty();
        data.set_parent_for_test(148, 90);
        data.insert_for_test(90, auto(10, 1)); // an ancestor's
        data.insert_for_test(90, auto(11, 1)); // an ancestor's, saved
        data.insert_for_test(90, auto(12, 1)); // an ancestor's, known at 1
        data.insert_for_test(90, auto(12, 2));
        data.insert_for_test(148, auto(20, 1)); // its own
        data.insert_for_test(
            148,
            SkillLearn {
                races: vec![Race::Elf],
                ..auto(21, 1)
            },
        );
        data.insert_for_test(148, auto(22, 1)); // removed by a known skill
        data.insert_for_test(
            148,
            SkillLearn {
                remove_skills: vec![(22, false)],
                ..learn(30, 1, 1, 0)
            },
        );
        data.awakening_save.entry(148).or_default().insert(11);
        data.race_trees.insert(human, vec![learn(40, 1, 85, 0)]);

        let ids = |class_id: i32, awakened: bool, known: &[(i32, i32)]| {
            let known: FxHashMap<i32, i32> = known.iter().copied().collect();
            let learner = Learner {
                class_id,
                level: 85,
                known: &known,
                awakened,
            };
            let mut ids: Vec<(i32, i32)> = data
                .auto_get_skills(&learner, human, |id| if id == 12 { 2 } else { 1 })
                .iter()
                .map(|s| (s.skill_id, s.skill_level))
                .collect();
            ids.sort();
            ids
        };
        assert_eq!(
            ids(148, true, &[(12, 1), (30, 1)]),
            vec![(11, 1), (12, 2), (20, 1), (40, 1)]
        );
        assert_eq!(
            ids(148, true, &[(40, 1)]),
            vec![(11, 1), (20, 1), (22, 1)],
            "a known race skill is not offered; unknown 12 is an ancestor's"
        );
        assert_eq!(
            ids(90, false, &[]),
            vec![(10, 1), (11, 1), (12, 1), (12, 2)]
        );
        assert!(ids(7, false, &[]).is_empty(), "no tree, nothing");
    }
}
