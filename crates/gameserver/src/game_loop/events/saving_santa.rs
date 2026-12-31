//! The Saving Santa event's state (`World::saving_santa`). The event itself is
//! the script `scripts::events::saving_santa`, started as a long-time event; the state
//! lives here so that `World` does not name the script.

use std::collections::HashMap;
#[derive(Debug)]
pub struct SavingSantaState {
    pub(crate) santa_free: bool,
    /// The next present is the big one.
    pub(crate) jackpot: bool,
    /// The turkey has challenged and not yet shown his hand.
    pub(crate) open_for_challenge: bool,
    /// What he is about to show.
    pub(crate) choice: i32,
    pub(crate) thomas: i32,
    /// Account → when Santa last came.
    pub(crate) visited: rustc_hash::FxHashMap<String, i64>,
}

impl Default for SavingSantaState {
    fn default() -> Self {
        Self {
            santa_free: true,
            jackpot: false,
            open_for_challenge: false,
            choice: 0,
            thomas: 0,
            visited: HashMap::default(),
        }
    }
}

#[cfg(test)]
impl SavingSantaState {
    pub(crate) fn is_open(&self) -> bool {
        self.open_for_challenge
    }
    pub(crate) fn set_choice(&mut self, choice: i32) {
        self.choice = choice;
    }
}
