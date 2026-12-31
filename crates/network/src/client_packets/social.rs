use commons::network::PacketReader;
use commons::number::ToNumber;

pub struct RequestSendPost {
    pub receiver: String,
    pub is_cod: bool,
    pub subject: String,
    pub text: String,
    /// The declared count; the handler applies the `MAX_ITEM_IN_PACKET` cap to
    /// it.
    pub attach_count: i32,
    pub items: Vec<(i32, i64)>,
    pub req_adena: i64,
}

impl RequestSendPost {
    pub const MAX_ATTACHMENTS: usize = 8;
    const BATCH_LENGTH: usize = 12;

    /// Never refuses a malformed attachment list: a bad count or line stops the
    /// read, and the mail goes on with no items and price 0. A negative price
    /// clears the items, and the handler refuses the mail.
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

/// The target name is sent only for WHISPER (2).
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

#[must_use]
pub fn read_bypass_command(body_after_opcode: &[u8]) -> Option<String> {
    PacketReader::new(body_after_opcode).read_string()
}

#[must_use]
pub fn read_bbs_write(body_after_opcode: &[u8]) -> Option<[String; 6]> {
    PacketReader::new(body_after_opcode).read_string_array()
}

/// The caller adds the `admin_` prefix.
#[must_use]
pub fn read_build_command(body_after_opcode: &[u8]) -> Option<String> {
    PacketReader::new(body_after_opcode)
        .read_string()
        .map(|s| s.trim().to_string())
}

#[must_use]
pub fn read_user_command(body_after_opcode: &[u8]) -> Option<i32> {
    PacketReader::new(body_after_opcode).read_i32()
}

/// The answer is 1 for yes, 0 for no.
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

#[must_use]
pub fn read_name(body_after_opcode: &[u8]) -> Option<String> {
    PacketReader::new(body_after_opcode).read_string()
}

#[must_use]
pub fn read_friend_answer(body_after_opcode: &[u8]) -> Option<i32> {
    let mut r = PacketReader::new(body_after_opcode);
    r.read_u8()?;
    r.read_i32()
}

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
