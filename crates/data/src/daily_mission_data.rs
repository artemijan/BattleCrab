//! Port of `data/xml/DailyMissionData`: `data/DailyMission.xml`, the clan
//! mission rewards (`<reward id requiredCompletion isOneTime isMainClassOnly
//! isDualClassOnly isDisplayedWhenNotAvailable dailyReset>` with `<handler
//! name>` params, `<items>` and `<classId>` restrictions).
//!
//! Java files each reward under its id in a `LinkedHashMap<id, List>` and
//! flattens the lists in id order of first appearance; [`DailyMissionData`]
//! keeps the same order.
//!
//! All ten handlers Java registers are known. The shipped file uses only
//! `level`; a reward naming any other name loads as having no handler, as an
//! unregistered name does in Java.
use crate::xml;
use quick_xml::events::Event;
use tracing::info;

pub const DAILY_MISSION_FILE: &str = "data/DailyMission.xml";

/// The handler a reward names (`DailyMissionMasterHandler`'s registry).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MissionHandler {
    /// `LevelDailyMissionHandler`: reach `minLevel`.
    Level,
    /// `LoginWeekendDailyMissionHandler`: log in at the weekend.
    LoginWeekend,
    /// `LoginMonthDailyMissionHandler`: log in.
    LoginMonth,
    /// `QuestDailyMissionHandler`: finish daily quests.
    Quest,
    /// `OlympiadDailyMissionHandler`: fight Olympiad matches.
    Olympiad,
    /// `SiegeDailyMissionHandler`: be online in a clan at a siege's start.
    Siege,
    /// `CeremonyOfChaosDailyMissionHandler`: fight Ceremony of Chaos matches.
    CeremonyOfChaos,
    /// `BossDailyMissionHandler`: kill raid bosses in instances.
    Boss,
    /// `FishingDailyMissionHandler`: land fish.
    Fishing,
    /// `JoinClanDailyMissionHandler`: join or found a clan.
    JoinClan,
    /// No handler: none named, or a name Java doesn't register.
    None,
}

impl MissionHandler {
    /// The `<handler name>` Java registers each handler under.
    fn from_name(name: &str) -> Self {
        match name {
            "level" => Self::Level,
            "loginweekend" => Self::LoginWeekend,
            "loginmonth" => Self::LoginMonth,
            "quest" => Self::Quest,
            "olympiad" => Self::Olympiad,
            "siege" => Self::Siege,
            "ceremonyofchaos" => Self::CeremonyOfChaos,
            "boss" => Self::Boss,
            "fishing" => Self::Fishing,
            "joinclan" => Self::JoinClan,
            _ => Self::None,
        }
    }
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
    /// The `maxLevel` param the fishing and siege handlers read
    /// (`Byte.MAX_VALUE` when absent).
    pub max_level: i32,
    /// The Olympiad handler's `winOnly` param (false when absent).
    pub win_only: bool,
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
        Self::parse(&crate::xml::read_required(
            "DailyMissionData",
            file_path,
            DAILY_MISSION_FILE,
        ))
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
                            max_level: i32::from(i8::MAX),
                            win_only: false,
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
                            m.handler = xml::attr_str(&e, "name")
                                .map_or(MissionHandler::None, |n| MissionHandler::from_name(&n));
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
                        Text::Param(name) if name == "maxLevel" => {
                            m.max_level = value.parse().unwrap_or(i32::from(i8::MAX));
                        }
                        Text::Param(name) if name == "winOnly" => {
                            m.win_only = value.eq_ignore_ascii_case("true");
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

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_for_test(&mut self, m: DailyMission) {
        self.missions.push(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rewards of one id stand together where the id first appeared, and an
    /// absent flag takes Java's default.
    #[test]
    fn rewards_are_grouped_by_id_and_default_their_flags() {
        let d = DailyMissionData::parse(
            r#"<list>
            <reward id="7" requiredCompletion="3"><items><item id="57" count="5" /></items></reward>
            <reward id="3" isOneTime="false" isMainClassOnly="false" isDualClassOnly="true"
                isDisplayedWhenNotAvailable="false"></reward>
            <reward id="7" requiredCompletion="4"></reward>
            </list>"#,
        );
        let order: Vec<(i32, i32)> = d
            .missions()
            .map(|m| (m.id, m.required_completions))
            .collect();
        assert_eq!(order, [(7, 3), (7, 4), (3, 0)]);
        let plain = d.by_id(7).next().unwrap();
        assert_eq!(plain.rewards, [(57, 5)]);
        assert!(plain.is_one_time && plain.is_main_class_only);
        assert!(plain.is_displayed_when_not_available && !plain.is_dual_class_only);
        let dual = d.by_id(3).next().unwrap();
        assert!(!dual.is_one_time && !dual.is_main_class_only);
        assert!(!dual.is_displayed_when_not_available && dual.is_dual_class_only);
    }

    #[test]
    fn class_ids_and_unknown_handlers() {
        let d = DailyMissionData::parse(
            r#"<list><reward id="7"><classId>88</classId><classId> 93 </classId>
            <handler name="hunting"><param name="minLevel">5</param></handler></reward></list>"#,
        );
        let m = d.by_id(7).next().unwrap();
        assert_eq!(m.class_restriction, vec![88, 93]);
        assert_eq!(m.handler, MissionHandler::None);
        assert_eq!(m.min_level, 5);
    }

    #[test]
    fn every_registered_handler_and_its_params() {
        let d = DailyMissionData::parse(
            r#"<list>
            <reward id="1"><handler name="fishing"><param name="minLevel">20</param>
              <param name="maxLevel">40</param></handler></reward>
            <reward id="2"><handler name="olympiad"><param name="winOnly">true</param></handler></reward>
            <reward id="3"><handler name="siege"/></reward>
            <reward id="4"><handler name="boss"/></reward>
            <reward id="5"><handler name="joinclan"/></reward>
            <reward id="6"><handler name="loginweekend"/></reward>
            <reward id="7"><handler name="loginmonth"/></reward>
            <reward id="8"><handler name="quest"/></reward>
            <reward id="9"><handler name="ceremonyofchaos"/></reward>
            </list>"#,
        );
        let h: Vec<MissionHandler> = d.missions().map(|m| m.handler).collect();
        use MissionHandler::*;
        assert_eq!(
            h,
            [
                Fishing,
                Olympiad,
                Siege,
                Boss,
                JoinClan,
                LoginWeekend,
                LoginMonth,
                Quest,
                CeremonyOfChaos
            ]
        );
        let fishing = d.by_id(1).next().unwrap();
        assert_eq!((fishing.min_level, fishing.max_level), (20, 40));
        assert!(d.by_id(2).next().unwrap().win_only);
        let siege = d.by_id(3).next().unwrap();
        assert_eq!(
            (siege.min_level, siege.max_level, siege.win_only),
            (0, 127, false)
        );
    }
}
