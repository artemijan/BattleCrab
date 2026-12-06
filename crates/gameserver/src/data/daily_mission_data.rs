//! Port of `data/xml/DailyMissionData`: `data/DailyMission.xml`, the clan
//! mission rewards (`<reward id requiredCompletion isOneTime isMainClassOnly
//! isDualClassOnly isDisplayedWhenNotAvailable dailyReset>` with `<handler
//! name>` params, `<items>` and `<classId>` restrictions).
//!
//! Java files each reward under its id in a `LinkedHashMap<id, List>` and
//! flattens the lists in id order of first appearance; [`DailyMissionData`]
//! keeps the same order.
//!
//! Only the `level` handler is ported. The shipped file uses no other, so the
//! nine others Java registers (`loginweekend`, `loginmonth`, `quest`,
//! `olympiad`, `siege`, `ceremonyofchaos`, `boss`, `fishing`, `joinclan`) are
//! unreachable on this dist. A reward naming one of them loads as having no
//! handler, as an unregistered name does in Java.

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const DAILY_MISSION_FILE: &str = "data/DailyMission.xml";

/// The handler a reward names, as far as the port knows it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MissionHandler {
    /// `LevelDailyMissionHandler`: reach `minLevel`.
    Level,
    /// No handler (none named, or one the port doesn't have).
    None,
}

/// Java `DailyMissionDataHolder`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct DailyMission {
    pub id: i32,
    pub required_completions: i32,
    /// `(item id, count)`; -200 is clan reputation and -300 fame
    /// (`SpecialItemType`).
    pub rewards: Vec<(i32, i64)>,
    /// `<classId>` restrictions; empty for none.
    pub class_restriction: Vec<i32>,
    pub handler: MissionHandler,
    /// The handler's `minLevel` param (0 when absent, as `getInt(…, 0)`).
    pub min_level: i32,
    /// Java reads `dailyReset` and never uses it.
    pub daily_reset: bool,
    pub is_one_time: bool,
    pub is_main_class_only: bool,
    pub is_dual_class_only: bool,
    pub is_displayed_when_not_available: bool,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct DailyMissionData {
    missions: Vec<DailyMission>,
}

fn attr_bool(e: &quick_xml::events::BytesStart, key: &str, default: bool) -> bool {
    xml::attr_str(e, key).map_or(default, |v| v.eq_ignore_ascii_case("true"))
}

impl DailyMissionData {
    pub fn load_from(file_path: &str) -> Self {
        let full_path = format!("{file_path}{DAILY_MISSION_FILE}");
        let content = std::fs::read_to_string(&full_path).unwrap_or_else(|e| {
            let cwd = std::env::current_dir().unwrap();
            panic!("DailyMissionData: cannot read {full_path}: {e}, CWD: {cwd:?}")
        });
        Self::parse(&content)
    }

    fn parse(content: &str) -> Self {
        let mut by_id: Vec<(i32, Vec<DailyMission>)> = Vec::new();
        let mut cur: Option<DailyMission> = None;
        // The element whose text is being read: a `<param name>` or `<classId>`.
        enum Text {
            Param(String),
            ClassId,
        }
        let mut text: Option<Text> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                    "reward" => {
                        cur = Some(DailyMission {
                            id: xml::attr_i32(&e, "id").unwrap_or(0),
                            required_completions: xml::attr_i32(&e, "requiredCompletion")
                                .unwrap_or(0),
                            rewards: Vec::new(),
                            class_restriction: Vec::new(),
                            handler: MissionHandler::None,
                            min_level: 0,
                            daily_reset: attr_bool(&e, "dailyReset", true),
                            is_one_time: attr_bool(&e, "isOneTime", true),
                            is_main_class_only: attr_bool(&e, "isMainClassOnly", true),
                            is_dual_class_only: attr_bool(&e, "isDualClassOnly", false),
                            is_displayed_when_not_available: attr_bool(
                                &e,
                                "isDisplayedWhenNotAvailable",
                                true,
                            ),
                        });
                    }
                    "handler" => {
                        if let Some(m) = cur.as_mut() {
                            m.handler = match xml::attr_str(&e, "name").as_deref() {
                                Some("level") => MissionHandler::Level,
                                _ => MissionHandler::None,
                            };
                        }
                    }
                    "param" => text = xml::attr_str(&e, "name").map(Text::Param),
                    "classId" => text = Some(Text::ClassId),
                    "item" => {
                        if let Some(m) = cur.as_mut() {
                            m.rewards.push((
                                xml::attr_i32(&e, "id").unwrap_or(0),
                                xml::attr_i64(&e, "count").unwrap_or(0),
                            ));
                        }
                    }
                    _ => {}
                },
                Event::Text(t) => {
                    let (Some(m), Some(which)) = (cur.as_mut(), text.as_ref()) else {
                        continue;
                    };
                    let value = t.into_inner().trim().to_string();
                    match which {
                        Text::Param(name) if name == "minLevel" => {
                            m.min_level = value.parse().unwrap_or(0);
                        }
                        Text::Param(_) => {}
                        Text::ClassId => {
                            if let Ok(id) = value.parse() {
                                m.class_restriction.push(id);
                            }
                        }
                    }
                }
                Event::End(e) => match e.name().as_ref() {
                    "param" | "classId" => text = None,
                    "reward" => {
                        if let Some(m) = cur.take() {
                            match by_id.iter_mut().find(|(id, _)| *id == m.id) {
                                Some((_, list)) => list.push(m),
                                None => by_id.push((m.id, vec![m])),
                            }
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        info!("DailyMissionData: Loaded {} one day rewards.", by_id.len());
        Self {
            missions: by_id.into_iter().flat_map(|(_, l)| l).collect(),
        }
    }

    /// Java `getDailyMissionData()`.
    pub fn missions(&self) -> impl Iterator<Item = &DailyMission> {
        self.missions.iter()
    }

    /// Java `getDailyMissionData(id)`.
    pub fn by_id(&self, id: i32) -> impl Iterator<Item = &DailyMission> {
        self.missions.iter().filter(move |m| m.id == id)
    }

    /// Java `isAvailable()`.
    pub fn is_available(&self) -> bool {
        !self.missions.is_empty()
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, m: DailyMission) {
        self.missions.push(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::dist;

    /// 24 level rewards: 3001–3012 main class, 3013–3024 dual class (hidden
    /// until available).
    #[test]
    fn loads_the_dist_file() {
        let d = &dist::game_data().daily_missions;
        let ids: Vec<i32> = d.missions().map(|m| m.id).collect();
        assert_eq!(ids, (3001..=3024).collect::<Vec<_>>());
        let m = d.by_id(3001).next().unwrap();
        assert_eq!(m.handler, MissionHandler::Level);
        assert_eq!((m.min_level, m.required_completions), (99, 99));
        assert_eq!(m.rewards, vec![(-200, 300), (-300, 3000), (45811, 1)]);
        assert!(m.is_one_time && m.is_main_class_only && !m.is_dual_class_only);
        let dual = d.by_id(3013).next().unwrap();
        assert!(!dual.is_main_class_only && dual.is_dual_class_only);
        assert!(!dual.is_displayed_when_not_available);
    }

    #[test]
    fn class_ids_and_unknown_handlers() {
        let d = DailyMissionData::parse(
            r#"<list><reward id="7"><classId>88</classId><classId> 93 </classId>
            <handler name="boss"><param name="minLevel">5</param></handler></reward></list>"#,
        );
        let m = d.by_id(7).next().unwrap();
        assert_eq!(m.class_restriction, vec![88, 93]);
        assert_eq!(m.handler, MissionHandler::None);
        assert_eq!(m.min_level, 5);
    }
}
