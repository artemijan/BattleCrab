//! A signed number where an unsigned one is needed: an index, a length, a
//! delay.
//!
//! Java has no unsigned types, so counts and levels are `i32` and `i64` here
//! too. `as` turns a negative one into a huge number; these make it 0. For
//! bits rather than an amount, use `cast_unsigned()`.

/// The amount, 0 when it is negative, and the target's largest value when it
/// is too big for it.
pub trait ToUnsigned: Copy {
    fn to_usize(self) -> usize;
    fn to_u64(self) -> u64;
    fn to_u32(self) -> u32;
    fn to_u8(self) -> u8;
}

macro_rules! to_unsigned {
    ($($signed:ty),*) => { $(
        impl ToUnsigned for $signed {
            fn to_usize(self) -> usize {
                usize::try_from(self.max(0)).unwrap_or(usize::MAX)
            }
            fn to_u64(self) -> u64 {
                u64::try_from(self.max(0)).unwrap_or(u64::MAX)
            }
            fn to_u32(self) -> u32 {
                u32::try_from(self.max(0)).unwrap_or(u32::MAX)
            }
            fn to_u8(self) -> u8 {
                u8::try_from(self.max(0)).unwrap_or(u8::MAX)
            }
        }
    )* };
}

to_unsigned!(i8, i16, i32, i64);

#[cfg(test)]
mod tests {
    use super::ToUnsigned;

    #[test]
    fn a_negative_amount_is_none_and_a_big_one_the_most_there_is() {
        assert_eq!((7i32.to_usize(), 7i64.to_u64()), (7, 7));
        assert_eq!((-1i32).to_usize(), 0, "not 18 quintillion");
        assert_eq!(((-1i64).to_u64(), i64::MIN.to_u32()), (0, 0));
        assert_eq!(i64::MAX.to_u32(), u32::MAX);
        assert_eq!((255i32.to_u8(), 256i32.to_u8()), (255, 255));
    }
}
