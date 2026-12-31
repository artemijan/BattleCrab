/// Clamps to the target's limits; a decimal loses its fraction and NaN is 0.
/// Not for client input, which is checked with `try_from` and refused.
pub trait ToNumber: Copy {
    fn to_i8(self) -> i8;
    fn to_i16(self) -> i16;
    fn to_i32(self) -> i32;
    fn to_i64(self) -> i64;
    fn to_u8(self) -> u8;
    fn to_u16(self) -> u16;
    fn to_u32(self) -> u32;
    fn to_u64(self) -> u64;
    fn to_usize(self) -> usize;
    fn to_f32(self) -> f32;
    fn to_f64(self) -> f64;
}

macro_rules! whole {
    ($($name:ident: $to:ty),*) => { $(
        fn $name(self) -> $to {
            // Only a number out of range fails, so one below 1 is too small.
            <$to>::try_from(self).unwrap_or(if self > 1 { <$to>::MAX } else { <$to>::MIN })
        }
    )* };
}

macro_rules! cast {
    ($($name:ident: $to:ty),*) => { $(
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            clippy::cast_sign_loss,
            reason = "the one place that casts; not every pair of types trips each lint"
        )]
        fn $name(self) -> $to {
            self as $to
        }
    )* };
}

macro_rules! from_whole {
    ($($from:ty),*) => { $(
        impl ToNumber for $from {
            whole!(to_i8: i8, to_i16: i16, to_i32: i32, to_i64: i64);
            whole!(to_u8: u8, to_u16: u16, to_u32: u32, to_u64: u64, to_usize: usize);
            cast!(to_f32: f32, to_f64: f64);
        }
    )* };
}

macro_rules! from_decimal {
    ($($from:ty),*) => { $(
        impl ToNumber for $from {
            cast!(to_i8: i8, to_i16: i16, to_i32: i32, to_i64: i64);
            cast!(to_u8: u8, to_u16: u16, to_u32: u32, to_u64: u64, to_usize: usize);
            cast!(to_f32: f32, to_f64: f64);
        }
    )* };
}

from_whole!(i8, i16, i32, i64, u8, u16, u32, u64, u128, usize);
from_decimal!(f32, f64);

#[cfg(test)]
mod tests {
    use super::ToNumber;

    #[test]
    fn a_number_that_does_not_fit_is_the_closest_one_that_does() {
        assert_eq!((7i32.to_usize(), 7usize.to_i32()), (7, 7));
        assert_eq!((-1i32).to_usize(), 0, "not 18 quintillion");
        assert_eq!(
            (3_000_000_000i64.to_i32(), i64::MIN.to_i32()),
            (i32::MAX, i32::MIN)
        );
        assert_eq!(
            (255i32.to_u8(), 256i32.to_u8(), (-300i32).to_i8()),
            (255, 255, -128)
        );
        assert_eq!(
            (u64::MAX.to_i64(), u128::MAX.to_u64()),
            (i64::MAX, u64::MAX)
        );
    }

    #[test]
    fn a_decimal_loses_its_fraction_and_stops_at_the_limits() {
        assert_eq!((2.9f64.to_i32(), (-2.9f64).to_i32()), (2, -2));
        assert_eq!((1e12f64.to_i32(), (-5.0f64).to_usize()), (i32::MAX, 0));
        assert_eq!(f64::NAN.to_i64(), 0);
    }
}
