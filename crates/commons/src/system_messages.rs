//! A system message is an id and typed parameters; the wording lives in the
//! client, so changing text here changes nothing. The number of parameters is
//! enforced, their types are not.

// Hidden from rustdoc: many generated names exceed the file-name limit and
// rustdoc aborts on them.
#[doc(hidden)]
pub mod generated;

/// The discriminants are the client's `TYPE_*` values, part of the wire format.
#[derive(Clone, Debug, PartialEq)]
pub enum SmParam {
    Text(String),
    Int(i32),
    /// The writer adds the 1000000 the client expects.
    NpcName(i32),
    ItemName(i32),
    SkillName {
        id: i32,
        level: i32,
        sub_level: i32,
    },
    CastleName(i32),
    Long(i64),
    /// The client resolves the region name from the coordinates.
    ZoneName {
        x: i32,
        y: i32,
        z: i32,
    },
    ElementName(i32),
    InstanceName(i32),
    PlayerName(String),
    SysString(i32),
    ClassId(i32),
    Byte(i32),
    FactionName(i32),
    Popup {
        target: i32,
        attacker: i32,
        damage: i32,
    },
}

/// A bare name goes as [`SmParam::Text`], not [`SmParam::PlayerName`]: the
/// client treats that type specially and fails to render the message.
#[derive(Clone, Debug)]
pub enum Subject {
    Name(String),
    Player(String),
    Npc(i32),
}

impl Subject {
    #[must_use]
    pub fn into_param(self) -> SmParam {
        match self {
            Subject::Name(name) => SmParam::Text(name),
            Subject::Player(name) => SmParam::PlayerName(name),
            Subject::Npc(id) => SmParam::NpcName(id),
        }
    }
}

impl From<&str> for Subject {
    fn from(name: &str) -> Self {
        Subject::Name(name.to_string())
    }
}

impl From<String> for Subject {
    fn from(name: String) -> Self {
        Subject::Name(name)
    }
}

#[derive(Clone, Debug)]
pub enum SmValue {
    Text(String),
    Int(i32),
    Long(i64),
    Item(i32),
    Skill { id: i32, level: i32 },
    Castle(i32),
    SysString(i32),
    Zone { x: i32, y: i32, z: i32 },
}

impl SmValue {
    #[must_use]
    pub fn into_param(self) -> SmParam {
        match self {
            SmValue::Text(s) => SmParam::Text(s),
            SmValue::Int(v) => SmParam::Int(v),
            SmValue::Long(v) => SmParam::Long(v),
            SmValue::Item(id) => SmParam::ItemName(id),
            SmValue::Skill { id, level } => SmParam::SkillName {
                id,
                level,
                sub_level: 0,
            },
            SmValue::Castle(id) => SmParam::CastleName(id),
            SmValue::SysString(id) => SmParam::SysString(id),
            SmValue::Zone { x, y, z } => SmParam::ZoneName { x, y, z },
        }
    }
}

impl From<&str> for SmValue {
    fn from(s: &str) -> Self {
        SmValue::Text(s.to_string())
    }
}

impl From<String> for SmValue {
    fn from(s: String) -> Self {
        SmValue::Text(s)
    }
}

impl From<i32> for SmValue {
    fn from(v: i32) -> Self {
        SmValue::Int(v)
    }
}

impl From<i64> for SmValue {
    fn from(v: i64) -> Self {
        SmValue::Long(v)
    }
}

#[derive(Clone, Debug)]
pub struct SystemMessage {
    pub id: i32,
    pub params: Vec<SmParam>,
}

impl SystemMessage {
    #[must_use]
    pub fn new(id: i32, params: Vec<SmParam>) -> Self {
        SystemMessage { id, params }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemMessageId(pub i32);

impl SystemMessageId {
    #[must_use]
    pub const fn new(id: i32) -> Self {
        SystemMessageId(id)
    }
}

impl From<SystemMessageId> for SystemMessage {
    fn from(id: SystemMessageId) -> Self {
        SystemMessage::new(id.0, Vec::new())
    }
}

pub struct MessageInfo {
    pub id: i32,
    pub name: &'static str,
    pub text: &'static str,
    pub color: &'static str,
    pub params: usize,
    pub custom: bool,
    pub group: Option<i32>,
    pub msg_type: Option<&'static str>,
}

pub fn param_tokens(name: &str) -> impl Iterator<Item = (u8, usize)> {
    let bytes = name.as_bytes();
    (0..bytes.len().saturating_sub(1)).filter_map(move |i| {
        let (kind, digit) = (bytes[i], bytes[i + 1]);
        ((kind == b'C' || kind == b'S') && digit.is_ascii_digit())
            .then(|| (kind, (digit - b'0') as usize))
    })
}

#[must_use]
pub fn arity(name: &str) -> usize {
    param_tokens(name).map(|(_, pos)| pos).max().unwrap_or(0)
}

#[must_use]
pub fn by_id(id: i32) -> Option<&'static MessageInfo> {
    generated::ALL.iter().find(|m| m.id == id)
}

#[must_use]
pub fn by_name(name: &str) -> Option<&'static MessageInfo> {
    generated::ALL.iter().find(|m| m.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_unique_ids_and_names_and_the_right_param_counts() {
        use std::collections::HashSet;
        assert!(generated::ALL.len() > 5000, "{}", generated::ALL.len());
        let (mut ids, mut names) = (HashSet::new(), HashSet::new());
        for m in generated::ALL {
            assert!(ids.insert(m.id), "duplicate id {} ({})", m.id, m.name);
            assert!(names.insert(m.name), "duplicate name {}", m.name);
            assert_eq!(m.params, arity(m.name), "{}", m.name);
        }
    }

    #[test]
    fn a_bare_name_goes_as_text_the_way_java_sends_it() {
        assert_eq!(
            Subject::from("Test Gremlin").into_param(),
            SmParam::Text("Test Gremlin".to_string())
        );
        assert_eq!(
            Subject::Player("Bob".into()).into_param(),
            SmParam::PlayerName("Bob".to_string())
        );
        assert_eq!(Subject::Npc(20001).into_param(), SmParam::NpcName(20001));
    }

    #[test]
    fn the_damage_decreased_message_takes_target_then_attacker() {
        let sm = generated::DAMAGE_IS_DECREASED_BECAUSE_C1_RESISTED_C2_S_MAGIC::new(
            "Target", "Attacker",
        );
        assert_eq!(sm.id, 2280);
        assert_eq!(
            sm.params,
            vec![
                SmParam::Text("Target".to_string()),
                SmParam::Text("Attacker".to_string()),
            ]
        );
    }

    #[test]
    fn a_zero_param_constant_becomes_a_sendable_message() {
        let sm: SystemMessage = generated::YOU_CANNOT_MOVE_WHILE_CASTING.into();
        crate::assert_empty!(sm.params);
        assert_eq!(sm.id, generated::YOU_CANNOT_MOVE_WHILE_CASTING.0);
    }

    #[test]
    fn a_literal_percent_is_doubled_in_messages_we_author() {
        for m in generated::ALL.iter().filter(|m| m.custom) {
            let bytes = m.text.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] == b'%' {
                    assert_eq!(
                        bytes.get(i + 1),
                        Some(&b'%'),
                        "{}: lone `%` in {:?}",
                        m.name,
                        m.text
                    );
                    i += 2;
                } else {
                    i += 1;
                }
            }
        }
    }

    #[test]
    fn the_custom_messages_are_present_and_flagged() {
        for name in [
            "C1_HAS_RESISTED_S2_CHANCE_WAS_S3",
            "S1_LANDED_ON_C2_CHANCE_WAS_S3",
        ] {
            let info = by_name(name).unwrap_or_else(|| panic!("{name} missing"));
            assert!(info.custom, "{name} should be marked custom");
            let highest_retail = generated::ALL
                .iter()
                .filter(|m| !m.custom)
                .map(|m| m.id)
                .max()
                .unwrap();
            assert!(
                info.id > highest_retail && info.id <= highest_retail + 10,
                "{name} id {} should continue the retail sequence after {highest_retail}",
                info.id
            );
            assert_eq!(info.params, 3);
        }
    }
}
