/// The name is what `castle.side` stores, in any case. The type is part of the
/// item snapshot, so this file is on `snapshot::LAYOUT_SOURCES`.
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
    strum::IntoStaticStr,
)]
#[strum(
    serialize_all = "SCREAMING_SNAKE_CASE",
    const_into_str,
    ascii_case_insensitive
)]
pub enum CastleSide {
    #[default]
    Neutral,
    Light,
    Dark,
}

impl CastleSide {
    #[must_use]
    pub fn display(self) -> &'static str {
        match self {
            Self::Neutral => "Neutral",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Castle {
    pub id: i32,
    pub name: String,
    pub side: CastleSide,
    pub show_npc_crest: bool,
    pub ticket_buy_count: i32,
    /// While false every side is a siege friend; once true two attacker clans
    /// can fight each other. Not persisted.
    pub first_mid_victory: bool,
    pub time_registration_over: bool,
    pub siege_time_registration_end: i64,
    /// Epoch milliseconds; 0 when none was picked, and then the
    /// `SiegeSchedule.xml` slot is used.
    pub siege_date: i64,
    /// Change it only through
    /// `game_loop::siege::treasury::add_to_treasury_no_tax`, which persists
    /// every change.
    pub treasury: i64,
}

impl Castle {
    #[must_use]
    pub fn tax_percent(&self, feature: &crate::config::FeatureConfig, tax_type: TaxType) -> i32 {
        match (self.side, tax_type) {
            (CastleSide::Light, TaxType::Buy) => feature.castle_buy_tax_light,
            (CastleSide::Light, TaxType::Sell) => feature.castle_sell_tax_light,
            (CastleSide::Dark, TaxType::Buy) => feature.castle_buy_tax_dark,
            (CastleSide::Dark, TaxType::Sell) => feature.castle_sell_tax_dark,
            (CastleSide::Neutral, TaxType::Buy) => feature.castle_buy_tax_neutral,
            (CastleSide::Neutral, TaxType::Sell) => feature.castle_sell_tax_neutral,
        }
    }
}

pub const FUNC_TELEPORT: i32 = 1;
pub const FUNC_RESTORE_HP: i32 = 2;
pub const FUNC_RESTORE_MP: i32 = 3;
pub const FUNC_RESTORE_EXP: i32 = 4;
pub const FUNC_SUPPORT: i32 = 5;

#[derive(Debug, Clone, Copy)]
pub struct CastleFunc {
    pub level: i32,
    pub lease: i64,
    pub rate_ms: i64,
    pub end_time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxType {
    Buy,
    #[allow(
        dead_code,
        reason = "no Java path reads the sell tax either; kept so the config keys have a home"
    )]
    Sell,
}
