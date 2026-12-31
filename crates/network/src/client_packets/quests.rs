use super::party::read_named;
use commons::network::PacketReader;

pub struct RequestTutorialLinkHtml {
    pub bypass: String,
}

impl RequestTutorialLinkHtml {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let after_unused_int = body_after_opcode.get(4..)?;
        read_named(after_unused_int, |bypass| Self { bypass })
    }
}

pub struct RequestTutorialPassCmd {
    pub bypass: String,
}

impl RequestTutorialPassCmd {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        read_named(body_after_opcode, |bypass| Self { bypass })
    }
}

pub struct RequestTutorialQuestionMark {
    pub number: i32,
}

impl RequestTutorialQuestionMark {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        r.read_u8()?;
        r.read_i32().map(|number| Self { number })
    }
}

pub struct RequestQuestAbort {
    pub quest_id: i32,
}

impl RequestQuestAbort {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let [quest_id] = PacketReader::new(body_after_opcode).read_i32_array()?;
        Some(Self { quest_id })
    }
}
