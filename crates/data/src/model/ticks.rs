//! Milliseconds to game-loop ticks: the one conversion every timer uses.
//!
//! The game loop runs at 10 ticks/s, so a tick is 100 ms.

/// A millisecond duration, in whichever integer type it arrived as.
///
/// Java measures every delay in `long` ms; the port receives them as `i64`
/// (`now_millis` arithmetic), `u64` (constants and elapsed spans) or `i32`
/// (datapack attributes and config keys). A single concrete parameter type
/// makes callers cast to fit it, and the casts are where the bugs live —
/// `castle` carried a real `rate.min(i32::MAX as i64) as i32`.
///
/// `Into<u64>` cannot express this: `i32` and `i64` do not implement it, and
/// they are the two most common cases. Negative means "already due" rather
/// than a huge unsigned number, so the signed impls clamp at zero.
pub trait Millis: Copy {
    fn to_millis(self) -> u64;
}

macro_rules! impl_millis {
    (signed: $($t:ty),*) => { $(
        impl Millis for $t {
            fn to_millis(self) -> u64 {
                u64::try_from(self).unwrap_or(0)
            }
        }
    )* };
    (unsigned: $($t:ty),*) => { $(
        impl Millis for $t {
            fn to_millis(self) -> u64 {
                u64::from(self)
            }
        }
    )* };
}

impl_millis!(signed: i32, i64, isize);
impl_millis!(unsigned: u32, u64);

impl Millis for usize {
    fn to_millis(self) -> u64 {
        self as u64
    }
}

/// Round a millisecond duration up to whole 100 ms ticks.
///
/// Rounding **up** is the rule everywhere: a delay landing mid-tick fires on
/// the following one, never early. `0` is therefore `0` — "this tick" — so a
/// caller that must not fire before the next tick says `.max(1)` itself.
pub fn ms_to_ticks<T: Millis>(ms: T) -> u64 {
    ms.to_millis().div_ceil(100)
}

#[cfg(test)]
mod millis_tests {
    use super::ms_to_ticks;

    /// Rounded **up**, so a delay never fires early; a negative delay is due
    /// now rather than 184 million years away (what `as u64` on the raw value
    /// would give); any integer width goes in without a cast at the call site.
    #[test]
    fn milliseconds_round_up_to_ticks() {
        for (ms, ticks) in [(0, 0), (1, 1), (100, 1), (101, 2), (3_000, 30)] {
            assert_eq!(ms_to_ticks(ms), ticks, "{ms} ms");
        }

        assert_eq!(ms_to_ticks(-1), 0, "a negative delay");
        assert_eq!(ms_to_ticks(i32::MIN), 0, "the lowest i32");
        assert_eq!(ms_to_ticks(i64::MIN), 0, "the lowest i64");

        assert_eq!(ms_to_ticks(250i64), 3, "i64");
        assert_eq!(ms_to_ticks(250isize), 3, "isize");
        assert_eq!(ms_to_ticks(250u32), 3, "u32");
        assert_eq!(ms_to_ticks(250u64), 3, "u64");
        assert_eq!(ms_to_ticks(250usize), 3, "usize");
    }
}
