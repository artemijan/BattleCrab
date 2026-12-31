//! The Royal Training Camp's server packets. The flow is in
//! `game_loop::character::training_camp`.

use super::opcodes;
use commons::network::{
    Field::{F64, I32},
    Opcode,
};
use commons::number::ToNumber;

/// `ExTrainingZone_Admission`: minutes trained so far, seconds left, and the
/// exp and sp a minute of training is worth.
#[must_use]
pub fn ex_training_zone_admission(
    elapsed_minutes: i64,
    remaining_seconds: i64,
    max_exp: f64,
    max_sp: f64,
) -> Vec<u8> {
    opcodes::EX_TRAINING_ZONE_ADMISSION.packet(&[
        I32(elapsed_minutes.to_i32()),
        I32(remaining_seconds.to_i32()),
        F64(max_exp),
        F64(max_sp),
    ])
}

/// `ExTrainingZone_Leaving`.
#[must_use]
pub fn ex_training_zone_leaving() -> Vec<u8> {
    opcodes::EX_TRAINING_ZONE_LEAVING.packet(&[])
}
