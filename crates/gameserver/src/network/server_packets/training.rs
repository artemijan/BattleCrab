//! The Royal Training Camp's server packets. The flow is in
//! [`crate::game_loop::character::training_camp`].

use super::ex;
use super::opcodes;

/// `ExTrainingZone_Admission`: minutes trained so far, seconds left, and the
/// exp and sp a minute of training is worth.
pub fn ex_training_zone_admission(
    elapsed_minutes: i64,
    remaining_seconds: i64,
    max_exp: f64,
    max_sp: f64,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_TRAINING_ZONE_ADMISSION);
    w.write_i32(elapsed_minutes as i32);
    w.write_i32(remaining_seconds as i32);
    w.write_f64(max_exp);
    w.write_f64(max_sp);
    w.into_bytes()
}

/// `ExTrainingZone_Leaving`.
pub fn ex_training_zone_leaving() -> Vec<u8> {
    ex(opcodes::EX_TRAINING_ZONE_LEAVING).into_bytes()
}
