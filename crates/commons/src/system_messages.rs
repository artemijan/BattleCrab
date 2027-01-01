//! The typed parameters of a system message. The ids are `sm_ids` in the network
//! crate; the wording lives in the client.

/// A player's name in a message goes as `Text`, not `PlayerName`: the client
/// treats that type specially and fails to render the message.
///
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
