use commons::number::ToNumber;
use enum_ordinalize::Ordinalize;
use std::str::FromStr;

#[derive(Debug, Clone)]
pub struct ClanMember {
    pub char_id: i32,
    pub name: String,
    pub level: i32,
    pub class_id: i32,
    pub sex: i32,
    pub race: i32,
    /// 1 = leader, 5 = new member, 9 = academy.
    pub power_grade: i32,
    pub title: String,
    /// 0 = main pledge, -1 = academy, 100/200 = royal guards,
    /// 1001/1002/2001/2002 = knight units.
    pub pledge_type: i32,
    pub apprentice: i32,
    pub sponsor: i32,
    pub contribution: MemberContribution,
}

pub const CLAN_CONTRIBUTION: &str = "CLAN_CONTRIBUTION";
pub const CLAN_CONTRIBUTION_TOTAL: &str = "CLAN_CONTRIBUTION_TOTAL";
pub const CLAN_CONTRIBUTION_REWARDED_COUNT: &str = "CLAN_CONTRIBUTION_REWARDED_COUNT";
pub const CLAN_CONTRIBUTION_PREVIOUS: &str = "CLAN_CONTRIBUTION_PREVIOUS";
pub const CLAN_CONTRIBUTION_TOTAL_PREVIOUS: &str = "CLAN_CONTRIBUTION_TOTAL_PREVIOUS";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemberContribution {
    pub current: i32,
    pub total: i32,
    pub previous: i32,
    pub total_previous: i32,
}

#[derive(Debug, Clone)]
pub struct Clan {
    pub id: i32,
    pub name: String,
    pub leader_id: i32,
    pub level: i32,
    pub reputation_score: i32,
    /// 0 = none. This is the source of truth for castle ownership.
    pub castle_id: i32,
    pub blood_alliance_count: i32,
    pub blood_oath_count: i32,
    pub members: Vec<ClanMember>,
    pub skills: rustc_hash::FxHashMap<i32, i32>,
    /// `sub type → skill id → level`: type 0 applies to main pledge members,
    /// any other to that sub-unit's members.
    pub sub_pledge_skills: std::collections::BTreeMap<i32, std::collections::BTreeMap<i32, i32>>,
    pub warehouse: crate::model::inventory::Warehouse,
    pub char_penalty_expiry_time: i64,
    /// Non-zero while a dissolution is pending.
    pub dissolving_expiry_time: i64,
    /// Rank (1–9) → privilege bitmask; a rank without a row has none.
    pub rank_privs: rustc_hash::FxHashMap<i32, i32>,
    /// A pending leader change, applied at the Wednesday daily reset.
    pub new_leader_id: i32,
    pub sub_pledges: rustc_hash::FxHashMap<i32, SubPledge>,
    /// The leader clan's id doubles as the alliance id; 0 = none.
    pub ally_id: i32,
    pub ally_name: String,
    pub ally_penalty_expiry_time: i64,
    pub ally_penalty_type: i32,
    /// Ids into `world::World::crests`; 0 = none.
    pub crest_id: i32,
    pub crest_large_id: i32,
    pub ally_crest_id: i32,
    pub variables: ClanVariables,
    /// `(skill id, fire time in ms)` of each pending mastery skill removal.
    pub mastery_skill_tasks: Vec<(i32, i64)>,
}

pub const CLAN_DEVELOPMENT_POINTS: &str = "CLAN_DEVELOPMENT_POINTS";
pub const CLAN_MASTERY: &str = "CLAN_MASTERY_";
pub const CLAN_MASTERY_SKILL_TIME: &str = "CLAN_MASTERY_SKILL_TIME_";

/// The caller must write every change to the DB.
#[derive(Debug, Clone, Default)]
pub struct ClanVariables {
    vars: std::collections::BTreeMap<String, String>,
}

impl ClanVariables {
    pub fn from_rows(rows: impl IntoIterator<Item = (String, String)>) -> Self {
        Self {
            vars: rows.into_iter().collect(),
        }
    }

    pub fn get(&self, var: &str) -> Option<&str> {
        self.vars.get(var).map(String::as_str)
    }

    #[must_use]
    pub fn get_bool(&self, var: &str) -> bool {
        self.get(var)
            .is_some_and(|v| v.eq_ignore_ascii_case("true"))
    }

    /// 0 when unset or not a number.
    fn number<T: FromStr + Default>(&self, var: &str) -> T {
        self.get(var)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or_default()
    }

    #[must_use]
    pub fn get_int(&self, var: &str) -> i32 {
        self.number(var)
    }

    #[must_use]
    pub fn get_long(&self, var: &str) -> i64 {
        self.number(var)
    }

    pub fn set(&mut self, var: &str, val: String) {
        self.vars.insert(var.to_string(), val);
    }

    pub fn remove(&mut self, var: &str) -> bool {
        self.vars.remove(var).is_some()
    }
}

impl Clan {
    #[must_use]
    pub fn has_mastery(&self, id: i32) -> bool {
        self.variables.get_bool(&format!("{CLAN_MASTERY}{id}"))
    }

    #[must_use]
    pub fn used_development_points(&self) -> i32 {
        self.variables.get_int(CLAN_DEVELOPMENT_POINTS)
    }

    #[must_use]
    pub fn total_development_points(&self) -> i32 {
        (self.level - 4).max(0)
    }

    /// -1 when no end time is stored, else the ms left, negative once past.
    #[must_use]
    pub fn mastery_skill_remaining_time(&self, id: i32, now_ms: i64) -> i32 {
        let end = self
            .variables
            .get_long(&format!("{CLAN_MASTERY_SKILL_TIME}{id}"));
        if end == 0 {
            -1
        } else {
            (end - now_ms).to_i32()
        }
    }
}

impl Clan {
    #[must_use]
    pub fn leader_name(&self) -> &str {
        self.members
            .iter()
            .find(|m| m.char_id == self.leader_id)
            .map_or("", |m| m.name.as_str())
    }

    #[must_use]
    pub fn member(&self, char_id: i32) -> Option<&ClanMember> {
        self.members.iter().find(|m| m.char_id == char_id)
    }

    #[must_use]
    pub fn member_by_name(&self, name: &str) -> Option<&ClanMember> {
        crate::model::named::find_named(&self.members, name)
    }

    /// Without the noble and hero floors, see `pledge_class_floor`.
    #[must_use]
    pub fn pledge_class_of(&self, char_id: i32) -> u8 {
        let is_leader = char_id == self.leader_id;
        let pledge_type = self.member(char_id).map_or(0, |m| m.pledge_type);
        let level = self.level;
        match level {
            4 => return if is_leader { 3 } else { 0 },
            5 => return if is_leader { 4 } else { 2 },
            6..=15 => {}
            _ => return 1,
        }
        let row = level.min(11);
        // Level 6 has no knight units: a knight-type member gets 0, and a
        // knight captain takes the plain member's value.
        let knights = row >= 7;
        let leader_val: i32 = if row == 6 { 5 } else { row };
        let default_member: i32 = row - 3;
        let royal_member: i32 = row - 4;
        let knight_member: i32 = if knights { row - 5 } else { 0 };
        let class: i32 = match pledge_type {
            SUBUNIT_ACADEMY => 1,
            SUBUNIT_ROYAL1 | SUBUNIT_ROYAL2 => royal_member,
            SUBUNIT_KNIGHT1 | SUBUNIT_KNIGHT2 | SUBUNIT_KNIGHT3 | SUBUNIT_KNIGHT4 => knight_member,
            0 if is_leader => leader_val,
            0 => match self.leader_sub_pledge_of(char_id) {
                SUBUNIT_ROYAL1 | SUBUNIT_ROYAL2 => default_member + if knights { 2 } else { 1 },
                SUBUNIT_KNIGHT1 | SUBUNIT_KNIGHT2 | SUBUNIT_KNIGHT3 | SUBUNIT_KNIGHT4
                    if knights =>
                {
                    default_member + 1
                }
                _ => default_member,
            },
            _ => 0,
        };
        class.to_u8()
    }
}

#[must_use]
pub fn pledge_class_floor(class: u8, noble: bool, hero: bool) -> u8 {
    let mut class = class;
    if noble && class < 5 {
        class = 5;
    }
    if hero && class < 8 {
        class = 8;
    }
    class
}

pub const MAX_REPUTATION: i32 = 100_000_000;

impl Clan {
    pub fn add_reputation_score(&mut self, value: i32) -> i32 {
        self.reputation_score = self
            .reputation_score
            .saturating_add(value)
            .clamp(-MAX_REPUTATION, MAX_REPUTATION);
        self.reputation_score
    }
}

pub const ALL_CLAN_PRIVILEGES: i32 = (1 << 24) - 1;

#[derive(Debug, Clone)]
pub struct SubPledge {
    pub id: i32,
    pub name: String,
    pub leader_id: i32,
}

pub const SUBUNIT_ROYAL1: i32 = 100;
pub const SUBUNIT_ROYAL2: i32 = 200;
pub const SUBUNIT_KNIGHT1: i32 = 1001;
pub const SUBUNIT_KNIGHT2: i32 = 1002;
pub const SUBUNIT_KNIGHT3: i32 = 2001;
pub const SUBUNIT_KNIGHT4: i32 = 2002;

impl Clan {
    #[must_use]
    pub fn leader_sub_pledge_of(&self, leader_id: i32) -> i32 {
        self.sub_pledges
            .values()
            .find(|sp| sp.leader_id != 0 && sp.leader_id == leader_id)
            .map_or(0, |sp| sp.id)
    }
}

pub const CL_JOIN_CLAN: i32 = 1 << 1;
pub const CL_GIVE_TITLE: i32 = 1 << 2;

pub const CL_VIEW_WAREHOUSE: i32 = 1 << 3;

pub const CL_DISMISS: i32 = 1 << 6;

pub const SUBUNIT_ACADEMY: i32 = -1;

#[must_use]
pub fn is_known_pledge_type(pledge_type: i32) -> bool {
    matches!(
        pledge_type,
        0 | SUBUNIT_ACADEMY
            | SUBUNIT_ROYAL1
            | SUBUNIT_ROYAL2
            | SUBUNIT_KNIGHT1
            | SUBUNIT_KNIGHT2
            | SUBUNIT_KNIGHT3
            | SUBUNIT_KNIGHT4
    )
}

pub const CL_MANAGE_RANKS: i32 = 1 << 4;

pub const CL_PLEDGE_WAR: i32 = 1 << 5;

pub const CL_APPRENTICE: i32 = 1 << 8;

pub const CL_MEMBER_FAME: i32 = 1 << 9;

pub const CL_REGISTER_CREST: i32 = 1 << 7;

pub const CS_MANOR_ADMIN: i32 = 1 << 17;

pub const CS_MANAGE_SIEGE: i32 = 1 << 18;

pub const CS_OPEN_DOOR: i32 = 1 << 16;

pub const CS_USE_FUNCTIONS: i32 = 1 << 19;

pub const CS_DISMISS: i32 = 1 << 20;

pub const CS_SET_FUNCTIONS: i32 = 1 << 23;

pub const CS_TAXES: i32 = 1 << 21;

pub const CS_MERCENARIES: i32 = 1 << 22;

pub const CH_OPEN_DOOR: i32 = 1 << 11;
pub const CH_OTHER_RIGHTS: i32 = 1 << 12;
pub const CH_AUCTION: i32 = 1 << 13;
pub const CH_DISMISS: i32 = 1 << 14;
pub const CH_SET_FUNCTIONS: i32 = 1 << 15;

pub const CREST_TYPE_PLEDGE: i32 = 1;
pub const CREST_TYPE_PLEDGE_LARGE: i32 = 2;
pub const CREST_TYPE_ALLY: i32 = 3;

#[derive(Debug, Clone)]
pub struct Crest {
    pub id: i32,
    pub data: Vec<u8>,
    pub kind: i32,
}

pub const ALLY_PENALTY_TYPE_CLAN_LEAVED: i32 = 1;
pub const ALLY_PENALTY_TYPE_CLAN_DISMISSED: i32 = 2;
pub const ALLY_PENALTY_TYPE_DISMISS_CLAN: i32 = 3;
pub const ALLY_PENALTY_TYPE_DISSOLVE_ALLY: i32 = 4;

/// The only rights that can be given to rank 9 (academy).
pub const RANK9_PRIVS_MASK: i32 = CL_VIEW_WAREHOUSE | CH_OPEN_DOOR | CS_OPEN_DOOR;

impl Clan {
    #[must_use]
    pub fn rank_privs_of(&self, rank: i32) -> i32 {
        self.rank_privs.get(&rank).copied().unwrap_or(0)
    }
}

impl Clan {
    #[must_use]
    pub fn sub_pledge_members_count(&self, pledge_type: i32) -> usize {
        let in_unit = |m: &&ClanMember| m.pledge_type == pledge_type;
        self.members.iter().filter(in_unit).count()
    }
}

impl Clan {
    #[must_use]
    pub fn has_privilege(&self, char_id: i32, member_privs: i32, privilege: i32) -> bool {
        char_id == self.leader_id || (member_privs & privilege) != 0
    }
}

/// The variant order is the wire and DB value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ordinalize)]
#[repr(i32)]
#[ordinalize(ordinal(pub const fn id, doc = "Java `ordinal()` — the wire value and the stored `clan_wars.state` column."))]
#[ordinalize(from_ordinal(const fn checked_from_i32, doc = "`values()[ordinal]`, `None` for an ordinal no variant has."))]
pub enum ClanWarState {
    Declaration = 0,
    BloodDeclaration = 1,
    Mutual = 2,
    Win = 3,
    Loss = 4,
    Tie = 5,
}

impl ClanWarState {
    #[must_use]
    pub fn from_i32(v: i32) -> Self {
        Self::checked_from_i32(v).unwrap_or(Self::Declaration)
    }
}

#[derive(Debug, Clone)]
pub struct ClanWar {
    pub attacker_id: i32,
    pub attacked_id: i32,
    pub state: ClanWarState,
    pub winner_id: i32,
    pub start_time: i64,
    pub end_time: i64,
    pub attacker_kills: i32,
    pub attacked_kills: i32,
}

pub const WAR_TIMEOUT_MS: i64 = 7 * 86_400_000;

impl ClanWar {
    #[must_use]
    pub fn is_between(&self, a: i32, b: i32) -> bool {
        let sides = (self.attacker_id, self.attacked_id);
        sides == (a, b) || sides == (b, a)
    }

    #[must_use]
    pub fn new(attacker_id: i32, defender_id: i32, state: ClanWarState, start_time: i64) -> Self {
        Self {
            attacker_id,
            attacked_id: defender_id,
            state,
            winner_id: 0,
            start_time,
            end_time: 0,
            attacker_kills: 0,
            attacked_kills: 0,
        }
    }

    #[must_use]
    pub fn involves(&self, clan_id: i32) -> bool {
        self.attacker_id == clan_id || self.attacked_id == clan_id
    }

    #[must_use]
    pub fn opposing(&self, clan_id: i32) -> i32 {
        if self.attacker_id == clan_id {
            self.attacked_id
        } else {
            self.attacker_id
        }
    }

    #[must_use]
    pub fn state_for(&self, clan_id: i32) -> ClanWarState {
        if self.winner_id > 0 {
            if self.winner_id == clan_id {
                ClanWarState::Win
            } else {
                ClanWarState::Loss
            }
        } else {
            self.state
        }
    }

    #[must_use]
    pub fn kill_difference(&self, clan_id: i32) -> i32 {
        if self.attacker_id == clan_id {
            self.attacker_kills - self.attacked_kills
        } else {
            self.attacked_kills - self.attacker_kills
        }
    }

    #[must_use]
    pub fn kill_to_start(&self) -> i32 {
        if self.state == ClanWarState::BloodDeclaration {
            5 - self.attacked_kills
        } else {
            0
        }
    }

    /// Seconds left of the 7-day answer window; negative once it has run out.
    #[must_use]
    pub fn remaining_time(&self, now_ms: i64) -> i32 {
        ((self.start_time + WAR_TIMEOUT_MS - now_ms) / 1000).to_i32()
    }

    #[must_use]
    pub fn war_progress(&self, clan_id: i32) -> i32 {
        match self.kill_difference(clan_id) {
            ..=-50 => 0,
            -49..=-20 => 1,
            -19..=19 => 2,
            20..=49 => 3,
            _ => 4,
        }
    }
}

#[cfg(test)]
mod pledge_class_tests {
    use super::*;
    use crate::model::inventory::Warehouse;
    use std::collections::BTreeMap;
    use std::collections::HashMap;

    fn unit(id: i32, name: &str, leader_id: i32) -> SubPledge {
        SubPledge {
            id,
            name: name.into(),
            leader_id,
        }
    }

    fn clan_at(level: i32, leader: i32, members: &[(i32, i32)]) -> Clan {
        Clan {
            id: 1,
            name: "T".into(),
            leader_id: leader,
            level,
            reputation_score: 0,
            castle_id: 0,
            members: members
                .iter()
                .map(|&(id, pt)| ClanMember {
                    char_id: id,
                    name: format!("P{id}"),
                    level: 1,
                    class_id: 0,
                    sex: 0,
                    race: 0,
                    power_grade: 5,
                    title: String::new(),
                    pledge_type: pt,
                    apprentice: 0,
                    sponsor: 0,
                    contribution: MemberContribution::default(),
                })
                .collect(),
            skills: HashMap::default(),
            sub_pledge_skills: BTreeMap::default(),
            warehouse: Warehouse::default(),
            char_penalty_expiry_time: 0,
            dissolving_expiry_time: 0,
            rank_privs: HashMap::default(),
            new_leader_id: 0,
            sub_pledges: HashMap::default(),
            ally_id: 0,
            ally_name: String::new(),
            ally_penalty_expiry_time: 0,
            ally_penalty_type: 0,
            crest_id: 0,
            crest_large_id: 0,
            ally_crest_id: 0,
            variables: ClanVariables::default(),
            mastery_skill_tasks: Vec::new(),
            blood_alliance_count: 0,
            blood_oath_count: 0,
        }
    }

    #[test]
    fn matches_java_calculate_pledge_class_table() {
        {
            let c = clan_at(4, 1, &[(1, 0), (2, 0)]);
            assert_eq!(c.pledge_class_of(1), 3);
            assert_eq!(c.pledge_class_of(2), 0);
        }
        {
            let c = clan_at(5, 1, &[(1, 0), (2, 0), (2, -1)]);
            assert_eq!(c.pledge_class_of(1), 4);
            assert_eq!(c.pledge_class_of(2), 2);
        }
        let table: &[(i32, u8, u8, u8, u8, u8, Option<u8>, Option<u8>)] = &[
            (6, 5, 3, 1, 2, 4, None, None),
            (7, 7, 4, 1, 3, 6, Some(2), Some(5)),
            (8, 8, 5, 1, 4, 7, Some(3), Some(6)),
            (9, 9, 6, 1, 5, 8, Some(4), Some(7)),
            (10, 10, 7, 1, 6, 9, Some(5), Some(8)),
            (11, 11, 8, 1, 7, 10, Some(6), Some(9)),
        ];
        for &(
            level,
            leader,
            default_member,
            academy,
            royal_member,
            royal_captain,
            knight_member,
            knight_captain,
        ) in table
        {
            let mut members = vec![(1, 0), (2, 0), (3, -1), (4, 100), (5, 0)];
            let mut c = clan_at(level, 1, &members);
            c.sub_pledges.insert(100, unit(100, "Royal", 5));
            assert_eq!(c.pledge_class_of(1), leader, "level {level} leader");
            assert_eq!(
                c.pledge_class_of(2),
                default_member,
                "level {level} plain member"
            );
            assert_eq!(c.pledge_class_of(3), academy, "level {level} academy");
            assert_eq!(
                c.pledge_class_of(4),
                royal_member,
                "level {level} royal member"
            );
            assert_eq!(
                c.pledge_class_of(5),
                royal_captain,
                "level {level} royal captain"
            );

            if let (Some(km), Some(kc)) = (knight_member, knight_captain) {
                members.push((6, 1001));
                members.push((7, 0));
                c = clan_at(level, 1, &members);
                c.sub_pledges.insert(100, unit(100, "Royal", 5));
                c.sub_pledges.insert(1001, unit(1001, "Knights", 7));
                assert_eq!(c.pledge_class_of(6), km, "level {level} knight member");
                assert_eq!(c.pledge_class_of(7), kc, "level {level} knight captain");
            }
        }
    }
}
