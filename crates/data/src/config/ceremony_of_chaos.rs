//! `CeremonyOfChaos.ini`.

use crate::config::common::parse_tuples_separated_by_semicolon;
use commons::config::PropertiesParser;

const FILE: &str = "config/CeremonyOfChaos.ini";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeremonyOfChaosConfig {
    /// `CoCCompetitionDays`, converted from Java's `Calendar` numbering
    /// (Sunday = 1 … Saturday = 7) to 0-indexed days.
    pub competition_days: Vec<i64>,
    /// `CoCStartTime`: the hour from which matches are held, until midnight.
    pub start_hour: i64,
    pub min_players: usize,
    /// `CoCMaxPlayers`, of one arena.
    pub max_players: usize,
    pub max_arenas: usize,
    /// `(item id, count)` pairs.
    pub winner_rewards: Vec<(i32, i64)>,
    pub best_killer_rewards: Vec<(i32, i64)>,
    pub monthly_winner_rewards: Vec<(i32, i64)>,
    pub monthly_winner_fame: i32,
    pub monthly_winner_clan_reputation: i32,
}

impl Default for CeremonyOfChaosConfig {
    fn default() -> Self {
        Self {
            competition_days: vec![2, 3, 4],
            start_hour: 18,
            min_players: 2,
            max_players: 18,
            max_arenas: 5,
            winner_rewards: vec![(45584, 5), (36333, 1)],
            best_killer_rewards: vec![(35982, 1)],
            monthly_winner_rewards: vec![(35565, 1), (35564, 1)],
            monthly_winner_fame: 5000,
            monthly_winner_clan_reputation: 150_000,
        }
    }
}

impl CeremonyOfChaosConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        let items = |key: &str, default: &str| -> Vec<(i32, i64)> {
            parse_tuples_separated_by_semicolon(&p.get_string(key, default))
        };
        let count = |key: &str, default: usize| p.get_int(key, default as i32).max(1) as usize;
        Self {
            competition_days: p
                .get_string("CoCCompetitionDays", "3,4,5")
                .split(',')
                .filter_map(|day| day.trim().parse::<i64>().ok())
                .map(|day| day - 1)
                .collect(),
            start_hour: i64::from(p.get_int("CoCStartTime", d.start_hour as i32)),
            min_players: count("CoCMinPlayers", d.min_players),
            max_players: count("CoCMaxPlayers", d.max_players),
            max_arenas: count("CoCMaxArenas", d.max_arenas),
            winner_rewards: items("CoCWinnerRewards", "45584,5;36333,1"),
            best_killer_rewards: items("CoCBestKillerRewards", "35982,1"),
            monthly_winner_rewards: items("CoCMonthlyWinnerRewards", "35565,1;35564,1"),
            monthly_winner_fame: p.get_int("CoCMonthlyWinnerFame", d.monthly_winner_fame),
            monthly_winner_clan_reputation: p.get_int(
                "CoCMonthlyWinnerClanReputation",
                d.monthly_winner_clan_reputation,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_shift_counts_clamp_and_rewards_split() {
        let cfg = CeremonyOfChaosConfig::from_parser(&PropertiesParser::from_content(
            "CeremonyOfChaos.ini",
            "CoCCompetitionDays = 1, x,7\n\
             CoCMinPlayers = 0\n\
             CoCWinnerRewards = 57,10; 5575, 2;x\n",
        ));
        assert_eq!(
            cfg.competition_days,
            vec![0, 6],
            "`Calendar`'s Sunday and Saturday, 0-indexed"
        );
        assert_eq!(cfg.min_players, 1, "at least one");
        assert_eq!(cfg.winner_rewards, vec![(57, 10), (5575, 2)]);
    }
}
