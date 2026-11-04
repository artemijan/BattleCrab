//! `AttendanceRewards.ini` (Java `AttendanceRewardsConfig`): the attendance
//! check (`game_loop::character::attendance`). Off in this dist.

use commons::config::PropertiesParser;

pub const ATTENDANCE_CONFIG_FILE: &str = "config/AttendanceRewards.ini";

#[derive(Debug, Clone)]
pub struct AttendanceRewardsConfig {
    /// `EnableAttendanceRewards` (False here).
    pub enabled: bool,
    /// `PremiumOnlyAttendanceRewards`.
    pub premium_only: bool,
    /// `VipOnlyAttendanceRewards`.
    pub vip_only: bool,
    /// `AttendanceRewardsShareAccount`: the progress lives in account
    /// variables, shared by the account's characters.
    pub share_account: bool,
    /// `RewardLCoinCheck`, a byte, sent as `ExVipAttendanceList`'s threshold.
    pub lcoin_check: i8,
    /// `AttendanceRewardDelay`, minutes online before the day's reward.
    pub delay_minutes: i32,
    /// `AttendancePopupStart`: the list at enter-world.
    pub popup_start: bool,
    /// `AttendancePopupWindow`: the list again when the reward is ready.
    pub popup_window: bool,
    /// `AttendanceRewardsLoop`: past the last day, start over.
    pub rewards_loop: bool,
    /// `AttendanceRewardsMatchRealDays`: each day is a calendar day.
    pub match_real_days: bool,
    /// `AttendanceCycleStartDay`: the real-days cycle's day of the month.
    pub cycle_start_day: i32,
}

impl Default for AttendanceRewardsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            premium_only: false,
            vip_only: false,
            share_account: false,
            lcoin_check: 26,
            delay_minutes: 30,
            popup_start: true,
            popup_window: false,
            rewards_loop: false,
            match_real_days: false,
            cycle_start_day: 1,
        }
    }
}

impl AttendanceRewardsConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, ATTENDANCE_CONFIG_FILE);
        let d = Self::default();
        Self {
            enabled: p.get_bool("EnableAttendanceRewards", d.enabled),
            premium_only: p.get_bool("PremiumOnlyAttendanceRewards", d.premium_only),
            vip_only: p.get_bool("VipOnlyAttendanceRewards", d.vip_only),
            share_account: p.get_bool("AttendanceRewardsShareAccount", d.share_account),
            // `getByte`: a value that does not fit a byte takes the default.
            lcoin_check: p
                .get_string("RewardLCoinCheck", "")
                .trim()
                .parse()
                .unwrap_or(d.lcoin_check),
            delay_minutes: p.get_int("AttendanceRewardDelay", d.delay_minutes),
            popup_start: p.get_bool("AttendancePopupStart", d.popup_start),
            popup_window: p.get_bool("AttendancePopupWindow", d.popup_window),
            rewards_loop: p.get_bool("AttendanceRewardsLoop", d.rewards_loop),
            match_real_days: p.get_bool("AttendanceRewardsMatchRealDays", d.match_real_days),
            cycle_start_day: p.get_int("AttendanceCycleStartDay", d.cycle_start_day),
        }
    }
}
