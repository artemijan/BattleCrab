//! Quest and tutorial packets.

use super::party::read_named;
use commons::network::PacketReader;

/// Port of `clientpackets/RequestTutorialLinkHtml` (`dS`): a `link` click in
/// the tutorial window — a discarded int, then the bypass string.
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

/// Port of `clientpackets/RequestTutorialPassCmdToServer` (`S`): a `bypass`
/// press in the tutorial window (no leading int, unlike the link packet).
pub struct RequestTutorialPassCmd {
    pub bypass: String,
}

impl RequestTutorialPassCmd {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        read_named(body_after_opcode, |bypass| Self { bypass })
    }
}

/// Port of `clientpackets/RequestTutorialQuestionMark` (`cd`): the leading
/// byte mirrors the mark-type byte 0xA7 writes; only the mark id matters.
pub struct RequestTutorialQuestionMark {
    pub number: i32,
}

impl RequestTutorialQuestionMark {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        r.read_u8()?; // the mark type
        r.read_i32().map(|number| Self { number })
    }
}

/// Port of `clientpackets/RequestQuestAbort` — the quest UI's Abandon button.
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
