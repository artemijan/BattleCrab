//! What a client was sent.

use super::*;

pub(crate) fn served_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<String> {
    drain(rx).iter().find_map(|p| decode_npc_html(p))
}

/// Whether any packet is a `SystemMessage` with the given id.
pub(crate) fn has_sm(out: &[Vec<u8>], id: i16) -> bool {
    find_sm(out, id).is_some()
}

/// The first system message `id`.
pub(crate) fn find_sm(out: &[Vec<u8>], id: i16) -> Option<&Vec<u8>> {
    out.iter()
        .find(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE && sm_id(p) == id)
}

pub(crate) fn find_ex_opcode(
    out_rx: &mut UnboundedReceiver<bytes::Bytes>,
    opcode: i16,
) -> Option<Vec<u8>> {
    drain(out_rx).into_iter().find(|p| is_ex(p, opcode))
}

/// The `SystemMessage` id of a packet (opcode 0x62 + LE i16 id).
pub(crate) fn sm_id(pkt: &[u8]) -> i16 {
    assert_eq!(
        pkt[0],
        server_packets::opcodes::SYSTEM_MESSAGE,
        "not a SystemMessage: 0x{:02x}",
        pkt[0]
    );
    i16::from_le_bytes([pkt[1], pkt[2]])
}

/// Everything queued on an unbounded channel right now, in send order.
pub(crate) fn drain_rx<T>(rx: &mut UnboundedReceiver<T>) -> Vec<T> {
    let mut out = Vec::new();
    while let Ok(v) = rx.try_recv() {
        out.push(v);
    }
    out
}

/// The outbound queue carries `Bytes` (shared broadcast payloads); tests
/// assert against owned `Vec<u8>`, so materialize here rather than at every
/// assertion.
pub(crate) fn drain(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<Vec<u8>> {
    drain_rx(rx).iter().map(|p| p.to_vec()).collect()
}

/// What `act` makes the client see, without what was waiting before it.
pub(crate) fn seen_after(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    act: impl FnOnce(&mut World),
) -> Vec<Vec<u8>> {
    drain(rx);
    act(world);
    drain(rx)
}

/// How many packets waiting on `rx` carry `opcode`. Drains the queue.
pub(crate) fn drain_count(rx: &mut UnboundedReceiver<bytes::Bytes>, opcode: u8) -> usize {
    count_opcode(&drain(rx), opcode)
}

/// The `EX` packets waiting on `rx` with sub-opcode `sub`. Drains the queue.
pub(crate) fn drain_ex(rx: &mut UnboundedReceiver<bytes::Bytes>, sub: i16) -> Vec<Vec<u8>> {
    drain(rx).into_iter().filter(|p| is_ex(p, sub)).collect()
}

/// The `opcode` packets among `pkts`, each with its place in the order sent.
pub(crate) fn sent_at(pkts: &[Vec<u8>], opcode: u8) -> Vec<(usize, Vec<u8>)> {
    let numbered = pkts.iter().cloned().enumerate();
    numbered.filter(|(_, p)| p[0] == opcode).collect()
}

pub(crate) fn requests(rx: &std::sync::mpsc::Receiver<PathRequest>) -> Vec<PathRequest> {
    rx.try_iter().collect()
}

/// The object id carried by a `CharInfo` (opcode + GC byte + x/y/z/vehicle).
pub(crate) fn char_info_object_id(pkt: &[u8]) -> i32 {
    assert_eq!(pkt[0], server_packets::opcodes::CHAR_INFO);
    i32::from_le_bytes(pkt[18..22].try_into().unwrap())
}

/// The object id carried by a `DeleteObject`.
pub(crate) fn delete_object_id(pkt: &[u8]) -> i32 {
    assert_eq!(pkt[0], server_packets::opcodes::DELETE_OBJECT);
    i32::from_le_bytes(pkt[1..5].try_into().unwrap())
}

pub(crate) fn drain_db(rx: &mut db::CmdRx) -> Vec<db::DbCommand> {
    drain_rx(rx)
}

/// The access levels on their way to the database, as `(character, level)`.
/// Drains the queue.
pub(crate) fn saved_access_levels(rx: &mut db::CmdRx) -> Vec<(i32, i32)> {
    let level_of = |command: db::DbCommand| match command {
        db::DbCommand::SetAccessLevel { char_id, level } => Some((char_id, level)),
        _ => None,
    };
    drain_db(rx).into_iter().filter_map(level_of).collect()
}

/// Parsed `CreatureSay` (test-side): (sender oid, chat type, name, text,
/// whisper tail).
pub(crate) fn parse_creature_say(pkt: &[u8]) -> (i32, i32, String, String, Option<(u8, u8)>) {
    assert_eq!(
        pkt[0],
        server_packets::opcodes::SAY2,
        "not a CreatureSay: 0x{:02x}",
        pkt[0]
    );
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    let oid = r.read_i32().unwrap();
    let ty = r.read_i32().unwrap();
    let name = r.read_string().unwrap();
    assert_eq!(r.read_i32().unwrap(), -1, "NpcString id slot");
    let text = r.read_string().unwrap();
    let tail = r.read_u8().map(|mask| (mask, r.read_u8().unwrap_or(0)));
    (oid, ty, name, text, tail)
}

/// True if `packets` contains one whose first byte is `opcode`.
pub(crate) fn has_opcode(pkts: &[Vec<u8>], opcode: u8) -> bool {
    pkts.iter().any(|p| p[0] == opcode)
}

/// True if `pkt` is an `opcode` packet *about* `object_id` — the shape of the
/// broadcasts that lead with the subject's object id (Attack, Die, `StopMove`,
/// `SocialAction`, `TargetUnselected`, `DeleteObject`, `StatusUpdate`, …). A packet too
/// short to carry the id is simply not a match, rather than a panic.
pub(crate) fn is_for(pkt: &[u8], opcode: u8, object_id: i32) -> bool {
    pkt.len() >= 5
        && pkt[0] == opcode
        && i32::from_le_bytes(pkt[1..5].try_into().unwrap()) == object_id
}

/// The i16 that follows the opcode byte on every packet in `pkts` whose opcode
/// is `opcode` — a `SystemMessage` id, an `EX` sub-opcode, whichever the caller
/// asked for.
pub(crate) fn ids_after_opcode(pkts: &[Vec<u8>], opcode: u8) -> Vec<i16> {
    pkts.iter()
        .filter(|p| p[0] == opcode)
        .map(|p| i16::from_le_bytes([p[1], p[2]]))
        .collect()
}

/// The `RadarControl` markers in `pkts`, as `(show, kind, x, y, z)` — the five
/// ints Java's `Radar.addMarker` writes. It sends a clear leg and a show leg
/// per marker, so a single `addRadar` yields two entries.
pub(crate) fn radar_markers(pkts: &[Vec<u8>]) -> Vec<(i32, i32, i32, i32, i32)> {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::RADAR_CONTROL)
        .map(|p| {
            let mut r = commons::network::PacketReader::new(&p[1..]);
            (
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
                r.read_i32().unwrap(),
            )
        })
        .collect()
}

/// The object id every `opcode` packet in `pkts` leads with — the i32 sibling
/// of [`ids_after_opcode`], over the broadcasts [`is_for`] describes. Packets
/// too short to carry an id are skipped rather than panicking.
pub(crate) fn subject_ids(pkts: &[Vec<u8>], opcode: u8) -> Vec<i32> {
    i32s_at(pkts, opcode, 1)
}

/// The string of a `SystemMessage` whose first parameter is `Text` (the shape
/// `Player.sendMessage(String)` / `send_message` produces). `None` for other
/// packets or non-text messages. Layout: opcode, id(i16), count(u8),
/// type(u8=0 Text), then the UTF-16 string.
pub(crate) fn sysmsg_text(p: &[u8]) -> Option<String> {
    if p.first() != Some(&server_packets::opcodes::SYSTEM_MESSAGE)
        || p.len() < 5
        || p[3] == 0
        || p[4] != 0
    {
        return None;
    }
    commons::network::PacketReader::new(&p[5..]).read_string()
}

/// The id of a `SystemMessage` packet, whatever its parameters. Used where the
/// assertion is about *which* message was sent rather than its text — the
/// generated messages carry typed parameters, so there is no string to match.
pub(crate) fn sysmsg_id(p: &[u8]) -> Option<i16> {
    (p.first() == Some(&server_packets::opcodes::SYSTEM_MESSAGE) && p.len() >= 3)
        .then(|| i16::from_le_bytes([p[1], p[2]]))
}

/// The first `Int` parameter of a `SystemMessage`, walking the parameter list
/// by its type bytes. Lets a test assert on a computed number — a landing
/// chance, say — now that such messages carry typed parameters rather than a
/// pre-formatted sentence.
pub(crate) fn sysmsg_int(p: &[u8]) -> Option<i32> {
    if p.first() != Some(&server_packets::opcodes::SYSTEM_MESSAGE) || p.len() < 4 {
        return None;
    }
    let mut r = commons::network::PacketReader::new(&p[4..]);
    for _ in 0..p[3] {
        match r.read_u8()? {
            1 => return r.read_i32(),
            0 | 12 => {
                r.read_string()?;
            }
            2 | 3 | 5 | 13 => {
                r.read_i32()?;
            }
            4 => {
                r.read_i32()?;
                r.read_i16()?;
                r.read_i16()?;
            }
            6 => {
                r.read_i64()?;
            }
            7 | 16 => {
                for _ in 0..3 {
                    r.read_i32()?;
                }
            }
            _ => return None,
        }
    }
    None
}

/// The string of a packet body that holds an int and then the string.
fn string_after_int(body: &[u8]) -> Option<String> {
    let mut r = commons::network::PacketReader::new(body);
    r.read_i32()?;
    r.read_string()
}

/// Decode a `PlaySound` (0x9E) packet's sound-file string.
pub(crate) fn play_sound_name(pkt: &[u8]) -> Option<String> {
    string_after_int(pkt.strip_prefix(&[server_packets::opcodes::PLAY_SOUND])?)
}

pub(crate) fn sound_names(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| play_sound_name(p)).collect()
}

/// True if `pkt` is the `EX` packet carrying sub-opcode `sub` — the EX-family
/// sibling of [`is_for`]. A packet too short to carry one is not a match,
/// rather than a panic.
pub(crate) fn is_ex(pkt: &[u8], sub: i16) -> bool {
    pkt.len() >= 3
        && pkt[0] == server_packets::opcodes::EX
        && i16::from_le_bytes([pkt[1], pkt[2]]) == sub
}

/// The html of an `ExNpcQuestHtmlMessage` — the quest window a `.htm` quest
/// page ships as, where a `.html` one rides a plain `NpcHtmlMessage` (see
/// [`decode_npc_html`]). `None` for any other packet.
pub(crate) fn decode_quest_html(pkt: &[u8]) -> Option<String> {
    if !is_ex(pkt, server_packets::opcodes::EX_NPC_QUEST_HTML_MESSAGE) {
        return None;
    }
    string_after_int(&pkt[3..])
}

/// The html of whichever packet carried it — a `.html` page rides
/// `NpcHtmlMessage`, a `.htm` one the quest window — so a test that only cares
/// *what* was said can ask once instead of branching on the wrapper.
///
/// The `EX` branch reads the body of **any** extended packet as
/// `(sub-opcode, npc oid, string)`, which is what the call sites this replaced
/// did; [`decode_quest_html`] is the strict form that checks the sub-opcode.
pub(crate) fn decode_any_html(pkt: &[u8]) -> Option<String> {
    decode_npc_html(pkt).or_else(|| decode_quest_html(pkt))
}

/// The first html of either kind waiting on `rx` — [`served_html`] that also
/// takes the quest window.
pub(crate) fn served_any_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<String> {
    drain(rx).iter().find_map(|p| decode_any_html(p))
}

/// [`served_any_html`], empty when none was sent.
pub(crate) fn any_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> String {
    served_any_html(rx).unwrap_or_default()
}

/// The first `NpcHtmlMessage` on `rx` read as text the crude way: the whole
/// packet taken as UTF-8 with the zero bytes dropped, which leaves the UTF-16LE
/// body readable behind a few junk characters from the header. Only good for
/// `contains` checks — [`served_html`] is the proper decode.
pub(crate) fn raw_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<String> {
    drain(rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
        .map(|p| String::from_utf8_lossy(&p).replace('\0', ""))
}

/// The first quest-window html waiting on `rx`, empty when none was sent —
/// [`served_html`]'s counterpart for the quest window. Drains the queue.
pub(crate) fn quest_html(rx: &mut UnboundedReceiver<bytes::Bytes>) -> String {
    drain(rx)
        .iter()
        .find_map(|p| decode_quest_html(p))
        .unwrap_or_default()
}

pub(crate) fn decode_npc_html(pkt: &[u8]) -> Option<String> {
    string_after_int(pkt.strip_prefix(&[server_packets::opcodes::NPC_HTML_MESSAGE])?)
}

/// A dist html page as the server would serve it: read from the datapack under
/// [`data::DIST_GAME`], run through the same strip `HtmCache.loadFile`
/// applies, with `%objectId%` resolved to `object_id`. Comparing against the
/// raw file would fail on the comments and whitespace the cache removes, and
/// asserting "non-empty" would happily accept the *wrong* page.
pub(crate) fn dist_page(relative: &str, object_id: i32) -> String {
    let path = format!("{}{relative}", data::DIST_GAME);
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("dist page {path}"));
    data::htm_cache::strip_htm(&raw).replace("%objectId%", &object_id.to_string())
}

/// [`dist_page`] of a file in the datapack's `data/scripts/{dir}`.
pub(crate) fn script_page(dir: &str, file: &str, npc: i32) -> String {
    dist_page(&format!("data/scripts/{dir}/{file}"), npc)
}

pub(crate) fn compass_code(pkt: &[u8]) -> Option<i32> {
    (pkt[0] == server_packets::opcodes::EX
        && i16::from_le_bytes(pkt[1..3].try_into().unwrap())
            == server_packets::opcodes::EX_SET_COMPASS_ZONE_CODE)
        .then(|| i32::from_le_bytes(pkt[3..7].try_into().unwrap()))
}

pub(crate) fn is_static_object_info(p: &[u8]) -> bool {
    p[0] == server_packets::opcodes::STATIC_OBJECT
}

pub(crate) fn is_door_status(p: &[u8]) -> bool {
    p[0] == server_packets::opcodes::DOOR_STATUS_UPDATE
}

/// The "isClosed" int of either door packet (offsets: `StaticObjectInfo` has
/// it at byte 1+4*5, `DoorStatusUpdate` at 1+4).
pub(crate) fn door_packet_closed(p: &[u8]) -> i32 {
    let off = if is_static_object_info(p) {
        1 + 4 * 5
    } else {
        1 + 4
    };
    i32::from_le_bytes(p[off..off + 4].try_into().unwrap())
}

pub(crate) fn count_system_messages(pkts: &[Vec<u8>]) -> usize {
    count_opcode(pkts, server_packets::opcodes::SYSTEM_MESSAGE)
}

/// The text of an `S1_2` `SystemMessage` (id 1983) — how `sendMessage` reaches
/// the client, and the only way to read a GM command's own feedback in a test.
pub(crate) fn system_message_text(pkt: &[u8]) -> Option<String> {
    if pkt[0] != server_packets::opcodes::SYSTEM_MESSAGE
        || pkt.len() < 5
        || i16::from_le_bytes([pkt[1], pkt[2]]) != server_packets::sm_ids::S1_2
    {
        return None;
    }
    // count(1) + type(1) then a UTF-16LE, NUL-terminated string.
    let body = &pkt[5..];
    let units: Vec<u16> = body
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

/// `true` if any packet is a `SystemMessage` with the given id.
pub(crate) fn has_system_message(pkts: &[Vec<u8>], id: i16) -> bool {
    pkts.iter().any(|p| {
        p[0] == server_packets::opcodes::SYSTEM_MESSAGE
            && p.len() >= 3
            && i16::from_le_bytes([p[1], p[2]]) == id
    })
}

/// The effect count in an `ExUserInfoAbnormalVisualEffect` packet (0xFE:0x158),
/// or `None` if not present. Layout: opcode(1)+sub(2)+objId(4)+transform(4)+count(4).
pub(crate) fn ave_effect_count(pkts: &[Vec<u8>]) -> Option<i32> {
    pkts.iter()
        .find(|p| {
            p[0] == server_packets::opcodes::EX
                && p.len() >= 15
                && i16::from_le_bytes([p[1], p[2]])
                    == server_packets::opcodes::EX_USER_INFO_ABNORMAL_VISUAL_EFFECT
        })
        .map(|p| i32::from_le_bytes([p[11], p[12], p[13], p[14]]))
}

/// The `EtcStatusUpdate` mask byte (0xF9), or `None` if not present. The mask
/// is the packet's last byte; bit 0x01 = message-refusal / silence.
pub(crate) fn etc_status_mask(pkts: &[Vec<u8>]) -> Option<u8> {
    pkts.iter().find(|p| p[0] == 0xF9).map(|p| p[p.len() - 1])
}

pub(crate) fn contains_utf16(pkt: &[u8], needle: &str) -> bool {
    let n: Vec<u8> = needle.encode_utf16().flat_map(u16::to_le_bytes).collect();
    pkt.windows(n.len()).any(|w| w == n)
}

pub(crate) fn got(out: &[Vec<u8>], op: i16) -> bool {
    out.iter().any(|p| is_ex(p, op))
}

pub(crate) fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

pub(crate) fn says(out: &[Vec<u8>], npc_string: i32) -> bool {
    let id = npc_string.to_le_bytes();
    out.iter().any(|p| p.windows(4).any(|w| w == id))
}

/// `(id, progress, status)` rows of the first `ExPledgeMissionInfo`.
pub(crate) fn info(pkts: &[Vec<u8>]) -> Option<Vec<(i32, i32, u8)>> {
    let p = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_MISSION_INFO))?;
    let mut r = commons::network::PacketReader::new(&p[3..]);
    let n = r.read_i32()?;
    Some(
        (0..n)
            .map(|_| {
                (
                    r.read_i32().unwrap(),
                    r.read_i32().unwrap(),
                    r.read_u8().unwrap(),
                )
            })
            .collect(),
    )
}

/// The first text of every system message that begins with one, whatever its
/// id. [`texts`] reads `S1_2` only.
pub(crate) fn sm_texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| sysmsg_text(p)).collect()
}

/// Whether a system message waiting on `rx` has `line` in its text. Drains the
/// queue.
pub(crate) fn told(rx: &mut UnboundedReceiver<bytes::Bytes>, line: &str) -> bool {
    sm_texts(&drain(rx)).iter().any(|t| t.contains(line))
}

/// `ActionFailed` waits on `rx`, and nothing after it.
#[track_caller]
pub(crate) fn assert_only_action_failed(rx: &mut UnboundedReceiver<bytes::Bytes>) {
    let packet = rx.try_recv().expect("a packet is waiting");
    assert_eq!(packet[0], server_packets::opcodes::ACTION_FAIL);
    assert!(rx.try_recv().is_err(), "nothing after ActionFailed");
}

/// The ids of the system messages among `pkts`.
pub(crate) fn sm_ids_of(pkts: &[Vec<u8>]) -> Vec<i16> {
    ids_after_opcode(pkts, server_packets::opcodes::SYSTEM_MESSAGE)
}

/// The bytes read as ints; a tail shorter than one is dropped.
pub(crate) fn i32s(bytes: &[u8]) -> Vec<i32> {
    let (ints, _) = bytes.as_chunks::<4>();
    ints.iter().map(|c| i32::from_le_bytes(*c)).collect()
}

/// The int at byte `at` of every `opcode` packet in `pkts` that reaches so far.
pub(crate) fn i32s_at(pkts: &[Vec<u8>], opcode: u8, at: usize) -> Vec<i32> {
    pkts.iter()
        .filter(|p| p.len() >= at + 4 && p[0] == opcode)
        .map(|p| i32_at(p, at))
        .collect()
}

/// The lines, by id, of the NPCs heard speaking.
pub(crate) fn npc_say_ids(pkts: &[Vec<u8>]) -> Vec<i32> {
    i32s_at(pkts, server_packets::opcodes::NPC_SAY, 9)
}

pub(crate) fn i32_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

/// The first NPC window among `pkts`.
pub(crate) fn html_among(pkts: &[Vec<u8>]) -> Option<String> {
    pkts.iter().find_map(|p| decode_npc_html(p))
}

pub(crate) fn count_opcode(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p.first() == Some(&opcode)).count()
}

/// The mask of the last `UserInfo` among `pkts`.
pub(crate) fn last_user_info_mask(pkts: &[Vec<u8>]) -> Option<[u8; 3]> {
    pkts.iter()
        .rev()
        .find(|p| p[0] == network::user_info::OPCODE_USER_INFO)
        .map(|p| p[11..14].try_into().unwrap())
}

/// The content of a `ShowBoard` packet, past its opcode, the show/hide byte
/// and the eight fixed navigation strings.
pub(crate) fn cb_content(pkt: &[u8]) -> String {
    assert_eq!(
        pkt[0],
        server_packets::opcodes::SHOW_BOARD,
        "a ShowBoard packet"
    );
    let mut r = commons::network::PacketReader::new(&pkt[2..]);
    for _ in 0..8 {
        r.read_string().unwrap();
    }
    r.read_string().unwrap()
}

/// The first `opcode` packet among `pkts`; fails when there is none.
#[track_caller]
pub(crate) fn packet_of(pkts: &[Vec<u8>], opcode: u8) -> &[u8] {
    let found = pkts.iter().find(|p| p.first() == Some(&opcode));
    found.unwrap_or_else(|| panic!("no 0x{opcode:02X} packet was sent"))
}
