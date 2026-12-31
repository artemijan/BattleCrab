//! DB: one `character_quests` row per variable; the state is stored under
//! `<state>` as `Start`/`Started`/`Completed`.

use rustc_hash::FxHashMap;

/// `CREATED` persists as `"Start"`, not `"Created"`.
pub mod state {
    pub const CREATED: u8 = 0;
    pub const STARTED: u8 = 1;
    pub const COMPLETED: u8 = 2;

    #[must_use]
    pub fn name(state: u8) -> &'static str {
        match state {
            STARTED => "Started",
            COMPLETED => "Completed",
            _ => "Start",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> u8 {
        match name {
            "Started" => STARTED,
            "Completed" => COMPLETED,
            _ => CREATED,
        }
    }
}

pub const STATE_VAR: &str = "<state>";
pub const COND_VAR: &str = "cond";
pub const FLAGS_VAR: &str = "__compltdStateFlags";
pub const MEMO_VAR: &str = "memoState";
pub const RESTART_VAR: &str = "restartTime";

#[derive(Debug, Clone, Default)]
pub struct QuestState {
    pub state: u8,
    pub vars: FxHashMap<String, String>,
}

impl QuestState {
    #[must_use]
    pub fn is_created(&self) -> bool {
        self.state == state::CREATED
    }

    #[must_use]
    pub fn is_started(&self) -> bool {
        self.state == state::STARTED
    }

    #[must_use]
    pub fn is_completed(&self) -> bool {
        self.state == state::COMPLETED
    }

    /// Missing or non-numeric reads as 0.
    #[must_use]
    pub fn get_int(&self, var: &str) -> i32 {
        self.vars.get(var).and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    #[must_use]
    pub fn cond(&self) -> i32 {
        if self.is_started() {
            self.get_int(COND_VAR)
        } else {
            0
        }
    }

    #[must_use]
    pub fn is_now_available(&self, now_ms: i64) -> bool {
        self.vars
            .get(RESTART_VAR)
            .and_then(|v| v.parse::<i64>().ok())
            .is_some_and(|t| t <= now_ms)
    }

    #[must_use]
    pub fn is_cond(&self, condition: i32) -> bool {
        self.cond() == condition
    }

    /// The value `QuestList` sends: normally cond itself; with bit 31 set the
    /// column holds a skipped-step flag word, reduced to its highest step.
    #[must_use]
    pub fn cond_bit_set(&self) -> i32 {
        if !self.is_started() {
            return 0;
        }
        let mut val = self.get_int(COND_VAR);
        if (val.cast_unsigned() & 0x8000_0000) != 0 {
            val &= 0x7fff_ffff;
            for i in 1..32 {
                val >>= 1;
                if val == 0 {
                    val = i;
                    break;
                }
            }
        }
        val
    }
}

/// Returns the new flags var (`None` = delete it); `stored` `None` means
/// absent. Bit 31 says skips exist, bit `n - 1` that step `n` was done.
#[must_use]
pub fn updated_cond_flags(cond: i32, old: i32, stored: Option<i32>) -> Option<i32> {
    if cond == old {
        return stored;
    }
    // Steps 1-2 cannot be skipped and steps above 31 cannot be stored, so those
    // start from no flags.
    let out_of_range = !(3..=31).contains(&cond);
    let mut flags = if out_of_range { 0 } else { stored.unwrap_or(0) };

    if flags == 0 {
        if cond > old + 1 {
            flags = 0x8000_0001u32.cast_signed()
                | 1i32.wrapping_shl(old.cast_unsigned()).wrapping_sub(1)
                | 1i32.wrapping_shl((cond - 1).cast_unsigned());
            Some(flags)
        } else if out_of_range {
            None
        } else {
            stored
        }
    } else if cond < old {
        flags &= 1i32.wrapping_shl(cond.cast_unsigned()).wrapping_sub(1);
        if flags == 1i32.wrapping_shl(cond.cast_unsigned()).wrapping_sub(1) {
            None
        } else {
            Some(flags | 0x8000_0001u32.cast_signed())
        }
    } else {
        Some(flags | 1i32.wrapping_shl((cond - 1).cast_unsigned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started_with_cond(cond: &str) -> QuestState {
        let mut qs = QuestState {
            state: state::STARTED,
            ..Default::default()
        };
        qs.vars.insert(COND_VAR.into(), cond.into());
        qs
    }

    #[test]
    fn state_names_round_trip_with_javas_start_quirk() {
        assert_eq!(state::name(state::CREATED), "Start");
        assert_eq!(state::name(state::STARTED), "Started");
        assert_eq!(state::name(state::COMPLETED), "Completed");
        for s in [state::CREATED, state::STARTED, state::COMPLETED] {
            assert_eq!(state::from_name(state::name(s)), s);
        }
        assert_eq!(state::from_name("garbage"), state::CREATED);
    }

    #[test]
    fn cond_reads_zero_unless_started() {
        let mut qs = started_with_cond("2");
        assert_eq!(qs.cond(), 2);
        assert!(qs.is_cond(2));
        qs.state = state::COMPLETED;
        assert_eq!(qs.cond(), 0);
        qs.state = state::CREATED;
        assert_eq!(qs.cond(), 0);
    }

    #[test]
    fn cond_bit_set_passes_plain_conds_and_unpacks_legacy_flag_words() {
        assert_eq!(started_with_cond("3").cond_bit_set(), 3);
        assert_eq!(
            started_with_cond(&0x8000_0007u32.cast_signed().to_string()).cond_bit_set(),
            3
        );
        let w = 0x8000_0001u32.cast_signed() | 1 << 4;
        assert_eq!(started_with_cond(&w.to_string()).cond_bit_set(), 5);
    }

    #[test]
    fn cond_flags_record_only_skipped_steps() {
        for (why, old, stored, cond, want) in [
            ("the first cond stores nothing", 0, None, 1, None),
            ("a step forward stores nothing", 1, None, 2, None),
            ("nor does the next one", 2, None, 3, None),
            (
                "2 to 5 skips 3 and 4: steps 1, 2 and 5 are done",
                2,
                None,
                5,
                Some(0x8000_0013),
            ),
            (
                "moving on keeps marking steps",
                5,
                Some(0x8000_0013),
                6,
                Some(0x8000_0033),
            ),
            (
                "the same cond again changes nothing",
                5,
                Some(0x8000_0013),
                5,
                Some(0x8000_0013),
            ),
            (
                "pushed back to 4 with 2 and 3 still skipped",
                6,
                Some(0x8000_0021),
                4,
                Some(0x8000_0001),
            ),
            (
                "pushed back to a step with no skip before it",
                5,
                Some(0x8000_0017),
                3,
                None,
            ),
            (
                "conds below 3 never carry the word",
                6,
                Some(0x8000_0033),
                2,
                None,
            ),
            (
                "conds above 31 do not fit it",
                31,
                Some(0x8000_0011),
                32,
                None,
            ),
        ] {
            let got = updated_cond_flags(cond, old, stored.map(u32::cast_signed));
            assert_eq!(got, want.map(u32::cast_signed), "{why}");
        }
    }
}
