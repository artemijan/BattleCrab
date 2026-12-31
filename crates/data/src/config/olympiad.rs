use crate::config::common::parse_tuples_separated_by_semicolon;
use commons::config::{IniSection, PropertiesParser};
use commons::number::ToNumber;

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum OlympiadPeriod {
    Day,
    Week,
    Month,
    Unknown,
}

const MILLIS_PER_DAY: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of Olympiad.ini"
)]
pub struct OlympiadConfig {
    pub enabled: bool,
    pub start_hour: i64,
    pub start_minute: i64,
    pub comp_period_ms: i64,
    pub battle_ms: i64,
    pub weekly_period_ms: i64,
    pub validation_period_ms: i64,
    pub start_points: i32,
    pub weekly_points: i32,
    pub max_points: i32,
    pub classed_participants: usize,
    pub nonclassed_participants: usize,
    pub comp_reward_item: i32,
    pub mark_per_point: i64,
    pub min_matches_for_points: i32,
    pub hero_points: i32,
    pub rank_points: [i32; 5],
    pub divider_classed: i32,
    pub divider_nonclassed: i32,
    pub max_weekly_matches: i32,
    pub competition_days: Vec<i64>,
    pub period: OlympiadPeriod,
    pub period_multiplier: i64,
    pub wait_time_secs: i64,
    pub announce_games: bool,
    pub show_monthly_winners: bool,
    pub log_fights: bool,
    pub weapon_enchant_limit: i32,
    pub armor_enchant_limit: i32,
    pub restricted_items: Vec<i32>,
    /// The literal `None` in the ini means no items.
    pub win_reward: Vec<(i32, i64)>,
    pub loser_reward: Vec<(i32, i64)>,
}

impl Default for OlympiadConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            start_hour: 20,
            start_minute: 0,
            comp_period_ms: 14_400_000,
            battle_ms: 300_000,
            weekly_period_ms: 604_800_000,
            validation_period_ms: 86_400_000,
            start_points: 10,
            weekly_points: 10,
            max_points: 10,
            classed_participants: 20,
            nonclassed_participants: 10,
            comp_reward_item: 45584,
            mark_per_point: 20,
            min_matches_for_points: 10,
            hero_points: 30,
            rank_points: [60, 50, 45, 40, 30],
            divider_classed: 5,
            divider_nonclassed: 5,
            max_weekly_matches: 30,
            competition_days: vec![5, 6],
            period: OlympiadPeriod::Month,
            period_multiplier: 1,
            wait_time_secs: 120,
            announce_games: true,
            show_monthly_winners: true,
            log_fights: false,
            weapon_enchant_limit: -1,
            armor_enchant_limit: -1,
            restricted_items: Vec::new(),
            win_reward: vec![(45584, 12)],
            loser_reward: vec![(45584, 7)],
        }
    }
}

impl OlympiadConfig {
    #[must_use]
    pub fn comp_start_ms_of_day(&self) -> i64 {
        (self.start_hour * 60 + self.start_minute) * 60 * 1000
    }

    #[must_use]
    pub fn validation_days(&self) -> i64 {
        (self.validation_period_ms / MILLIS_PER_DAY).max(0)
    }
}

impl IniSection for OlympiadConfig {
    const FILE: &'static str = "config/Olympiad.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        let competition_days = {
            let days: Vec<i64> = p
                .get_list::<i64, Vec<_>>("OlympiadCompetitionDays", "", ',')
                .into_iter()
                .map(|d| (d - 1).rem_euclid(7))
                .collect();
            if days.is_empty() {
                d.competition_days.clone()
            } else {
                days
            }
        };
        // The literal `none` (any case) means an empty list.
        let items_list = |raw: String| -> Vec<(i32, i64)> {
            if raw.trim().eq_ignore_ascii_case("none") {
                return Vec::new();
            }
            parse_tuples_separated_by_semicolon(&raw)
        };
        let restricted_items = p.get_list("OlympiadRestrictedItems", "", ',');
        Self {
            enabled: p.get_bool("OlympiadEnabled", d.enabled),
            start_hour: i64::from(p.get_int("OlympiadStartTime", d.start_hour.to_i32())),
            start_minute: i64::from(p.get_int("OlympiadMin", d.start_minute.to_i32())),
            comp_period_ms: p.get_long("OlympiadCPeriod", d.comp_period_ms),
            battle_ms: p.get_long("OlympiadBattle", d.battle_ms),
            weekly_period_ms: p.get_long("OlympiadWPeriod", d.weekly_period_ms),
            validation_period_ms: p.get_long("OlympiadVPeriod", d.validation_period_ms),
            start_points: p.get_int("OlympiadStartPoints", d.start_points),
            weekly_points: p.get_int("OlympiadWeeklyPoints", d.weekly_points),
            max_points: p.get_int("OlympiadMaxPoints", d.max_points),
            classed_participants: p
                .get_number("OlympiadClassedParticipants", d.classed_participants),
            nonclassed_participants: p
                .get_number("OlympiadNonClassedParticipants", d.nonclassed_participants),
            comp_reward_item: p.get_int("OlympiadCompRewItem", d.comp_reward_item),
            mark_per_point: i64::from(p.get_int("OlympiadMarkPerPoint", d.mark_per_point.to_i32())),
            min_matches_for_points: p
                .get_int("OlympiadMinMatchesForPoints", d.min_matches_for_points),
            hero_points: p.get_int("OlympiadHeroPoints", d.hero_points),
            rank_points: [
                p.get_int("OlympiadRank1Points", d.rank_points[0]),
                p.get_int("OlympiadRank2Points", d.rank_points[1]),
                p.get_int("OlympiadRank3Points", d.rank_points[2]),
                p.get_int("OlympiadRank4Points", d.rank_points[3]),
                p.get_int("OlympiadRank5Points", d.rank_points[4]),
            ],
            divider_classed: p.get_int("OlympiadDividerClassed", d.divider_classed),
            divider_nonclassed: p.get_int("OlympiadDividerNonClassed", d.divider_nonclassed),
            max_weekly_matches: p.get_int("OlympiadMaxWeeklyMatches", d.max_weekly_matches),
            competition_days,
            period: p
                .get_string("OlympiadPeriod", "MONTH")
                .trim()
                .parse()
                .unwrap_or(OlympiadPeriod::Unknown),
            period_multiplier: i64::from(
                p.get_int("OlympiadPeriodMultiplier", d.period_multiplier.to_i32()),
            ),
            wait_time_secs: i64::from(p.get_int("OlympiadWaitTime", d.wait_time_secs.to_i32())),
            announce_games: p.get_bool("OlympiadAnnounceGames", d.announce_games),
            show_monthly_winners: p.get_bool("OlympiadShowMonthlyWinners", d.show_monthly_winners),
            log_fights: p.get_bool("OlympiadLogFights", d.log_fights),
            weapon_enchant_limit: p.get_int("OlympiadWeaponEnchantLimit", d.weapon_enchant_limit),
            armor_enchant_limit: p.get_int("OlympiadArmorEnchantLimit", d.armor_enchant_limit),
            restricted_items,
            win_reward: items_list(p.get_string("OlympiadWinReward", "none")),
            loser_reward: items_list(p.get_string("OlympiadLoserReward", "none")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn olympiad(body: &str) -> OlympiadConfig {
        OlympiadConfig::from_parser(&PropertiesParser::from_content("Olympiad.ini", body))
    }

    /// The key counts Sunday = 1; the season clock is 0-indexed. Off by one
    /// here moves every match day.
    #[test]
    fn competition_days_shift_out_of_calendar_numbering() {
        let default = OlympiadConfig::default().competition_days;
        for (raw, expected, why) in [
            ("1, 7", vec![0, 6], "Sunday and Saturday"),
            ("x,2", vec![1], "junk skipped, Monday kept"),
            ("", default, "no day at all keeps the default"),
        ] {
            let cfg = olympiad(&format!("OlympiadCompetitionDays = {raw}\n"));
            assert_eq!(cfg.competition_days, expected, "{why}: {raw:?}");
        }
    }

    #[test]
    fn a_reward_list_is_pairs_or_none() {
        let cfg = olympiad("OlympiadWinReward = 57,100;5575, 2\nOlympiadLoserReward = None\n");
        assert_eq!(cfg.win_reward, vec![(57, 100), (5575, 2)]);
        commons::assert_empty!(cfg.loser_reward);
    }

    #[test]
    fn the_season_clock_reads_its_units() {
        let cfg = olympiad(
            "OlympiadStartTime = 18\nOlympiadMin = 30\n\
             OlympiadVPeriod = 172800000\nOlympiadPeriod = WEEK\n",
        );
        assert_eq!(cfg.comp_start_ms_of_day(), 66_600_000, "18:30");
        assert_eq!(cfg.validation_days(), 2);
        assert_eq!(cfg.period, OlympiadPeriod::Week);
        assert_eq!(
            olympiad("OlympiadPeriod = DECADE\n").period,
            OlympiadPeriod::Unknown,
            "no case of Java's switch"
        );
    }
}
