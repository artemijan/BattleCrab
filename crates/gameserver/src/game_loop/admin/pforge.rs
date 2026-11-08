//! `AdminPForge` — the packet forge: a GM hand-assembles a server→client
//! packet from an opcode triple and a typed operand list, and sends it to
//! themselves or broadcasts it.
//!
//! It exists to test a client's reaction to a packet the server would not
//! normally produce, so its whole point is to emit bytes no other code path
//! can. That makes it the one admin tool with no game behaviour to match —
//! only a wire format and Java's control flow, both followed exactly:
//!
//! - **Dispatch is on the raw command.** `//forge` acts only on exactly
//!   `admin_forge`; the other two only on `startsWith("admin_forge_values ")` /
//!   `"admin_forge_send "` — trailing space included, so a bare
//!   `//forge_values` does nothing at all, and one with only the space shows
//!   the usage *without* "Invalid op codes!".
//! - **`sc`/`sb` parse late.** Java's handler only collects `(type, string)`
//!   parts; `AdminForgePacket.writeImpl` decodes them when the packet is
//!   written (`Integer.decode` for `c`/`h`/`d`, then truncated to the width).
//!   An operand that will not decode throws inside the network write, so
//!   nothing goes out — but the handler has already moved on and shows the
//!   values page as if it had, with no message. Kept.
//! - **`cs` always ends in the usage.** Its branch writes into a `ByteBuffer`
//!   with the narrow decoders (`Byte`/`Short.decode`) and then throws
//!   `UnsupportedOperationException("Not implemented yet!")` — the real body
//!   is commented out upstream, forging *inbound* packets was never shipped.
//!   Every `cs` therefore lands in the handler's `catch`: usage and main
//!   page, preceded by "Not enough values!" only when the tokens run out
//!   before an earlier write fails.
//! - **`$tboid` resolves only for a playable target**; with any other target,
//!   or none, the literal `$tboid` is written (and fails to decode as a
//!   number). The target-coordinate tokens give `0` without a target.
//!   `$boid`/`$tboid` are boat ids: the port does not track a player's
//!   current boat, so both give Java's no-boat answer, `0`.
//!
//! Two decoder bounds: `BigInteger` (`b`/`x`) is held in `i128`, and
//! `Double.parseDouble`'s hexadecimal-float form (`0x1p3`) is not read — both
//! refuse like any other unparseable operand rather than write wrong bytes.

use crate::game_loop::helpers::send_to_client;
use crate::game_loop::helpers::{is_playable, maybe_object_name};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::world::World;
use commons::network::PacketWriter;

use super::{menu, send_sys_message};

/// Java's `validateOpCodes`: 1-3 opcodes, each bounded by the width its
/// position implies — byte, then word, then dword. That is the client's
/// opcode / ex-opcode / ex-ex-opcode shape.
///
/// Java returns `i > 0` when a token will not parse, i.e. a non-numeric
/// *first* opcode is invalid but a later one passes validation (and then
/// fails at write time). Kept.
fn validate_opcodes(opcodes: &[String]) -> bool {
    if opcodes.is_empty() || opcodes.len() > 3 {
        return false;
    }
    for (i, op) in opcodes.iter().enumerate() {
        let Some(v) = decode(op, i64::MIN as i128, i64::MAX as i128) else {
            return i > 0;
        };
        if v < 0 {
            return false;
        }
        let max = match i {
            0 => 255,
            1 => 65_535,
            _ => 4_294_967_295,
        };
        if v > max {
            return false;
        }
    }
    true
}

/// `Byte`/`Short`/`Integer`/`Long.decode` — an optional sign, then `0x`/`0X`/
/// `#` hex, a leading `0` for octal, or decimal; no second sign after the
/// prefix. `None` outside `[min, max]`, which is the narrower decoders'
/// "Value out of range" — so `Byte.decode("200")` fails where
/// `Integer.decode("200")` does not.
fn decode(s: &str, min: i128, max: i128) -> Option<i128> {
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let (radix, digits) = if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        (16, h)
    } else if let Some(h) = s.strip_prefix('#') {
        (16, h)
    } else if s.len() > 1 && s.starts_with('0') {
        (8, &s[1..])
    } else {
        (10, s)
    };
    if digits.starts_with(['-', '+']) {
        return None;
    }
    let magnitude = u64::from_str_radix(digits, radix).ok()? as i128;
    let v = if neg { -magnitude } else { magnitude };
    (min..=max).contains(&v).then_some(v)
}

fn decode_int(s: &str) -> Option<i32> {
    decode(s, i32::MIN as i128, i32::MAX as i128).map(|v| v as i32)
}

fn decode_long(s: &str) -> Option<i64> {
    decode(s, i64::MIN as i128, i64::MAX as i128).map(|v| v as i64)
}

/// `Double.parseDouble`: surrounding whitespace, a sign, `NaN`/`Infinity`
/// spelled exactly so, and an optional `f`/`F`/`d`/`D` suffix. Rust's own
/// spellings (`inf`, `nan`) are not Java's and are refused.
fn parse_double(s: &str) -> Option<f64> {
    let s = s.trim();
    let (neg, body) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let v = match body {
        "NaN" => f64::NAN,
        "Infinity" => f64::INFINITY,
        _ => {
            let body = body.strip_suffix(['f', 'F', 'd', 'D']).unwrap_or(body);
            if !body.starts_with(|c: char| c.is_ascii_digit() || c == '.')
                || body.contains(['x', 'X'])
            {
                return None;
            }
            body.parse::<f64>().ok()?
        }
    };
    Some(if neg { -v } else { v })
}

/// Java's `validateFormat`: every char must name an operand type.
fn validate_format(format: &str) -> bool {
    format.chars().all(|c| {
        matches!(
            c.to_ascii_lowercase(),
            'b' | 'x' | 'c' | 'h' | 'd' | 'q' | 'f' | 's'
        )
    })
}

/// `validateMethod` — `sc` send-to-self, `sb` broadcast, `cs` client→server.
fn validate_method(method: &str) -> bool {
    matches!(method, "sc" | "sb" | "cs")
}

/// `AdminForgePacket.generate`: append one part. `false` when the value will
/// not decode, which in Java throws out of `writeImpl` and drops the packet.
/// `c`/`h`/`d` all go through `Integer.decode` and are then truncated to the
/// width — `c 0x1FF` writes `0xFF`.
fn write_operand(w: &mut PacketWriter, ty: char, value: &str) -> bool {
    match ty.to_ascii_lowercase() {
        'c' => decode_int(value).map(|v| w.write_u8(v as u8)).is_some(),
        'h' => decode_int(value).map(|v| w.write_i16(v as i16)).is_some(),
        'd' => decode_int(value).map(|v| w.write_i32(v)).is_some(),
        'q' => decode_long(value).map(|v| w.write_i64(v)).is_some(),
        'f' => parse_double(value).map(|v| w.write_f64(v)).is_some(),
        // `writeString` — UTF-16LE with a null terminator, which is what
        // `write_string` already emits.
        's' => {
            w.write_string(value);
            true
        }
        'b' | 'x' => big_integer_bytes(value)
            .map(|bytes| w.write_bytes(&bytes))
            .is_some(),
        _ => false,
    }
}

/// The `cs` branch's `write` into a 32767-byte `ByteBuffer`: the same types
/// with the narrow decoders (`Byte.decode` for `c`, `Short.decode` for `h`),
/// and a `BufferOverflowException` past the capacity. Only *whether* it
/// throws matters — the bytes never leave the buffer.
fn cs_write(len: &mut usize, ty: char, value: &str) -> bool {
    let n = match ty.to_ascii_lowercase() {
        'c' => decode(value, i8::MIN as i128, i8::MAX as i128).map(|_| 1),
        'h' => decode(value, i16::MIN as i128, i16::MAX as i128).map(|_| 2),
        'd' => decode_int(value).map(|_| 4),
        'q' => decode_long(value).map(|_| 8),
        'f' => parse_double(value).map(|_| 8),
        's' => Some(2 * (value.encode_utf16().count() + 1)),
        'b' | 'x' => big_integer_bytes(value).map(|b| b.len()),
        _ => None,
    };
    match n {
        Some(n) if *len + n <= 32_767 => {
            *len += n;
            true
        }
        _ => false,
    }
}

/// `new BigInteger(decimal).toByteArray()` for the range this port can hold:
/// the minimal big-endian two's-complement encoding, which for a non-negative
/// value keeps one leading zero byte when the top bit would otherwise be set.
///
/// Java's is arbitrary-precision; this is bounded by `i128`. A GM typing a
/// number wider than that gets the same refusal as any other unparseable
/// operand rather than a silently truncated packet.
fn big_integer_bytes(value: &str) -> Option<Vec<u8>> {
    let v: i128 = value.parse().ok()?;
    if v == 0 {
        return Some(vec![0]);
    }
    let be = v.to_be_bytes();
    // Drop the redundant sign-extension bytes, keeping the first that carries
    // real information plus its sign bit.
    let skip = if v > 0 {
        be.iter().take_while(|&&b| b == 0).count()
    } else {
        be.iter().take_while(|&&b| b == 0xFF).count()
    };
    let mut out = be[skip.min(be.len() - 1)..].to_vec();
    if v > 0 && out[0] & 0x80 != 0 {
        out.insert(0, 0);
    } else if v < 0 && out[0] & 0x80 == 0 {
        out.insert(0, 0xFF);
    }
    Some(out)
}

/// `Creature.getTitle()` — a player's title, an NPC's set title or its
/// template's; `None` for a non-creature.
fn creature_title(world: &World, oid: i32) -> Option<String> {
    if let Some(p) = world.objects.get_component::<crate::model::Player>(&oid) {
        return Some(p.title.clone());
    }
    let npc = world
        .objects
        .get_component::<crate::model::npc::Npc>(&oid)?;
    Some(match &npc.title_override {
        Some(t) => t.clone(),
        None => world
            .data
            .npc_data
            .get(npc.npc_id)
            .map(|t| t.title.clone())
            .unwrap_or_default(),
    })
}

/// The `$name` substitutions Java's switch resolves before each operand is
/// written: the GM's own state, and their target's. Anything else is the
/// value as typed.
fn substitute(world: &World, gm_oid: i32, token: &str) -> String {
    let target = crate::game_loop::combat::target::current(world, gm_oid).filter(|&t| t != 0);
    let pos_or_0 = |oid: Option<i32>, f: fn(&crate::model::components::space::Position) -> i32| {
        oid.and_then(|o| maybe_position(world, o))
            .map_or(0, |p| f(&p))
            .to_string()
    };
    match token {
        "$oid" => gm_oid.to_string(),
        "$boid" => "0".to_string(),
        "$title" => creature_title(world, gm_oid).unwrap_or_default(),
        "$name" => maybe_object_name(world, gm_oid).unwrap_or_default(),
        "$x" => pos_or_0(Some(gm_oid), |p| p.x),
        "$y" => pos_or_0(Some(gm_oid), |p| p.y),
        "$z" => pos_or_0(Some(gm_oid), |p| p.z),
        "$heading" => pos_or_0(Some(gm_oid), |p| p.heading),
        "$toid" => target.unwrap_or(0).to_string(),
        "$tboid" if target.is_some_and(|t| is_playable(world, t)) => "0".to_string(),
        "$ttitle" => target
            .and_then(|t| creature_title(world, t))
            .unwrap_or_default(),
        "$tname" => target
            .and_then(|t| maybe_object_name(world, t))
            .unwrap_or_default(),
        "$tx" => pos_or_0(target, |p| p.x),
        "$ty" => pos_or_0(target, |p| p.y),
        "$tz" => pos_or_0(target, |p| p.z),
        "$theading" => pos_or_0(target, |p| p.heading),
        _ => token.to_string(),
    }
}

/// `//forge` — the main page, on exactly `admin_forge`.
pub(super) fn admin_forge(world: &mut World, client_id: u32, full: &str) {
    if full == "admin_forge" {
        show_main_page(world, client_id);
    }
}

fn show_main_page(world: &mut World, client_id: u32) {
    menu::show_admin_html(world, client_id, "pforge/main.htm");
}

/// `//forge_values <op1[ op2[ op3]]> ;[ format]` — build the editor page.
///
/// Java's `getOpCodes` reads opcodes until a bare `;`, then optionally a
/// format. The page carries a `%send_bypass%` that calls `//forge_send` back
/// with `$v0…$vN` placeholders the client fills from the input boxes.
pub(super) fn admin_forge_values(world: &mut World, client_id: u32, full: &str) {
    let Some(rest) = full.strip_prefix("admin_forge_values ") else {
        return;
    };
    let mut st = rest.split_whitespace().peekable();
    if st.peek().is_none() {
        show_values_usage(world, client_id);
        return;
    }
    let opcodes: Vec<String> = st
        .by_ref()
        .take_while(|t| *t != ";")
        .map(str::to_string)
        .collect();
    if !validate_opcodes(&opcodes) {
        send_sys_message(world, client_id, "Invalid op codes!");
        show_values_usage(world, client_id);
        return;
    }
    let format = st.next();
    if let Some(f) = format
        && !validate_format(f)
    {
        send_sys_message(world, client_id, "Format invalid!");
        show_values_usage(world, client_id);
        return;
    }
    show_values_page(world, client_id, &opcodes, format);
}

fn show_values_usage(world: &mut World, client_id: u32) {
    send_sys_message(
        world,
        client_id,
        "Usage: //forge_values opcode1[ opcode2[ opcode3]] ;[ format]",
    );
    show_main_page(world, client_id);
}

/// `showSendUsage(activeChar, null, null)` — every caller passes null opcodes,
/// so it is always the main page.
fn show_send_usage(world: &mut World, client_id: u32) {
    send_sys_message(
        world,
        client_id,
        "Usage: //forge_send sc|sb|cs opcode1[;opcode2[;opcode3]][ format value1 ... valueN] ",
    );
    show_main_page(world, client_id);
}

/// `showValuesPage`: one editor row per format char, and a bypass that carries
/// the opcodes, the format and a `$vN` placeholder per operand. A null format
/// adds nothing to the bypass, not even the space.
fn show_values_page(world: &mut World, client_id: u32, opcodes: &[String], format: Option<&str>) {
    let opformat = match opcodes.len() {
        3 => "chd",
        2 => "ch",
        _ => "c",
    };
    let mut send_bypass = opcodes.join(";");
    let mut editors = String::new();
    if let Some(format) = format {
        send_bypass.push(' ');
        send_bypass.push_str(format);
        let template = crate::data::htm_cache::read_htm_for_client(
            world,
            client_id,
            format!("{}data/html/admin/pforge/inc/editor.htm", world.data.root),
        );
        if let Some(template) = template {
            for (i, ch) in format.chars().enumerate() {
                editors.push_str(
                    &template
                        .replace("%format%", &ch.to_string())
                        .replace("%editor_index%", &i.to_string()),
                );
                send_bypass.push_str(&format!(" $v{i}"));
            }
        }
    }
    menu::show_admin_html_replace(
        world,
        client_id,
        "pforge/values.htm",
        &[
            ("opformat", opformat.to_string()),
            ("opcodes", opcodes.join(";")),
            ("format", format.unwrap_or("").to_string()),
            ("editors", editors),
            ("send_bypass", send_bypass),
        ],
    );
}

/// `String.split(";")`: trailing empty strings are dropped, inner ones kept.
fn java_split_semicolon(s: &str) -> Vec<String> {
    let mut parts: Vec<String> = s.split(';').map(str::to_string).collect();
    while parts.last().is_some_and(String::is_empty) {
        parts.pop();
    }
    parts
}

/// `//forge_send sc|sb|cs <op1[;op2[;op3]]> [format v1 … vN]`.
pub(super) fn admin_forge_send(world: &mut World, client_id: u32, gm_oid: i32, full: &str) {
    let Some(rest) = full.strip_prefix("admin_forge_send ") else {
        return;
    };
    let mut st = rest.split_whitespace();
    let Some(method) = st.next() else {
        show_send_usage(world, client_id);
        return;
    };
    if !validate_method(method) {
        send_sys_message(world, client_id, "Invalid method!");
        show_send_usage(world, client_id);
        return;
    }
    // A missing opcode token is `nextToken`'s NoSuchElementException → catch.
    let Some(op_arg) = st.next() else {
        show_send_usage(world, client_id);
        return;
    };
    let opcodes = java_split_semicolon(op_arg);
    if !validate_opcodes(&opcodes) {
        send_sys_message(world, client_id, "Invalid op codes!");
        show_send_usage(world, client_id);
        return;
    }
    let format = st.next();
    if let Some(f) = format
        && !validate_format(f)
    {
        send_sys_message(world, client_id, "Format invalid!");
        show_send_usage(world, client_id);
        return;
    }

    let cs = method == "cs";
    let mut parts: Vec<(char, String)> = Vec::new();
    let mut cs_len = 0usize;
    for (i, op) in opcodes.iter().enumerate() {
        let ty = match i {
            0 => 'c',
            1 => 'h',
            _ => 'd',
        };
        if cs {
            if !cs_write(&mut cs_len, ty, op) {
                show_send_usage(world, client_id);
                return;
            }
        } else {
            parts.push((ty, op.clone()));
        }
    }
    for ty in format.unwrap_or("").chars() {
        let Some(raw) = st.next() else {
            send_sys_message(world, client_id, "Not enough values!");
            show_send_usage(world, client_id);
            return;
        };
        let value = substitute(world, gm_oid, raw);
        if cs {
            if !cs_write(&mut cs_len, ty, &value) {
                show_send_usage(world, client_id);
                return;
            }
        } else {
            parts.push((ty, value));
        }
    }

    if cs {
        // `throw new UnsupportedOperationException("Not implemented yet!")`.
        show_send_usage(world, client_id);
        return;
    }
    let mut w = PacketWriter::new();
    let written = parts.iter().all(|(ty, v)| write_operand(&mut w, *ty, v));
    if written {
        let bytes = w.into_bytes();
        if method == "sc" {
            send_to_client(world, client_id, bytes);
        } else {
            // `broadcastPacket` — everyone who can see the GM, the GM included.
            broadcast::broadcast_including_self(world, gm_oid, &bytes);
        }
    }
    show_values_page(world, client_id, &opcodes, format);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opcodes are typed by **position**, so the same number is fine as the
    /// second opcode and out of range as the first.
    #[test]
    fn opcode_ranges_are_per_position() {
        assert!(validate_opcodes(&["0x2F".into()]));
        assert!(!validate_opcodes(&["256".into()]), "first is a byte");
        assert!(
            validate_opcodes(&["0x2F".into(), "256".into()]),
            "second is a word"
        );
        assert!(!validate_opcodes(&["0x2F".into(), "65536".into()]));
        assert!(
            validate_opcodes(&["1".into(), "2".into(), "65536".into()]),
            "third is a dword"
        );
        assert!(!validate_opcodes(&[]), "at least one");
        assert!(
            !validate_opcodes(&["1".into(), "2".into(), "3".into(), "4".into()]),
            "at most three"
        );
        assert!(!validate_opcodes(&["-1".into()]), "never negative");
    }

    /// `Long.decode`'s radix prefixes — opcodes are conventionally hex.
    #[test]
    fn opcodes_decode_hex_octal_and_decimal() {
        assert_eq!(decode_long("0x2F"), Some(47));
        assert_eq!(decode_long("#2F"), Some(47));
        assert_eq!(decode_long("047"), Some(39)); // octal
        assert_eq!(decode_long("47"), Some(47));
        assert_eq!(decode_long("-0x10"), Some(-16));
        assert_eq!(decode_long("nonsense"), None);
        assert_eq!(decode_long("0x-5"), None, "sign after the prefix");
        assert_eq!(decode_long("--5"), None);
        assert_eq!(decode_int("2147483648"), None, "Integer.decode overflows");
        assert_eq!(decode_int("-2147483648"), Some(i32::MIN));
        assert_eq!(decode(" 1", 0, 9), None, "decode does not trim");
    }

    /// Every format char writes the width the client expects, little-endian.
    #[test]
    fn each_operand_type_writes_its_own_width() {
        let out = |ty: char, v: &str| {
            let mut w = PacketWriter::new();
            assert!(write_operand(&mut w, ty, v), "{ty} {v}");
            w.into_bytes()
        };
        assert_eq!(out('c', "0x2F"), vec![0x2F]);
        assert_eq!(out('h', "0x1234"), vec![0x34, 0x12]);
        assert_eq!(out('d', "1"), vec![1, 0, 0, 0]);
        assert_eq!(out('q', "1"), vec![1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(out('f', "1.0"), 1.0f64.to_le_bytes().to_vec());
        // UTF-16LE + null terminator.
        assert_eq!(out('s', "Hi"), vec![b'H', 0, b'i', 0, 0, 0]);
        // Uppercase is the same type.
        assert_eq!(out('D', "1"), out('d', "1"));
    }

    /// The `b`/`x` operand is Java's `new BigInteger(decimal).toByteArray()` —
    /// big-endian, minimal, sign-extended. A GM typing `255` gets two bytes,
    /// not one, because the top bit would otherwise read as negative.
    #[test]
    fn the_array_operand_is_a_bigendian_bignum() {
        assert_eq!(big_integer_bytes("0"), Some(vec![0]));
        assert_eq!(big_integer_bytes("1"), Some(vec![1]));
        assert_eq!(big_integer_bytes("127"), Some(vec![0x7F]));
        assert_eq!(big_integer_bytes("255"), Some(vec![0x00, 0xFF]));
        assert_eq!(big_integer_bytes("-1"), Some(vec![0xFF]));
        assert_eq!(big_integer_bytes("256"), Some(vec![0x01, 0x00]));
    }

    /// `c`/`h`/`d` are `Integer.decode` then truncated; `cs`'s buffer uses the
    /// narrow decoders instead.
    #[test]
    fn widths_truncate_but_cs_decoders_are_narrow() {
        let mut w = PacketWriter::new();
        assert!(write_operand(&mut w, 'c', "0x1FF"));
        assert_eq!(w.into_bytes(), vec![0xFF]);
        let mut len = 0;
        assert!(!cs_write(&mut len, 'c', "200"), "Byte.decode");
        assert!(cs_write(&mut len, 'c', "127"));
        assert!(!cs_write(&mut len, 'h', "40000"), "Short.decode");
        assert_eq!(len, 1);
    }

    #[test]
    fn doubles_parse_as_java_does() {
        assert_eq!(parse_double("1.5"), Some(1.5));
        assert_eq!(parse_double("1.5f"), Some(1.5));
        assert_eq!(parse_double(".5"), Some(0.5));
        assert_eq!(parse_double("-Infinity"), Some(f64::NEG_INFINITY));
        assert!(parse_double("NaN").is_some_and(f64::is_nan));
        assert_eq!(parse_double("inf"), None);
        assert_eq!(parse_double("nan"), None);
    }

    #[test]
    fn semicolon_split_drops_trailing_empties() {
        assert_eq!(java_split_semicolon("1;2;"), vec!["1", "2"]);
        assert_eq!(java_split_semicolon("1;;2"), vec!["1", "", "2"]);
        assert!(java_split_semicolon(";;").is_empty());
    }

    #[test]
    fn format_and_method_validation_matches_java() {
        assert!(validate_format("chdqfsbx"));
        assert!(validate_format("CHDQFSBX"));
        assert!(validate_format(""), "an empty format is allowed");
        assert!(!validate_format("z"));
        for m in ["sc", "sb", "cs"] {
            assert!(validate_method(m));
        }
        assert!(!validate_method("xx"));
    }
}
