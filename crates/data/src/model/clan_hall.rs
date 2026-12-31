#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
pub enum ClanHallGrade {
    None,
    #[strum(serialize = "GRADE_D")]
    D,
    #[strum(serialize = "GRADE_C")]
    C,
    #[strum(serialize = "GRADE_B")]
    B,
    #[strum(serialize = "GRADE_A")]
    A,
    #[strum(serialize = "GRADE_S")]
    S,
}

impl ClanHallGrade {
    #[must_use]
    pub fn value(self) -> i32 {
        self as i32 * 10
    }

    #[must_use]
    pub fn letter(self) -> &'static str {
        ["NONE", "D", "C", "B", "A", "S"][self as usize]
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ClanHallType {
    Auctionable,
    Siegeable,
    Other,
}

#[derive(Debug, Clone, Copy)]
pub struct ClanHallBid {
    pub amount: i64,
    pub bid_time: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct ActiveFunction {
    pub level: i32,
    pub expiration: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClanHall {
    pub id: i32,
    pub name: String,
    pub grade: ClanHallGrade,
    pub hall_type: ClanHallType,
    pub min_bid: i64,
    pub lease: i64,
    pub deposit: i64,
    pub npcs: Vec<i32>,
    pub doors: Vec<i32>,
    pub owner_restart: (i32, i32, i32),
    pub banish: (i32, i32, i32),

    pub owner_id: i32,
    pub paid_until: i64,
}
