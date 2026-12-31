//! Logs unknown or refused client input once per distinct input and connection,
//! up to [`PROBE_LOG_CAP`], because the client controls both what it sends and
//! how often. The state lives on `Session`, so reselecting a character does not
//! reset the cap.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use tracing::warn;

pub const PROBE_LOG_CAP: usize = 32;

/// The client controls the string, so it is bounded before it is logged.
const MAX_ECHO: usize = 80;

const MAX_REFUSAL_ECHO: usize = 200;

const MAX_PAYLOAD_PREVIEW: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Probe<'a> {
    Opcode(u8, &'a [u8]),
    ExOpcode(u16, &'a [u8]),
    Bypass(&'a str),
    Refused { kind: &'static str, detail: &'a str },
}

impl Probe<'_> {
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

/// A hash, not the string, so the set's memory does not depend on what the
/// client sends.
fn fnv1a32(s: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in s.as_bytes() {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Escapes control characters so a client string cannot forge a log line, and
/// truncates it.
fn echo(s: &str) -> String {
    echo_up_to(s, MAX_ECHO)
}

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

/// Hex, so client bytes cannot forge a log line.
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

#[derive(Debug, Clone, Default)]
pub struct ProbeLog {
    seen: BTreeSet<u64>,
    capped: bool,
}

impl ProbeLog {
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
            (
                "an opcode and an ex-opcode of one number",
                &[(Opcode(0x32, &[]), true), (ExOpcode(0x0032, &[]), true)],
            ),
            (
                "one opcode with different bodies",
                &[
                    (Opcode(0xff, &[0x01]), true),
                    (Opcode(0xff, &[0x02]), false),
                    (Opcode(0xff, &[0x03, 0x04]), false),
                ],
            ),
            (
                "a bypass by its verb",
                &[
                    (Bypass("item_auction_withdraw"), true),
                    (Bypass("item_auction_withdraw"), false),
                    (Bypass("something_else 1"), true),
                    (Bypass("something_else 2"), false),
                ],
            ),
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

    #[test]
    fn the_cap_is_announced_once_and_then_the_connection_is_silent() {
        let mut log = ProbeLog::default();
        for op in 0..PROBE_LOG_CAP {
            assert!(
                log.report(1, Probe::ExOpcode(op.to_u16(), &[])),
                "probe {op} is within the cap"
            );
        }
        assert!(log.report(1, Probe::ExOpcode(PROBE_LOG_CAP.to_u16(), &[])));
        assert!(!log.report(1, Probe::ExOpcode(PROBE_LOG_CAP.to_u16() + 1, &[])));
        assert!(!log.report(1, Probe::Opcode(0xff, &[])));
    }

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
