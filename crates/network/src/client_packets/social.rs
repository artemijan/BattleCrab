//! Chat, mail, friends and the html-driven commands (bypass, community
//! board, `//` build commands, user commands).

use commons::network::PacketReader;
use commons::unsigned::ToUnsigned;

/// Port of `clientpackets/RequestSendPost` (G30): recipient, COD flag, subject,
/// body, the attachment list, and the payment-request price.
pub struct RequestSendPost {
    pub receiver: String,
    pub is_cod: bool,
    pub subject: String,
    pub text: String,
    /// The declared attachment count, for the `MAX_ITEM_IN_PACKET` cap the
    /// handler applies (it needs the config).
    pub attach_count: i32,
    /// `(object id, count)` per attached item; empty when nothing is attached
    /// (Java's `_items == null`).
    pub items: Vec<(i32, i64)>,
    pub req_adena: i64,
}

impl RequestSendPost {
    /// Java's own caps, re-checked in the handler for the ones that carry a
    /// system message.
    pub const MAX_ATTACHMENTS: usize = 8;
    /// One attachment line: object id + count.
    const BATCH_LENGTH: usize = 12;

    /// Java's `readImpl` never refuses the packet: a malformed attachment
    /// list stops the read early and the mail goes on with no items and the
    /// payment request still at 0. A count that is negative or does not match
    /// the bytes left stops it before the items; an item with an object id or
    /// count below 1 stops it after them. A negative payment request clears
    /// the items (and the handler then refuses the mail).
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let receiver = r.read_string()?;
        let is_cod = r.read_i32()? != 0;
        let subject = r.read_string()?;
        let text = r.read_string()?;
        let attach_count = r.read_i32()?;
        let mut pkt = Self {
            receiver,
            is_cod,
            subject,
            text,
            attach_count,
            items: Vec::new(),
            req_adena: 0,
        };
        if attach_count < 0 || attach_count.to_usize() * Self::BATCH_LENGTH + 8 != r.remaining() {
            return Some(pkt);
        }
        for _ in 0..attach_count {
            let object_id = r.read_i32()?;
            let count = r.read_i64()?;
            if object_id < 1 || count < 1 {
                pkt.items.clear();
                return Some(pkt);
            }
            pkt.items.push((object_id, count));
        }
        pkt.req_adena = r.read_i64()?;
        if pkt.req_adena < 0 {
            pkt.items.clear();
        }
        Some(pkt)
    }
}

/// Port of `RequestDeleteReceivedPost` / `RequestDeleteSentPost` (G30): a
/// count-prefixed list of message ids.
pub struct DeletePostList {
    pub message_ids: Vec<i32>,
}

impl DeletePostList {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let count = r.read_i32()?;
        if count <= 0 || count > 240 {
            return None;
        }
        let mut message_ids = Vec::with_capacity(count.to_usize());
        for _ in 0..count {
            message_ids.push(r.read_i32()?);
        }
        Some(Self { message_ids })
    }
}

/// Port of `clientpackets/Say2`: chat text, channel (`ChatType` client id),
/// and — for WHISPER (2) only — the target player name.
pub struct Say2 {
    pub text: String,
    pub chat_type: i32,
    pub target: Option<String>,
}

impl Say2 {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let mut r = PacketReader::new(body_after_opcode);
        let text = r.read_string()?;
        let chat_type = r.read_i32()?;
        let target = if chat_type == data::enums::ChatType::Whisper.client_id() {
            Some(r.read_string()?)
        } else {
            None
        };
        Some(Self {
            text,
            chat_type,
            target,
        })
    }
}

/// Port of `clientpackets/RequestBypassToServer` — one command string, sent
/// by the client when an HTML `action="bypass -h …"` link is clicked (the
/// `bypass -h ` prefix is stripped client-side; the command arrives bare).
#[must_use]
pub fn read_bypass_command(body_after_opcode: &[u8]) -> Option<String> {
    PacketReader::new(body_after_opcode).read_string()
}

/// Port of `clientpackets/RequestBBSwrite.readImpl` — a board write/submit:
/// the target `url` plus five string arguments. `CommunityBoardHandler`
/// maps the `url` (`Topic`/`Post`/`Region`/`Notice`) to a `_bbs*` write
/// command; anything else answers a "not implemented" page.
#[must_use]
pub fn read_bbs_write(body_after_opcode: &[u8]) -> Option<[String; 6]> {
    PacketReader::new(body_after_opcode).read_string_array()
}

/// Port of `clientpackets/SendBypassBuildCmd.readImpl` — one command string for
/// the `//command` GM bar, trimmed. The `admin_` prefix is added by the caller
/// (Java's `useAdminCommand(player, "admin_" + cmd, true)`).
#[must_use]
pub fn read_build_command(body_after_opcode: &[u8]) -> Option<String> {
    PacketReader::new(body_after_opcode)
        .read_string()
        .map(|s| s.trim().to_string())
}

/// Port of `clientpackets/BypassUserCmd` — the `/command` bar's int command id.
#[must_use]
pub fn read_user_command(body_after_opcode: &[u8]) -> Option<i32> {
    PacketReader::new(body_after_opcode).read_i32()
}

/// Port of `clientpackets/DlgAnswer` — the client's reply to a `ConfirmDlg`:
/// the echoed message id, the answer (1 = yes, 0 = no), and the requester id.
pub struct DlgAnswer {
    pub message_id: i32,
    pub accepted: bool,
    pub requester_id: i32,
}

impl DlgAnswer {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let [message_id, answer, requester_id] =
            PacketReader::new(body_after_opcode).read_i32_array()?;
        Some(Self {
            message_id,
            accepted: answer == 1,
            requester_id,
        })
    }
}

/// `RequestOustPartyMember` / `RequestChangePartyLeader` — one name.
#[must_use]
pub fn read_name(body_after_opcode: &[u8]) -> Option<String> {
    PacketReader::new(body_after_opcode).read_string()
}

/// `RequestAnswerFriendInvite` — a pad byte, then the response int.
#[must_use]
pub fn read_friend_answer(body_after_opcode: &[u8]) -> Option<i32> {
    let mut r = PacketReader::new(body_after_opcode);
    r.read_u8()?;
    r.read_i32()
}

/// Port of `clientpackets/friend/RequestSendFriendMsg`.
pub struct RequestSendFriendMsg {
    pub message: String,
    pub receiver: String,
}

impl RequestSendFriendMsg {
    #[must_use]
    pub fn read(body_after_opcode: &[u8]) -> Option<Self> {
        let [message, receiver] = PacketReader::new(body_after_opcode).read_string_array()?;
        Some(Self { message, receiver })
    }
}
