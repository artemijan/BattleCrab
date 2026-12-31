//! The unknown-input log: what to do when a client sends something no handler
//! claims — an unrecognised opcode, ex-opcode or `bypass -h` command.
//!
//! # Why this is not just a `warn!` at the dispatch site
//!
//! The inbound side of dispatch is reachable by anything that can complete the
//! handshake, so "the client sent something I don't know" is a statement about
//! *the client*, not about the server. Two consequences the plain log line at
//! each `_ =>` arm got wrong:
//!
//! 1. **Severity.** `error!` puts it in `game_server_error.log`, next to the
//!    failures an operator is paged for. A port scanner sending opcode `0xff`
//!    — not a client opcode at all — is not a server fault, and
//!    training operators to skip that file is worse than logging nothing.
//!    `warn!` is what the bypass router already chose for the same situation.
//!
//! 2. **Rate.** One line per packet, formatted **on the game thread**
//!    (`docs/LOGGING.md`: the non-blocking appender moves the `write(2)` off
//!    thread, not the formatting), with no cap. A socket looping on one
//!    unknown opcode turns the tick budget into log formatting and buries
//!    every real warning in the same file.
//!
//! # What it does instead
//!
//! One line per *distinct* unknown input per connection, up to
//! [`PROBE_LOG_CAP`] distinct inputs, then one closing line and silence.
//!
//! An opcode line carries a hex preview of the body that followed it
//! ([`payload`]). An opcode alone does not say what a client sent — `0xff` is
//! not an opcode this chronicle defines, so the only way to tell a port
//! scanner from a mis-framed real packet is to see the bytes. The preview is
//! *not* part of the dedupe key: the same opcode with a different body stays
//! one line, or a client could spend the whole cap on one opcode.
//!
//! The distinct-key part is deliberate and is what keeps this useful in
//! development: an unported bypass still announces itself exactly once per
//! session, which is how an unported corner of the datapack gets found. The cap is what keeps it useless as an amplifier — a client that
//! wants to write to the log gets [`PROBE_LOG_CAP`] lines and no more, for a
//! bounded `PROBE_LOG_CAP * 8` bytes of state.
//!
//! The state rides on `Session` next to the flood protectors, and for the same
//! reason they do: it must survive the connection's state transitions, or the
//! cap resets every time a client bounces to character select and back.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use tracing::warn;

/// How many *distinct* unknown inputs one connection may put in the log.
///
/// Sized for the development case rather than the abuse case: a client
/// exercising an unported NPC dialog trips a handful of distinct bypasses in
/// one session and all of them should be visible. Past that the connection has
/// stopped being informative — the same 32 names are already on the record,
/// and a 33rd tells an operator nothing the first 32 did not.
pub const PROBE_LOG_CAP: usize = 32;

/// Longest client-supplied command echoed into a log line.
///
/// The bypass string is attacker-controlled and reaches a plain-text sink
/// (`game_server_error.log`), so it is bounded here rather than trusted to be
/// dialog-sized.
const MAX_ECHO: usize = 80;

/// The bound on a refusal's detail: the server's own sentence, with the
/// client's values inside it.
const MAX_REFUSAL_ECHO: usize = 200;

/// How many bytes of an unhandled packet's body are hex-dumped into its line.
///
/// Enough to identify what the packet actually was — an extended packet's
/// sub-opcode, a string's length prefix, a leading int — without putting a
/// client-sized frame in the log. The line already carries the full length, so
/// what is lost to truncation is the tail, not the fact that there was one.
const MAX_PAYLOAD_PREVIEW: usize = 16;

/// What kind of unknown input this was — the log line's subject, and part of
/// the dedupe key so opcode `0x32` and ex-opcode `0x0032` do not collide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe<'a> {
    /// An opcode with no arm in `dispatch::on_packet`, and the packet body
    /// that followed it (logged as hex — see [`payload`]).
    Opcode(u8, &'a [u8]),
    /// A `0xD0` sub-opcode with no arm in `dispatch::on_ex_packet`, and the
    /// body that followed the sub-opcode.
    ExOpcode(u16, &'a [u8]),
    /// A `bypass -h` command the router has no branch for. Deduped on the
    /// leading verb, so `Foo 1` and `Foo 2` are one entry; the first sighting
    /// logs the whole command.
    Bypass(&'a str),
    /// A request the server recognised and refused because what it carried
    /// cannot come from a well-behaved client: an item the sender does not
    /// own, a list that does not exist, a malformed argument. Deduped on
    /// `kind`, so one connection writes one line per kind of misuse however
    /// many times, and with however many different details, it repeats it.
    Refused { kind: &'static str, detail: &'a str },
}

impl Probe<'_> {
    /// The dedupe key. Tagged per variant, and for a bypass a hash of the verb
    /// rather than the string itself — the set is bounded state, so it must not
    /// store client-sized keys.
    fn key(&self) -> u64 {
        match *self {
            Probe::Opcode(op, _) => u64::from(op),
            Probe::ExOpcode(sub, _) => 1 << 32 | u64::from(sub),
            Probe::Bypass(cmd) => {
                let verb = cmd.split_whitespace().next().unwrap_or("");
                2 << 32 | u64::from(fnv1a32(verb))
            }
            Probe::Refused { kind, .. } => 3 << 32 | u64::from(fnv1a32(kind)),
        }
    }
}

/// FNV-1a over the verb's bytes. A hash and not the string because the set is
/// the memory bound: a collision costs one missed log line, a stored key costs
/// whatever the client chose to send.
fn fnv1a32(s: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in s.as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Render a client-supplied string for a log line: control characters escaped
/// so it cannot forge a line in the plain-text sink, and truncated so it cannot
/// flood one.
fn echo(s: &str) -> String {
    echo_up_to(s, MAX_ECHO)
}

/// [`echo`] with its own bound. A refusal's detail is the server's sentence
/// with the client's values inside it, so it gets room for the sentence.
fn echo_up_to(s: &str, max: usize) -> String {
    let mut out = String::with_capacity(s.len().min(max) + 3);
    for c in s.chars().take(max) {
        match c {
            '\n' | '\r' | '\t' => out.push_str(&c.escape_default().to_string()),
            c if c.is_control() => out.push('\u{fffd}'),
            c => out.push(c),
        }
    }
    if s.chars().nth(max).is_some() {
        out.push('…');
    }
    out
}

/// Render an unhandled packet's body for a log line: its length, then the
/// first [`MAX_PAYLOAD_PREVIEW`] bytes in hex.
///
/// **Hex and not raw bytes** for the reason [`echo`] escapes its string — this
/// is client-chosen content reaching a plain-text sink, and hex cannot forge a
/// line. The length is outside the preview because it is the part that stays
/// true when the preview is truncated: a one-byte packet and a 300-byte packet
/// carrying the same opening bytes are different things.
fn payload(body: &[u8]) -> String {
    if body.is_empty() {
        return "empty".to_string();
    }
    let mut out = String::with_capacity(MAX_PAYLOAD_PREVIEW * 3 + 16);
    let _ = write!(out, "{} B [", body.len());
    for (i, b) in body.iter().take(MAX_PAYLOAD_PREVIEW).enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let _ = write!(out, "{b:02x}");
    }
    if body.len() > MAX_PAYLOAD_PREVIEW {
        out.push_str(" …");
    }
    out.push(']');
    out
}

/// Per-connection record of which unknown inputs have already been logged.
///
/// Lives on `Session` (see the module docs) and is empty for every well-behaved
/// client, which is all of them — the `BTreeSet` allocates only once a
/// connection actually sends something unrecognised.
#[derive(Debug, Clone, Default)]
pub struct ProbeLog {
    seen: BTreeSet<u64>,
    /// Set once the cap is announced, so the closing line is logged once and
    /// not on every further probe.
    capped: bool,
}

impl ProbeLog {
    /// Log `probe` if this connection has not been told about it yet.
    ///
    /// Returns whether a line was written, which is what the tests assert on —
    /// the point of this type is the *second* call being silent.
    pub fn report(&mut self, client_id: u32, probe: Probe<'_>) -> bool {
        if self.capped {
            return false;
        }
        if !self.seen.insert(probe.key()) {
            return false;
        }
        if self.seen.len() > PROBE_LOG_CAP {
            self.capped = true;
            warn!(
                "GameLoop: client {client_id} has sent {PROBE_LOG_CAP} distinct unrecognised \
                 requests; not logging further ones for this connection."
            );
            return true;
        }
        match probe {
            Probe::Opcode(op, body) => warn!(
                "GameLoop: client {client_id} sent opcode 0x{op:02x}, unhandled (no dispatch \
                 arm). Payload {}.",
                payload(body)
            ),
            Probe::ExOpcode(sub, body) => warn!(
                "GameLoop: client {client_id} sent ex-opcode 0x{sub:04x}, unhandled (no dispatch \
                 arm). Payload {}.",
                payload(body)
            ),
            Probe::Bypass(cmd) => warn!(
                "Bypass: client {client_id} sent unhandled bypass [{}].",
                echo(cmd)
            ),
            Probe::Refused { kind, detail } => warn!(
                "GameLoop: client {client_id} sent a {kind} request the server refused: {}",
                echo_up_to(detail, MAX_REFUSAL_ECHO)
            ),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use commons::number::ToNumber;

    fn refused<'a>(kind: &'static str, detail: &'a str) -> Probe<'a> {
        Probe::Refused { kind, detail }
    }

    /// **The second sighting is silent**: a socket looping on one unknown
    /// opcode must cost one log line, not one per packet. A *different*
    /// unknown input is still news, which keeps the porting-gap signal alive.
    /// Each case is a fresh connection, and says which of its probes get a
    /// line.
    #[test]
    fn a_probe_is_logged_once_per_distinct_input() {
        use Probe::{Bypass, ExOpcode, Opcode};
        let cases: [(&str, &[(Probe<'_>, bool)]); 6] = [
            (
                "a repeated opcode",
                &[
                    (Opcode(0xff, &[]), true),
                    (Opcode(0xff, &[]), false),
                    (Opcode(0xff, &[]), false),
                ],
            ),
            (
                "different inputs",
                &[
                    (Opcode(0xff, &[]), true),
                    (Opcode(0xfe, &[]), true),
                    (ExOpcode(0x0032, &[]), true),
                ],
            ),
            // Opcode 0x32 is `AttackRequest`, ex-opcode 0x0032 is unassigned:
            // the keys are tagged so one cannot mask the other.
            (
                "an opcode and an ex-opcode of one number",
                &[(Opcode(0x32, &[]), true), (ExOpcode(0x0032, &[]), true)],
            ),
            // The body is logged but is no part of the key, or a client could
            // spend the whole cap on one opcode.
            (
                "one opcode with different bodies",
                &[
                    (Opcode(0xff, &[0x01]), true),
                    (Opcode(0xff, &[0x02]), false),
                    (Opcode(0xff, &[0x03, 0x04]), false),
                ],
            ),
            // On the verb, so `Foo 1`, `Foo 2`, … cannot spend the cap one
            // argument at a time.
            (
                "a bypass by its verb",
                &[
                    (Bypass("item_auction_withdraw"), true),
                    (Bypass("item_auction_withdraw"), false),
                    (Bypass("something_else 1"), true),
                    (Bypass("something_else 2"), false),
                ],
            ),
            // The detail is the client's to vary, so it is no part of the key.
            (
                "a refusal by its kind",
                &[
                    (refused("ensoul", "item 1"), true),
                    (refused("ensoul", "item 2"), false),
                    (refused("trade", "item 2"), true),
                ],
            ),
        ];
        for (case, probes) in cases {
            let mut log = ProbeLog::default();
            for (i, &(probe, logged)) in probes.iter().enumerate() {
                assert_eq!(log.report(1, probe), logged, "{case}: probe {i}");
            }
        }
    }

    /// Past the cap the connection goes quiet — after exactly one line saying
    /// so, because silence that is not announced is indistinguishable from a
    /// client that stopped probing.
    #[test]
    fn the_cap_is_announced_once_and_then_the_connection_is_silent() {
        let mut log = ProbeLog::default();
        for op in 0..PROBE_LOG_CAP {
            assert!(
                log.report(1, Probe::ExOpcode(op.to_u16(), &[])),
                "probe {op} is within the cap"
            );
        }
        // The one past the cap is the closing line…
        assert!(log.report(1, Probe::ExOpcode(PROBE_LOG_CAP.to_u16(), &[])));
        // …and everything after it, new or repeated, is silent.
        assert!(!log.report(1, Probe::ExOpcode(PROBE_LOG_CAP.to_u16() + 1, &[])));
        assert!(!log.report(1, Probe::Opcode(0xff, &[])));
    }

    /// The length, then the bytes, which say *what* an unknown opcode was. An
    /// empty body is named: a bare opcode is itself the diagnosis. The preview
    /// is bounded, and the length survives the truncation.
    #[test]
    fn a_payload_shows_its_length_and_its_first_bytes() {
        let full = ["ab"; MAX_PAYLOAD_PREVIEW].join(" ");
        let cases: [(&str, Vec<u8>, String); 4] = [
            ("empty", vec![], "empty".into()),
            ("short", vec![0x03, 0x00, 0x5c], "3 B [03 00 5c]".into()),
            (
                "exactly at the limit",
                vec![0xab; MAX_PAYLOAD_PREVIEW],
                format!("{MAX_PAYLOAD_PREVIEW} B [{full}]"),
            ),
            ("long", vec![0xab; 300], format!("300 B [{full} …]")),
        ];
        for (case, body, shown) in cases {
            assert_eq!(payload(&body), shown, "{case}");
        }
    }

    /// The echoed command is client-controlled and reaches a plain-text sink:
    /// a newline must not forge a log line, and a long one must not flood it.
    #[test]
    fn an_echoed_bypass_is_escaped_and_bounded() {
        let limit = "a".repeat(MAX_ECHO);
        let cases: [(&str, String, String); 4] = [
            (
                "a newline",
                "x\nERROR fake line".into(),
                "x\\nERROR fake line".into(),
            ),
            ("a bell", "bell\u{7}".into(), "bell\u{fffd}".into()),
            ("exactly at the limit", limit.clone(), limit.clone()),
            ("too long", "a".repeat(4096), format!("{limit}…")),
        ];
        for (case, sent, shown) in cases {
            assert_eq!(echo(&sent), shown, "{case}");
        }
    }
}
