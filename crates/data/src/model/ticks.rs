/// Negative means already due, so the signed impls clamp at zero instead of
/// wrapping.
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

/// Rounds up, so a delay never fires early; 0 stays 0, so a caller needing the
/// next tick adds `.max(1)`.
pub fn ms_to_ticks<T: Millis>(ms: T) -> u64 {
    ms.to_millis().div_ceil(100)
}

#[cfg(test)]
mod millis_tests {
    use super::ms_to_ticks;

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
