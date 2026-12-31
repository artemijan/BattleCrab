use rustc_hash::FxHashMap;

use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

const CUBICS_DIR: &str = "data/stats/cubics";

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
pub enum CubicTargetType {
    #[default]
    Target,
    BySkill,
    Heal,
    Master,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CubicSkill {
    pub skill_id: i32,
    pub skill_level: i32,
    /// Rolled after the skill is chosen, so it gates the cast, not the choice.
    pub success_rate: i32,
    /// Cumulative weight for choosing among a cubic's skills; absent means 100,
    /// so a lone skill always wins.
    pub trigger_rate: i32,
    pub can_use_on_static_objects: bool,
    pub target_type: Option<CubicTargetType>,
    pub target_debuff: bool,
    pub hp_condition: Option<HpCondition>,
    pub range: Option<i32>,
    pub health_percent: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct HpCondition {
    pub percent: i32,
    pub greater: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CubicTemplate {
    pub id: i32,
    pub level: i32,
    pub slot: i32,
    pub duration: i32,
    pub delay: i32,
    /// 0 means unlimited.
    pub max_count: i32,
    pub power: f64,
    pub target_type: CubicTargetType,
    pub skills: Vec<CubicSkill>,
    pub hp_condition: Option<HpCondition>,
    pub range: Option<i32>,
    /// A condition on the target's HP share, not the owner's.
    pub health_percent: Option<(i32, i32)>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct CubicData {
    by_key: FxHashMap<(i32, i32), CubicTemplate>,
}

impl CubicData {
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn get(&self, id: i32, level: i32) -> Option<&CubicTemplate> {
        self.by_key.get(&(id, level))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }

    pub fn insert_for_test(&mut self, t: CubicTemplate) {
        self.by_key.insert((t.id, t.level), t);
    }

    pub fn load_from(base: &str) -> Self {
        let dir = std::path::Path::new(base).join(CUBICS_DIR);
        let mut out = Self::default();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            info!("cubic data: {} not found, no cubics loaded", dir.display());
            return out;
        };
        let mut files: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "xml"))
            .collect();
        files.sort();
        for f in files {
            out.load_file(&f);
        }
        info!("cubic data: {} templates", out.by_key.len());
        out
    }

    fn load_file(&mut self, path: &std::path::Path) {
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        self.parse_str(&text);
    }

    fn parse_str(&mut self, text: &str) {
        let mut reader = Reader::from_str(text);
        reader.config_mut().trim_text(true);
        let mut buf = Vec::new();
        let mut cur: Option<CubicTemplate> = None;
        let mut in_skill = false;

        loop {
            let event = reader.read_event_into(&mut buf);
            let opens = matches!(event, Ok(Event::Start(_)));
            match event {
                Ok(Event::Start(e) | Event::Empty(e)) => {
                    let name = e.name();
                    let tag = name.as_ref().to_string();
                    let attr = |key: &str| super::xml::attr_str(&e, key);
                    match tag.as_str() {
                        "cubic" => {
                            let mut t = CubicTemplate {
                                id: attr("id").and_then(|v| v.parse().ok()).unwrap_or(0),
                                level: attr("level").and_then(|v| v.parse().ok()).unwrap_or(1),
                                slot: attr("slot").and_then(|v| v.parse().ok()).unwrap_or(1),
                                duration: attr("duration")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(0),
                                delay: attr("delay").and_then(|v| v.parse().ok()).unwrap_or(0),
                                max_count: attr("maxCount")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(0),
                                power: attr("power").and_then(|v| v.parse().ok()).unwrap_or(0.0),
                                target_type: attr("targetType")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or_default(),
                                ..Default::default()
                            };
                            if matches!(reader.read_event_into(&mut Vec::new()), Ok(Event::Eof)) {
                                self.by_key.insert((t.id, t.level), std::mem::take(&mut t));
                                break;
                            }
                            cur = Some(t);
                        }
                        "skill" => {
                            if let Some(t) = cur.as_mut() {
                                t.skills.push(CubicSkill {
                                    skill_id: attr("id").and_then(|v| v.parse().ok()).unwrap_or(0),
                                    skill_level: attr("level")
                                        .and_then(|v| v.parse().ok())
                                        .unwrap_or(1),
                                    success_rate: attr("successRate")
                                        .and_then(|v| v.parse().ok())
                                        .unwrap_or(100),
                                    trigger_rate: attr("triggerRate")
                                        .and_then(|v| v.parse().ok())
                                        .unwrap_or(100),
                                    can_use_on_static_objects: attr("canUseOnStaticObjects")
                                        .is_some_and(|v| v == "true"),
                                    target_type: attr("target")
                                        .map(|v| v.parse().unwrap_or_default()),
                                    target_debuff: attr("targetDebuff")
                                        .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                                    ..Default::default()
                                });
                                in_skill = opens;
                            }
                        }
                        "hp" | "range" | "healthPercent" => {
                            if let Some(t) = cur.as_mut() {
                                let (hp, range, health) = match t.skills.last_mut() {
                                    Some(s) if in_skill => {
                                        (&mut s.hp_condition, &mut s.range, &mut s.health_percent)
                                    }
                                    _ => (&mut t.hp_condition, &mut t.range, &mut t.health_percent),
                                };
                                match tag.as_str() {
                                    "hp" => {
                                        *hp = Some(HpCondition {
                                            percent: attr("percent")
                                                .and_then(|v| v.parse().ok())
                                                .unwrap_or(0),
                                            greater: attr("type").is_none_or(|v| v != "LESSER"),
                                        });
                                    }
                                    "range" => *range = attr("value").and_then(|v| v.parse().ok()),
                                    _ => {
                                        let min =
                                            attr("min").and_then(|v| v.parse().ok()).unwrap_or(0);
                                        let max =
                                            attr("max").and_then(|v| v.parse().ok()).unwrap_or(100);
                                        *health = Some((min, max));
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::End(e)) => match e.name().as_ref() {
                    "cubic" => {
                        if let Some(t) = cur.take() {
                            self.by_key.insert((t.id, t.level), t);
                        }
                    }
                    "skill" => in_skill = false,
                    _ => {}
                },
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(content: &str) -> CubicData {
        crate::xml::parsed(CubicData::parse_str, content)
    }

    #[test]
    fn a_cubic_takes_its_attributes_or_their_defaults() {
        let data = parse(
            r#"<list>
            <cubic id="1" level="2" slot="3" duration="900" delay="10" maxCount="30" power="282.5" targetType="HEAL">
                <conditions>
                    <hp type="GREATER" percent="33" /><range value="1000" /><healthPercent min="5" />
                </conditions>
                <skills><skill id="70" level="4" successRate="12" canUseOnStaticObjects="true" /></skills>
            </cubic>
            <cubic id="2">
                <conditions><hp type="LESSER" percent="50" /></conditions>
                <skills><skill id="71" /></skills>
            </cubic>
            </list>"#,
        );
        let full = data.get(1, 2).unwrap();
        assert_eq!((full.slot, full.duration, full.delay), (3, 900, 10));
        assert_eq!((full.max_count, full.power), (30, 282.5));
        assert_eq!(full.target_type, CubicTargetType::Heal);
        assert_eq!(full.range, Some(1000));
        assert_eq!(full.health_percent, Some((5, 100)));
        assert!(
            full.hp_condition
                .is_some_and(|c| c.greater && c.percent == 33)
        );
        let skill = &full.skills[0];
        assert_eq!((skill.skill_id, skill.skill_level), (70, 4));
        assert_eq!(skill.success_rate, 12);
        assert!(skill.can_use_on_static_objects);

        let bare = data.get(2, 1).expect("level 1 by default");
        assert_eq!(bare.target_type, CubicTargetType::Target);
        assert_eq!(bare.max_count, 0, "no limit");
        assert!(bare.hp_condition.is_some_and(|c| !c.greater));
        assert_eq!(
            (bare.skills[0].success_rate, bare.skills[0].trigger_rate),
            (100, 100),
            "a lone skill with no triggerRate must still win the roll"
        );
        assert!(data.get(1, 1).is_none());
    }

    #[test]
    fn skill_targets_and_conditions_stay_on_the_skill() {
        let data = parse(
            r#"<list><cubic id="1" level="1" targetType="BY_SKILL">
            <skills>
                <skill id="70" triggerRate="30" target="TARGET">
                    <conditions>
                        <hp type="GREATER" percent="30" /><range value="600" />
                        <healthPercent min="60" max="90" />
                    </conditions>
                </skill>
                <skill id="71" triggerRate="70" target="MASTER" targetDebuff="true" />
            </skills>
            <conditions><range value="1000" /></conditions>
            </cubic></list>"#,
        );
        let cubic = data.get(1, 1).unwrap();
        assert_eq!(cubic.target_type, CubicTargetType::BySkill);
        assert_eq!(cubic.range, Some(1000), "after the skills, the cubic's own");
        assert!(cubic.hp_condition.is_none() && cubic.health_percent.is_none());

        let [strike, cure] = cubic.skills.as_slice() else {
            panic!("two skills, got {}", cubic.skills.len());
        };
        assert_eq!((strike.trigger_rate, cure.trigger_rate), (30, 70));
        assert_eq!(strike.target_type, Some(CubicTargetType::Target));
        assert_eq!(cure.target_type, Some(CubicTargetType::Master));
        assert!(!strike.target_debuff && cure.target_debuff);
        assert!(
            strike
                .hp_condition
                .is_some_and(|c| c.greater && c.percent == 30)
        );
        assert_eq!(strike.range, Some(600));
        assert_eq!(strike.health_percent, Some((60, 90)));
        assert!(cure.hp_condition.is_none() && cure.range.is_none());
        assert_eq!(cure.health_percent, None);
    }
}
