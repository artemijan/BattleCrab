//! Wall-clock housekeeping — the chores that run off the calendar rather than
//! off anything a player did: the daily reset, the scheduled restart,
//! birthday gifts and the server-wide variable store. The in-game clock they
//! read is [`crate::model::game_time`].
//!
//! Java scatters these across `managers/DailyResetManager`, `ServerRestartManager`,
//! `events/CharacterBirthday` and `GlobalVariablesManager`.

pub(crate) mod announcements;
pub(crate) mod birthday;
pub(in crate::game_loop) mod daily_tasks;
pub(crate) mod global_vars;
pub(crate) mod restart;
