//! `serverpackets/alchemy`.

use super::opcodes;
use commons::network::{
    Field::{I32, U8},
    Opcode,
};
use commons::number::ToNumber;

/// `TryMixCubeType`, what became of the mix. The port sends three of the six.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CubeOutcome {
    SuccessNormal = 0,
    FailItemWrong = 3,
    FailSkillWrong = 4,
}

/// `TryMixCubeResultType`: why an item came out of the cube.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CubeShare {
    Normal,
    Bonus,
    Extra,
}

/// `ExAlchemyConversion`; two zeros are a failure.
#[must_use]
pub fn ex_alchemy_conversion(made: i32, spoiled: i32) -> Vec<u8> {
    opcodes::EX_ALCHEMY_CONVERSION.packet(&[
        U8(u8::from(made == 0 && spoiled == 0)),
        I32(made),
        I32(spoiled),
    ])
}

/// `ExTryMixCube`: `(why, item, count)` of each.
#[must_use]
pub fn ex_try_mix_cube(outcome: CubeOutcome, items: &[(CubeShare, i32, i64)]) -> Vec<u8> {
    let mut w = opcodes::EX_TRY_MIX_CUBE.writer();
    w.write_u8(outcome as u8);
    w.write_i32(items.len().to_i32());
    for &(share, item, count) in items {
        w.write_u8(share as u8);
        w.write_i32(item);
        w.write_i64(count);
    }
    w.into_bytes()
}
