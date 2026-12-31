use commons::network::PacketReader;

/// `shift_pressed`: an out-of-range cast is cancelled instead of walking into
/// range.
pub struct RequestMagicSkillUse {
    pub magic_id: i32,
    pub ctrl_pressed: bool,
    pub shift_pressed: bool,
}

impl RequestMagicSkillUse {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let magic_id = r.read_i32()?;
        let ctrl_pressed = r.read_i32()? != 0;
        let shift_pressed = r.read_u8().is_some_and(|b| b != 0);
        Some(Self {
            magic_id,
            ctrl_pressed,
            shift_pressed,
        })
    }
}

pub struct RequestExMagicSkillUseGround {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub skill_id: i32,
    pub ctrl_pressed: bool,
    pub shift_pressed: bool,
}

impl RequestExMagicSkillUseGround {
    #[must_use]
    pub fn read(ex_body: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(ex_body);
        let [x, y, z, skill_id] = r.read_i32_array()?;
        let ctrl_pressed = r.read_i32()? != 0;
        let shift_pressed = r.read_u8().is_some_and(|b| b != 0);
        Some(Self {
            x,
            y,
            z,
            skill_id,
            ctrl_pressed,
            shift_pressed,
        })
    }
}

pub struct RequestAcquireSkill {
    pub skill_id: i32,
    pub skill_level: i32,
    pub acquire_type: i32,
}

impl RequestAcquireSkill {
    pub const CLASS: i32 = 0;
    pub const PLEDGE: i32 = 2;
    pub const SUBPLEDGE: i32 = 3;

    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let skill_id = r.read_i32()?;
        let skill_level = r.read_i32()?;
        let acquire_type = r.read_i32()?;
        if acquire_type == Self::SUBPLEDGE {
            r.read_i32()?;
        }
        Some(Self {
            skill_id,
            skill_level,
            acquire_type,
        })
    }
}

fn read_click(body: &[u8]) -> Option<(i32, u8)> {
    let mut r = PacketReader::new(body);
    let [object_id, _origin_x, _origin_y, _origin_z] = r.read_i32_array()?;
    Some((object_id, r.read_u8()?))
}

pub struct Action {
    pub object_id: i32,
    pub action_id: u8,
}

impl Action {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let (object_id, action_id) = read_click(body_after_opcode)?;
        Some(Self {
            object_id,
            action_id,
        })
    }
}

/// The trailing `attackId` byte is 1 on a shift-click: such an attack does not
/// chase.
pub struct AttackRequest {
    pub object_id: i32,
    pub shift: bool,
}

impl AttackRequest {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let (object_id, attack_id) = read_click(body_after_opcode)?;
        let shift = attack_id == 1;
        Some(Self { object_id, shift })
    }
}

/// 0 = to village.
pub struct RequestRestartPoint {
    pub point_type: i32,
}

impl RequestRestartPoint {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let [point_type] = PacketReader::new(body_after_opcode).read_i32_array()?;
        Some(Self { point_type })
    }
}

/// A nonzero flag asks for the target to be cleared.
pub struct RequestTargetCanceld {
    pub target_lost: bool,
}

impl RequestTargetCanceld {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let target_lost = r.read_i16()? != 0;
        Some(Self { target_lost })
    }
}

/// `object_id` is whose buff it is: the player, the pet or a servitor.
pub struct RequestDispel {
    pub object_id: i32,
    pub skill_id: i32,
    pub skill_level: i32,
    pub skill_sub_level: i32,
}

impl RequestDispel {
    /// `ex_body` is the body after the 2-byte sub-opcode.
    #[must_use]
    pub fn read(ex_body: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(ex_body);
        let object_id = r.read_i32()?;
        let skill_id = r.read_i32()?;
        let skill_level = i32::from(r.read_i16()?);
        let skill_sub_level = i32::from(r.read_i16()?);
        Some(Self {
            object_id,
            skill_id,
            skill_level,
            skill_sub_level,
        })
    }
}

#[must_use]
pub fn read_symbol_id(body: &[u8]) -> Option<i32> {
    PacketReader::new(body).read_i32()
}

#[must_use]
pub fn read_duel_start(body: &[u8]) -> Option<(String, i32)> {
    let mut r = PacketReader::new(body);
    let name = r.read_string()?;
    let party_duel = r.read_i32().unwrap_or(0);
    Some((name, party_duel))
}

/// `(partyDuel, response)`, with an unused field between them. Response 1
/// accepts, -1 is an automatic refusal, anything else declines.
#[must_use]
pub fn read_duel_answer(body: &[u8]) -> Option<(i32, i32)> {
    let mut r = PacketReader::new(body);
    let party_duel = r.read_i32()?;
    let _unused = r.read_i32()?;
    Some((party_duel, r.read_i32()?))
}

#[derive(Debug, Clone, Copy)]
pub struct RequestActionUse {
    pub action_id: i32,
    pub ctrl_pressed: bool,
    pub shift_pressed: bool,
}

impl RequestActionUse {
    #[must_use]
    pub fn read(body: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body);
        let action_id = r.read_i32()?;
        let ctrl_pressed = r.read_i32()? == 1;
        let shift_pressed = r.read_u8()? == 1;
        Some(Self {
            action_id,
            ctrl_pressed,
            shift_pressed,
        })
    }
}
