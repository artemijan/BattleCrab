use rustc_hash::{FxHashMap, FxHashSet};

use crate::xml::attr_str as attr;
use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

pub const TRANSFORM_DIR: &str = "data/stats/transformations";

/// `COMBAT` and `MODE_CHANGE` let the equipped weapon overwrite the transform's
/// `<base>` values; every other type keeps the transform's.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum TransformKind {
    Combat,
    ModeChange,
    NonCombat,
    RidingMode,
    PureStat,
    Flying,
    Cursed,
    #[default]
    Unknown,
}

impl TransformKind {
    #[must_use]
    pub fn weapon_overrides_base(self) -> bool {
        matches!(self, Self::Combat | Self::ModeChange)
    }

    /// A stance keeps the class template's values, so its `<moving>` speeds are
    /// not used.
    #[must_use]
    pub fn is_stance(self) -> bool {
        matches!(self, Self::ModeChange)
    }
}

/// An absent attribute is `None` (no override): a 0 would replace the weapon's
/// or class's value.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TransformBase {
    pub attack_range: Option<f64>,
    pub attack_speed: Option<f64>,
    pub crit_rate: Option<f64>,
    pub p_atk: Option<f64>,
    pub m_atk: Option<f64>,
    pub random_damage: Option<f64>,
    pub attack_type: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct TransformTemplate {
    pub collision_radius: f64,
    pub collision_height: f64,
    pub run_spd: Option<f64>,
    pub walk_spd: Option<f64>,
    #[serde(default)]
    pub swim_run_spd: Option<f64>,
    #[serde(default)]
    pub swim_walk_spd: Option<f64>,
    pub skills: Vec<(i32, i32)>,
    /// (id, level, minLevel): granted once the player reaches `minLevel`, on
    /// transform or on a later level-up.
    #[serde(default)]
    pub additional_skills: Vec<(i32, i32, i32)>,
    pub base: Option<TransformBase>,
    pub actions: Vec<i32>,
    /// (item id, allowed): the allowed ones form the inventory whitelist, the
    /// others the blacklist.
    #[serde(default)]
    pub items: Vec<(i32, bool)>,
    /// Keyed by `PaperdollSlot as usize`: what an occupied slot takes off the
    /// base pDef/mDef while transformed, in place of the class template's.
    #[serde(default)]
    pub base_def_by_slot: FxHashMap<usize, i32>,
    #[serde(default)]
    pub level_mods: FxHashMap<i32, f64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per boolean of a `<transform>`"
)]
pub struct Transform {
    pub id: i32,
    pub display_id: i32,
    pub flying: bool,
    pub riding: bool,
    /// Entering water cancels a transform that cannot swim.
    pub can_swim: bool,
    pub combat: bool,
    pub can_attack: bool,
    /// `false` keeps the character's own model.
    pub visual: bool,
    pub kind: TransformKind,
    pub male: TransformTemplate,
    pub female: TransformTemplate,
}

impl TransformTemplate {
    /// A later row for the same skill id overrides an earlier one.
    pub fn skills_at(&self, level: i32) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.skills.iter().copied().chain(
            self.additional_skills
                .iter()
                .filter(move |&&(_, _, min_level)| level >= min_level)
                .map(|&(id, skill_level, _)| (id, skill_level)),
        )
    }

    pub fn all_skill_ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.skills
            .iter()
            .map(|&(id, _)| id)
            .chain(self.additional_skills.iter().map(|&(id, _, _)| id))
    }
}

impl Transform {
    #[must_use]
    pub fn template(&self, is_female: bool) -> &TransformTemplate {
        if is_female { &self.female } else { &self.male }
    }

    /// `None` for a stance, which keeps `(level + 89) / 100`; 1 for a level
    /// without a row.
    #[must_use]
    pub fn level_mod(&self, is_female: bool, level: i32) -> Option<f64> {
        if self.kind.is_stance() {
            return None;
        }
        Some(
            self.template(is_female)
                .level_mods
                .get(&level)
                .copied()
                .unwrap_or(1.0),
        )
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct TransformData {
    by_id: FxHashMap<i32, Transform>,
    /// Every skill id a transform grants, minus the learnable ones after
    /// [`Self::forget_learnable`]. Transform skills are session-only and never
    /// saved.
    skill_ids: FxHashSet<i32>,
}

impl TransformData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut by_id = FxHashMap::default();
        {
            for path in crate::xml::xml_files_in(format!("{file_path}{TRANSFORM_DIR}")) {
                if let Ok(content) = std::fs::read_to_string(&path)
                    && let Some(t) = parse(&content)
                {
                    by_id.insert(t.id, t);
                }
            }
        }
        info!("TransformData: Loaded {} transforms.", by_id.len());
        Self::from_transforms(by_id)
    }

    fn from_transforms(by_id: FxHashMap<i32, Transform>) -> Self {
        let skill_ids = by_id
            .values()
            .flat_map(|t: &Transform| t.male.all_skill_ids().chain(t.female.all_skill_ids()))
            .collect();
        Self { by_id, skill_ids }
    }

    #[must_use]
    pub fn empty() -> Self {
        Self {
            by_id: FxHashMap::default(),
            skill_ids: FxHashSet::default(),
        }
    }

    #[must_use]
    pub fn get(&self, id: i32) -> Option<&Transform> {
        self.by_id.get(&id)
    }

    /// # Panics
    ///
    /// When `xml` is not a transform.
    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_xml_for_test(&mut self, xml: &str) {
        let t = parse(xml).expect("test transform parses");
        self.by_id.insert(t.id, t);
    }

    /// Drops the ids a skill tree teaches: filtering those from saves and
    /// logins would take away a learned skill. Run once at load, when the skill
    /// trees exist.
    pub fn forget_learnable(&mut self, learnable: &std::collections::BTreeSet<i32>) {
        self.skill_ids.retain(|id| !learnable.contains(id));
    }

    /// Transform-only skills must never reach `character_skills`: a leaked row
    /// re-applies its passives on every login with no transform behind it.
    #[must_use]
    pub fn is_transform_skill(&self, id: i32) -> bool {
        self.skill_ids.contains(&id)
    }

    #[must_use]
    pub fn level_mod(&self, transform_id: i32, is_female: bool, level: i32) -> f64 {
        (transform_id != 0)
            .then(|| self.get(transform_id))
            .flatten()
            .and_then(|tf| tf.level_mod(is_female, level))
            .unwrap_or((f64::from(level) + 89.0) / 100.0)
    }
}

fn parse(content: &str) -> Option<Transform> {
    let mut reader = Reader::from_str(content);
    let mut id = None;
    let mut flying = false;
    let mut riding = false;
    let mut combat = false;
    let mut can_swim = false;
    let mut can_attack = true;
    let mut visual = true;
    let mut kind = TransformKind::Unknown;
    let mut male = TransformTemplate::default();
    let mut female = TransformTemplate::default();
    // 0 = male, 1 = female.
    let mut gender = 0usize;
    let mut in_skills = false;
    let mut in_actions = false;
    let mut in_items = false;
    let mut in_additional = false;

    let handle =
        |e: &quick_xml::events::BytesStart, tmpl: &mut TransformTemplate, in_skills: &mut bool| {
            match e.name().as_ref() {
                "base" => {
                    let num = |k: &str| attr(e, k).and_then(|s| s.trim().parse::<f64>().ok());
                    tmpl.base = Some(TransformBase {
                        attack_range: num("range"),
                        attack_speed: num("attackSpeed"),
                        crit_rate: num("critRate"),
                        p_atk: num("pAtk"),
                        m_atk: num("mAtk"),
                        random_damage: num("randomDamage"),
                        attack_type: attr(e, "attackType"),
                    });
                }
                "defense" | "magicDefense" => {
                    for key in [
                        "chest",
                        "legs",
                        "head",
                        "feet",
                        "gloves",
                        "underwear",
                        "cloak",
                        "rear",
                        "lear",
                        "rfinger",
                        "lfinger",
                        "neck",
                    ] {
                        if let (Some(v), Some(slot)) = (
                            attr(e, key).and_then(|s| s.trim().parse().ok()),
                            crate::player_template::def_slot_index(key),
                        ) {
                            tmpl.base_def_by_slot.insert(slot, v);
                        }
                    }
                }
                "level" => {
                    if let (Some(lvl), Some(m)) = (
                        attr(e, "val").and_then(|s| s.trim().parse().ok()),
                        attr(e, "levelMod").and_then(|s| s.trim().parse().ok()),
                    ) {
                        tmpl.level_mods.insert(lvl, m);
                    }
                }
                "collision" => {
                    if let Some(r) = attr(e, "radius").and_then(|s| s.parse().ok()) {
                        tmpl.collision_radius = r;
                    }
                    if let Some(h) = attr(e, "height").and_then(|s| s.parse().ok()) {
                        tmpl.collision_height = h;
                    }
                }
                "moving" => {
                    tmpl.run_spd = attr(e, "run").and_then(|s| s.parse().ok());
                    tmpl.walk_spd = attr(e, "walk").and_then(|s| s.parse().ok());
                    tmpl.swim_run_spd = attr(e, "waterRun").and_then(|s| s.parse().ok());
                    tmpl.swim_walk_spd = attr(e, "waterWalk").and_then(|s| s.parse().ok());
                }
                "skills" => *in_skills = true,
                "skill" if *in_skills => {
                    if let (Some(sid), level) = (
                        attr(e, "id").and_then(|s| s.parse().ok()),
                        attr(e, "level").and_then(|s| s.parse().ok()).unwrap_or(1),
                    ) {
                        tmpl.skills.push((sid, level));
                    }
                }
                _ => {}
            }
        };

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => match e.name().as_ref() {
                "transform" => {
                    id = attr(&e, "id").and_then(|s| s.parse().ok());
                    kind = attr(&e, "type")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or_default();
                    flying = kind == TransformKind::Flying;
                    riding = kind == TransformKind::RidingMode;
                    combat = kind == TransformKind::Combat;
                    can_swim = attr(&e, "can_swim").as_deref() == Some("1");
                    can_attack = attr(&e, "normal_attackable")
                        .is_none_or(|v| v.trim().parse::<i32>().ok() == Some(1));
                    visual = attr(&e, "is_visual")
                        .is_none_or(|v| v.trim().parse::<i32>().ok() == Some(1));
                }
                "Male" => {
                    gender = 0;
                    in_skills = false;
                }
                "Female" => {
                    gender = 1;
                    in_skills = false;
                }
                "actions" => in_actions = true,
                "items" => in_items = true,
                "additionalSkills" => in_additional = true,
                "skill" if in_additional => {
                    let tmpl = if gender == 0 { &mut male } else { &mut female };
                    let num = |k: &str| attr(&e, k).and_then(|s| s.trim().parse::<i32>().ok());
                    if let (Some(skill_id), Some(level), Some(min_level)) =
                        (num("id"), num("level"), num("minLevel"))
                    {
                        tmpl.additional_skills.push((skill_id, level, min_level));
                    }
                }
                "item" if in_items => {
                    let tmpl = if gender == 0 { &mut male } else { &mut female };
                    if let Some(item_id) = attr(&e, "id").and_then(|s| s.parse().ok()) {
                        let allowed = attr(&e, "allowed").as_deref() == Some("true");
                        tmpl.items.push((item_id, allowed));
                    }
                }
                _ => {
                    let tmpl = if gender == 0 { &mut male } else { &mut female };
                    handle(&e, tmpl, &mut in_skills);
                }
            },
            Ok(Event::Text(t)) if in_actions => {
                let tmpl = if gender == 0 { &mut male } else { &mut female };
                tmpl.actions
                    .extend(t.split_whitespace().filter_map(|s| s.parse::<i32>().ok()));
            }
            Ok(Event::End(e)) if e.name().as_ref() == "actions" => in_actions = false,
            Ok(Event::End(e)) if e.name().as_ref() == "items" => in_items = false,
            Ok(Event::End(e)) if e.name().as_ref() == "additionalSkills" => in_additional = false,
            Ok(Event::End(e)) if e.name().as_ref() == "skills" => in_skills = false,
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let id = id?;
    Some(Transform {
        id,
        display_id: id,
        flying,
        riding,
        combat,
        can_attack,
        visual,
        kind,
        can_swim,
        male,
        female,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_and_base_parse_per_gender() {
        let xml = r#"
        <list>
          <transform id="4242" type="NON_COMBAT" can_swim="0">
            <Male>
              <common>
                <base range="20" attackSpeed="300" attackType="SWORD"
                      critRate="5" mAtk="7" pAtk="9" randomDamage="10" />
                <collision radius="5" height="4.5" />
              </common>
              <actions>1 2 3</actions>
            </Male>
            <Female>
              <common>
                <base range="21" attackSpeed="301" attackType="FIST"
                      critRate="6" mAtk="8" pAtk="10" randomDamage="11" />
                <collision radius="6" height="5.5" />
              </common>
              <actions>7 8 9 10</actions>
            </Female>
          </transform>
        </list>"#;
        let t = parse(xml).expect("parses");
        assert_eq!(t.kind, TransformKind::NonCombat);
        assert!(!t.kind.weapon_overrides_base(), "NON_COMBAT keeps its base");

        assert_eq!(t.male.actions, vec![1, 2, 3]);
        assert_eq!(
            t.female.actions,
            vec![7, 8, 9, 10],
            "the female block gets its own list, not the male one"
        );

        let m = t.male.base.as_ref().expect("male <base>");
        assert_eq!(m.p_atk, Some(9.0));
        assert_eq!(m.m_atk, Some(7.0));
        assert_eq!(m.crit_rate, Some(5.0));
        assert_eq!(m.attack_speed, Some(300.0));
        assert_eq!(m.attack_range, Some(20.0));
        assert_eq!(m.random_damage, Some(10.0));
        assert_eq!(m.attack_type.as_deref(), Some("SWORD"));

        let f = t.female.base.as_ref().expect("female <base>");
        assert_eq!(f.p_atk, Some(10.0), "female base is the female block's");
        assert_eq!(f.attack_type.as_deref(), Some("FIST"));
    }

    #[test]
    fn is_visual_defaults_on_and_reads_zero_as_off() {
        let visual = parse(r#"<list><transform id="1" type="COMBAT"><Male/></transform></list>"#)
            .expect("parses");
        assert!(visual.visual);
        let hidden = parse(
            r#"<list><transform id="312" type="MODE_CHANGE" is_visual="0"><Male/></transform></list>"#,
        )
        .expect("parses");
        assert!(!hidden.visual);
    }

    #[test]
    fn items_parse_per_gender() {
        let xml = r#"
        <list>
          <transform id="4243" type="COMBAT">
            <Male>
              <items>
                <item id="57" allowed="true" />
                <item id="1463" />
              </items>
            </Male>
            <Female>
              <items>
                <item id="1835" allowed="false" />
              </items>
            </Female>
          </transform>
        </list>"#;
        let t = parse(xml).expect("parses");
        assert_eq!(t.male.items, vec![(57, true), (1463, false)]);
        assert_eq!(t.female.items, vec![(1835, false)]);
    }

    #[test]
    fn a_template_without_base_reports_none() {
        let xml = r#"
        <list>
          <transform id="4243" type="COMBAT">
            <Male><common><collision radius="5" height="4.5" /></common></Male>
          </transform>
        </list>"#;
        let t = parse(xml).expect("parses");
        assert!(t.male.base.is_none(), "absent <base> stays None");
        assert!(t.male.actions.is_empty(), "absent <actions> stays empty");
        assert!(t.kind.weapon_overrides_base(), "COMBAT lets the weapon win");
    }
    fn transforms(files: &[&str]) -> TransformData {
        TransformData::from_transforms(
            files
                .iter()
                .map(|xml| parse(xml).expect("parses"))
                .map(|t| (t.id, t))
                .collect(),
        )
    }

    #[test]
    fn transform_levels_and_slot_defence() {
        use crate::model::inventory::PaperdollSlot;
        let data = transforms(&[
            r#"<list><transform id="1" type="COMBAT">
                <Male>
                    <common><defense chest="31" /><magicDefense neck="13" /></common>
                    <levels><level val="21" levelMod="2.5" /></levels>
                </Male>
                <Female />
            </transform></list>"#,
            r#"<list><transform id="2" type="MODE_CHANGE">
                <Male><levels><level val="21" levelMod="2.5" /></levels></Male>
            </transform></list>"#,
        ]);
        assert_eq!(data.level_mod(1, false, 21), 2.5);
        assert_eq!(data.level_mod(1, false, 31), 1.0, "no row for the level");
        assert_eq!(
            data.level_mod(1, true, 21),
            1.0,
            "the female block has none"
        );
        assert_eq!(data.level_mod(2, false, 21), 1.1, "a stance");
        assert_eq!(data.level_mod(0, false, 21), 1.1, "not transformed");

        let male = data.get(1).unwrap().template(false);
        let slot = |s: PaperdollSlot| male.base_def_by_slot.get(&(s as usize)).copied();
        assert_eq!(slot(PaperdollSlot::Chest), Some(31));
        assert_eq!(slot(PaperdollSlot::Neck), Some(13));
        assert_eq!(slot(PaperdollSlot::Legs), None);
    }

    #[test]
    fn additional_skills_and_normal_attackable_load() {
        let mut data = transforms(&[
            r#"<list><transform id="1" type="MODE_CHANGE">
                <Male>
                    <skills><skill id="28" level="18" /></skills>
                    <additionalSkills>
                        <skill id="28" level="19" minLevel="44" />
                        <skill id="957" level="1" minLevel="85" />
                    </additionalSkills>
                </Male>
                <Female><skills><skill id="30" level="1" /></skills></Female>
            </transform></list>"#,
            r#"<list><transform id="2" type="NON_COMBAT" normal_attackable="0"><Male /></transform></list>"#,
        ]);
        assert!(data.get(1).unwrap().can_attack);
        assert!(!data.get(2).unwrap().can_attack);

        let male = data.get(1).unwrap().template(false);
        let at = |level: i32| male.skills_at(level).collect::<Vec<_>>();
        assert_eq!(at(43), [(28, 18)]);
        assert_eq!(at(44), [(28, 18), (28, 19)]);
        assert_eq!(at(85), [(28, 18), (28, 19), (957, 1)]);

        for id in [28, 30, 957] {
            assert!(data.is_transform_skill(id), "skill {id}");
        }
        data.forget_learnable(&std::collections::BTreeSet::from([28]));
        assert!(!data.is_transform_skill(28), "a tree teaches it");
        assert!(data.is_transform_skill(957));
    }
}
