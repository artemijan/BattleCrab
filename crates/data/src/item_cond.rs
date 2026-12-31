use commons::util::parse_list;
use serde::{Deserialize, Serialize};

use crate::enums::Race;
use crate::model::castle::CastleSide;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemCondition {
    pub node: Cond,
    pub message: CondMessage,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum CondMessage {
    #[default]
    Silent,
    Text(String),
    Sm {
        id: i16,
        add_name: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Cond {
    And(Vec<Cond>),
    Or(Vec<Cond>),
    Not(Box<Cond>),

    Race(Vec<Race>),
    /// A minimum, read from the effector itself, so a pet's own level answers
    /// it.
    Level(i32),
    LevelRange(i32, i32),
    Chaotic(bool),
    IsHero(bool),
    /// An inclusive maximum, despite the name.
    PkCount(i32),
    SiegeZone {
        value: i32,
        self_: bool,
    },
    IsClanLeader(bool),
    /// A minimum, except that a clan leader passes any value and -1 means
    /// leaders only.
    PledgeClass(i32),
    /// A lone -1 means any hall; a lone 0 is the clanless case.
    HasClanHall(Vec<i32>),
    /// -1 is any fortress.
    HasFort(i32),
    HasCastle(i32),
    Sex(i32),
    /// True when the effector has no acting player.
    FlyMounted(bool),
    /// True when the effector has no acting player.
    VehicleMounted(bool),
    ClassIdRestriction(Vec<i32>),
    Subclass(bool),
    InstanceId(Vec<i32>),
    CloakStatus(bool),
    InsideZoneId(Vec<i32>),
    CategoryType(Vec<String>),
    IsOnSide(CastleSide),
    MinimumVitalityPoints(i32),
    MaximumVitalityPoints(i32),

    /// The effector is passed as the target.
    TargetLevelRange(i32, i32),
}

pub(crate) fn message_from(
    msg: Option<String>,
    msg_id: Option<&str>,
    add_name: Option<&str>,
) -> CondMessage {
    if let Some(text) = msg {
        return CondMessage::Text(text);
    }
    let id = msg_id.and_then(decode_i32).map(i16::try_from);
    let Some(Ok(id)) = id else {
        return CondMessage::Silent;
    };
    CondMessage::Sm {
        id,
        add_name: add_name.is_some() && id > 0,
    }
}

/// `None` when no attribute was recognised; unknown attributes are dropped, and
/// the evaluator skips a block with nothing left.
pub(crate) fn player_condition(attrs: &[(String, String)]) -> Option<Cond> {
    let mut out: Vec<Cond> = Vec::new();
    for (name, value) in attrs {
        let leaf = match name.to_ascii_lowercase().as_str() {
            "races" => Some(Cond::Race(parse_list(value, ','))),
            "level" => decode_i32(value).map(Cond::Level),
            "levelrange" => level_range(value).map(|(lo, hi)| Cond::LevelRange(lo, hi)),
            "chaotic" => Some(Cond::Chaotic(parse_bool(value))),
            "ishero" => Some(Cond::IsHero(parse_bool(value))),
            "pkcount" => decode_i32(value).map(Cond::PkCount),
            "siegezone" => decode_i32(value).map(|value| Cond::SiegeZone { value, self_: true }),
            "isclanleader" => Some(Cond::IsClanLeader(parse_bool(value))),
            "pledgeclass" => decode_i32(value).map(Cond::PledgeClass),
            "clanhall" => Some(Cond::HasClanHall(int_list(value))),
            "fort" => decode_i32(value).map(Cond::HasFort),
            "castle" => decode_i32(value).map(Cond::HasCastle),
            "sex" => decode_i32(value).map(Cond::Sex),
            "flymounted" => Some(Cond::FlyMounted(parse_bool(value))),
            "vehiclemounted" => Some(Cond::VehicleMounted(parse_bool(value))),
            "class_id_restriction" => Some(Cond::ClassIdRestriction(int_list(value))),
            "subclass" => Some(Cond::Subclass(parse_bool(value))),
            "instanceid" => Some(Cond::InstanceId(int_list(value))),
            "cloakstatus" => Some(Cond::CloakStatus(parse_bool(value))),
            "insidezoneid" => Some(Cond::InsideZoneId(int_list(value))),
            "categorytype" => Some(Cond::CategoryType(
                value
                    .split(',')
                    .map(|c| c.trim().to_string())
                    .filter(|c| !c.is_empty())
                    .collect(),
            )),
            "isonside" => value.parse().ok().map(Cond::IsOnSide),
            "maximumvitalitypoints" => decode_i32(value).map(Cond::MaximumVitalityPoints),
            "minimumvitalitypoints" => decode_i32(value).map(Cond::MinimumVitalityPoints),
            _ => continue,
        };
        if let Some(leaf) = leaf {
            out.push(leaf);
        }
    }
    join_and(out)
}

pub(crate) fn target_condition(attrs: &[(String, String)]) -> Option<Cond> {
    let mut out: Vec<Cond> = Vec::new();
    for (name, value) in attrs {
        let leaf = match name.to_ascii_lowercase().as_str() {
            "levelrange" => level_range(value).map(|(lo, hi)| Cond::TargetLevelRange(lo, hi)),
            "siegezone" => decode_i32(value).map(|value| Cond::SiegeZone {
                value,
                self_: false,
            }),
            _ => continue,
        };
        if let Some(leaf) = leaf {
            out.push(leaf);
        }
    }
    join_and(out)
}

fn join_and(mut conds: Vec<Cond>) -> Option<Cond> {
    match conds.len() {
        0 => None,
        1 => conds.pop(),
        _ => Some(Cond::And(conds)),
    }
}

fn level_range(value: &str) -> Option<(i32, i32)> {
    let parts: Vec<&str> = value.split(';').collect();
    if parts.len() != 2 {
        return None;
    }
    Some((decode_i32(parts[0])?, decode_i32(parts[1])?))
}

fn decode_i32(value: &str) -> Option<i32> {
    value.trim().parse().ok()
}

fn int_list(value: &str) -> Vec<i32> {
    value.split(',').filter_map(decode_i32).collect()
}

fn parse_bool(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("true")
}

/// A `<cond>` and a `<not>` take only their first element child; `<and>` and
/// `<or>` take all.
#[derive(Debug, Default)]
pub(crate) struct CondBuilder {
    stack: Vec<Frame>,
    message: CondMessage,
}

#[derive(Debug)]
struct Frame {
    kind: Group,
    children: Vec<Cond>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Group {
    Root,
    And,
    Or,
    Not,
}

impl CondBuilder {
    pub(crate) fn begin(&mut self, message: CondMessage) {
        self.stack.clear();
        self.message = message;
        self.stack.push(Frame {
            kind: Group::Root,
            children: Vec::new(),
        });
    }

    pub(crate) fn is_open(&self) -> bool {
        !self.stack.is_empty()
    }

    pub(crate) fn open_group(&mut self, name: &str) {
        let kind = match name {
            "and" => Group::And,
            "or" => Group::Or,
            "not" => Group::Not,
            _ => return,
        };
        self.stack.push(Frame {
            kind,
            children: Vec::new(),
        });
    }

    pub(crate) fn close_group(&mut self, name: &str) {
        if !matches!(name, "and" | "or" | "not") || self.stack.len() < 2 {
            return;
        }
        let frame = self.stack.pop().expect("checked len");
        if let Some(node) = frame.fold() {
            self.push(node);
        }
    }

    pub(crate) fn push_leaf(&mut self, leaf: Option<Cond>) {
        if let Some(leaf) = leaf {
            self.push(leaf);
        }
    }

    fn push(&mut self, node: Cond) {
        if let Some(frame) = self.stack.last_mut() {
            frame.children.push(node);
        }
    }

    pub(crate) fn finish(&mut self) -> Option<ItemCondition> {
        let root = self.stack.drain(..).next()?;
        self.stack.clear();
        Some(ItemCondition {
            node: root.fold()?,
            message: std::mem::take(&mut self.message),
        })
    }
}

impl Frame {
    fn fold(mut self) -> Option<Cond> {
        match self.kind {
            Group::Root => self.children.drain(..).next(),
            Group::Not => self
                .children
                .drain(..)
                .next()
                .map(|c| Cond::Not(Box::new(c))),
            Group::And | Group::Or => {
                if self.children.is_empty() {
                    // An empty group is kept on purpose: `and` tests true, `or`
                    // false.
                    return Some(match self.kind {
                        Group::Or => Cond::Or(Vec::new()),
                        _ => Cond::And(Vec::new()),
                    });
                }
                Some(match self.kind {
                    Group::Or => Cond::Or(self.children),
                    _ => Cond::And(self.children),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn one_attribute_stays_bare_and_several_join_into_an_and() {
        assert_eq!(
            player_condition(&attrs(&[("sex", "1")])),
            Some(Cond::Sex(1)),
            "joinAnd leaves a single condition alone"
        );
        assert_eq!(
            player_condition(&attrs(&[("sex", "1"), ("level", "40")])),
            Some(Cond::And(vec![Cond::Sex(1), Cond::Level(40)])),
            "two attributes become ConditionLogicAnd, in document order"
        );
    }

    #[test]
    fn an_unknown_attribute_is_dropped_but_its_siblings_still_build() {
        assert_eq!(
            player_condition(&attrs(&[("hairColour", "3"), ("races", "KAMAEL")])),
            Some(Cond::Race(vec![Race::Kamael]))
        );
        assert_eq!(player_condition(&attrs(&[("hairColour", "3")])), None);
    }

    #[test]
    fn attribute_names_are_matched_case_insensitively() {
        assert_eq!(
            player_condition(&attrs(&[("SiegeZone", "126")])),
            Some(Cond::SiegeZone {
                value: 126,
                self_: true
            })
        );
        assert_eq!(
            player_condition(&attrs(&[("MinimumVitalityPoints", "35000")])),
            Some(Cond::MinimumVitalityPoints(35000))
        );
        assert_eq!(
            player_condition(&attrs(&[("MaximumVitalityPoints", "140000")])),
            Some(Cond::MaximumVitalityPoints(140_000))
        );
    }

    #[test]
    fn a_malformed_level_range_is_ignored_rather_than_halved() {
        assert_eq!(player_condition(&attrs(&[("levelRange", "76")])), None);
        assert_eq!(
            player_condition(&attrs(&[("levelRange", "76;84")])),
            Some(Cond::LevelRange(76, 84))
        );
    }

    #[test]
    fn message_reads_msg_first_then_msg_id_with_add_name() {
        assert_eq!(
            message_from(Some("nope".into()), Some("113"), Some("1")),
            CondMessage::Text("nope".into()),
            "`msg` wins: Java's `else if`"
        );
        assert_eq!(
            message_from(None, Some("113"), Some("1")),
            CondMessage::Sm {
                id: 113,
                add_name: true
            }
        );
        assert_eq!(
            message_from(None, Some("113"), None),
            CondMessage::Sm {
                id: 113,
                add_name: false
            }
        );
        assert_eq!(message_from(None, None, Some("1")), CondMessage::Silent);
    }

    #[test]
    fn every_condition_element_and_attribute_on_the_dist_is_parsed() {
        use quick_xml::events::Event;
        let dir = format!("{}{}", crate::DIST_GAME, crate::item_data::ITEMS_DIR);
        let files = crate::xml::xml_files_in(&dir);
        assert!(!files.is_empty(), "no item XML under {dir}");
        let mut inside = false;
        let mut unknown: Vec<String> = Vec::new();
        let mut checked = 0usize;
        for path in files {
            let content = std::fs::read_to_string(&path).expect("item XML");
            for event in crate::xml::events(&content) {
                let (e, is_start) = match &event {
                    Event::Start(e) => (e, true),
                    Event::Empty(e) => (e, false),
                    Event::End(e) => {
                        if e.name().as_ref() == "conditions" {
                            inside = false;
                        }
                        continue;
                    }
                    _ => continue,
                };
                let name = e.name().as_ref().to_owned();
                if name == "conditions" {
                    inside = is_start;
                    continue;
                }
                if !inside {
                    continue;
                }
                let attrs = crate::xml::attr_pairs(e);
                let parse: fn(&[(String, String)]) -> Option<Cond> = match name.as_str() {
                    "and" | "or" | "not" => continue,
                    "player" => player_condition,
                    "target" => target_condition,
                    other => {
                        unknown.push(format!("{}: <{other}>", path.display()));
                        continue;
                    }
                };
                for pair in &attrs {
                    checked += 1;
                    if parse(std::slice::from_ref(pair)).is_none() {
                        unknown.push(format!(
                            "{}: <{name} {}=\"{}\">",
                            path.display(),
                            pair.0,
                            pair.1
                        ));
                    }
                }
            }
        }
        assert!(checked > 2000, "only {checked} condition attributes found");
        assert!(unknown.is_empty(), "unparsed conditions: {unknown:#?}");
    }
}
