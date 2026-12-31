use std::collections::HashMap;
#[derive(Debug)]
pub struct SavingSantaState {
    pub(crate) santa_free: bool,
    pub(crate) jackpot: bool,
    pub(crate) open_for_challenge: bool,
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
