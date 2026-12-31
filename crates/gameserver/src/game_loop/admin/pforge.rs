//! The packet forge emits bytes no other code path can. `cs` (client to server)
//! is refused on purpose: it is not a feature.

use crate::game_loop::helpers::send_to_client;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::network::PacketWriter;
use std::fmt::Write as _;

use super::{menu, send_message};

/// 1-3 opcodes: byte, word, dword. A non-numeric first one is invalid; a later
/// one only ends the list.
fn validate_opcodes(opcodes: &[String]) -> bool {
    if opcodes.is_empty() || opcodes.len() > 3 {
        return false;
    }
    for (i, op) in opcodes.iter().enumerate() {
        let Some(v) = decode_i64(op) else {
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

fn decode_i64(s: &str) -> Option<i64> {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let v = if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        i64::from_str_radix(h, 16).ok()?
    } else if let Some(h) = s.strip_prefix('#') {
        i64::from_str_radix(h, 16).ok()?
    } else if s.len() > 1 && s.starts_with('0') {
        i64::from_str_radix(&s[1..], 8).ok()?
    } else {
        s.parse::<i64>().ok()?
    };
    if neg { v.checked_neg() } else { Some(v) }
}

fn decode_int(s: &str) -> Option<i32> {
    decode_i64(s).and_then(|v| i32::try_from(v).ok())
}

fn validate_format(format: &str) -> bool {
    format.chars().all(|c| {
        matches!(
            c.to_ascii_lowercase(),
            'b' | 'x' | 'c' | 'h' | 'd' | 'q' | 'f' | 's'
        )
    })
}

fn validate_method(method: &str) -> bool {
    matches!(method, "sc" | "sb" | "cs")
}

fn write_operand(w: &mut PacketWriter, ty: char, value: &str) -> bool {
    match ty.to_ascii_lowercase() {
        'c' => match decode_int(value) {
            Some(v) => {
                w.write_byte(v);
                true
            }
            None => false,
        },
        'h' => match decode_int(value) {
            Some(v) => {
                w.write_short(v);
                true
            }
            None => false,
        },
        'd' => match decode_int(value) {
            Some(v) => {
                w.write_i32(v);
                true
            }
            None => false,
        },
        'q' => match decode_i64(value) {
            Some(v) => {
                w.write_i64(v);
                true
            }
            None => false,
        },
        'f' => match value.parse::<f64>() {
            Ok(v) => {
                w.write_f64(v);
                true
            }
            Err(_) => false,
        },
        's' => {
            w.write_string(value);
            true
        }
        // The array operand is a decimal number, written as big-endian
        // two's-complement bytes.
        'b' | 'x' => match big_integer_bytes(value) {
            Some(bytes) => {
                w.write_bytes(&bytes);
                true
            }
            None => false,
        },
        _ => false,
    }
}

/// Minimal big-endian two's complement: a positive value with the top bit set
/// keeps a leading zero byte. Bounded by `i128`.
fn big_integer_bytes(value: &str) -> Option<Vec<u8>> {
    let v: i128 = value.trim().parse().ok()?;
    if v == 0 {
        return Some(vec![0]);
    }
    let be = v.to_be_bytes();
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

/// `$boid` and `$tboid` are boat object ids, 0 on land.
fn substitute(world: &World, gm_oid: i32, token: &str) -> Option<String> {
    let pos = |oid: i32| maybe_position(world, oid);
    let boat_of = |oid: i32| {
        world
            .objects
            .get_component::<data::model::boat::InVehicle>(&oid)
            .map(|v| v.boat_object_id)
            .filter(|b| world.objects.has_component::<data::model::boat::Boat>(b))
            .unwrap_or(0)
    };
    let target = || -> Option<i32> {
        crate::game_loop::combat::target::current(world, gm_oid).filter(|&t| t != 0)
    };
    let creature_text = |oid: i32, title: bool| {
        world
            .objects
            .get_component::<data::model::Player>(&oid)
            .map(|p| if title { &p.title } else { &p.name }.clone())
            .or_else(|| {
                world
                    .objects
                    .get_component::<data::model::npc::Npc>(&oid)
                    .and_then(|n| world.data.npc_data.get(n.npc_id))
                    .map(|t| if title { &t.title } else { &t.name }.clone())
            })
    };
    let s = match token {
        "$oid" => gm_oid.to_string(),
        "$boid" => boat_of(gm_oid).to_string(),
        "$tboid" => target().map_or(0, boat_of).to_string(),
        "$title" => creature_text(gm_oid, true).unwrap_or_default(),
        "$name" => creature_text(gm_oid, false).unwrap_or_default(),
        "$x" => pos(gm_oid)?.x.to_string(),
        "$y" => pos(gm_oid)?.y.to_string(),
        "$z" => pos(gm_oid)?.z.to_string(),
        "$heading" => pos(gm_oid)?.heading.to_string(),
        "$toid" => target().unwrap_or(0).to_string(),
        "$tname" => target()
            .and_then(|t| creature_text(t, false))
            .unwrap_or_default(),
        "$ttitle" => target()
            .and_then(|t| creature_text(t, true))
            .unwrap_or_default(),
        "$tx" => target().and_then(pos).map_or(0, |p| p.x).to_string(),
        "$ty" => target().and_then(pos).map_or(0, |p| p.y).to_string(),
        "$tz" => target().and_then(pos).map_or(0, |p| p.z).to_string(),
        "$theading" => target().and_then(pos).map_or(0, |p| p.heading).to_string(),
        _ => return None,
    };
    Some(s)
}

#[derive(Debug, PartialEq)]
enum BuildError {
    NotEnoughValues,
    Unparsable,
}

fn build_packet(
    world: &World,
    gm_oid: i32,
    opcodes: &[String],
    format: &str,
    values: &[String],
) -> Result<Vec<u8>, BuildError> {
    let mut w = PacketWriter::new();
    for (i, op) in opcodes.iter().enumerate() {
        let ty = match i {
            0 => 'c',
            1 => 'h',
            _ => 'd',
        };
        if !write_operand(&mut w, ty, op) {
            return Err(BuildError::Unparsable);
        }
    }
    for (i, ty) in format.chars().enumerate() {
        let raw = values.get(i).ok_or(BuildError::NotEnoughValues)?;
        let resolved = substitute(world, gm_oid, raw).unwrap_or_else(|| raw.clone());
        if !write_operand(&mut w, ty, &resolved) {
            return Err(BuildError::Unparsable);
        }
    }
    Ok(w.into_bytes())
}

pub(super) fn admin_forge(world: &mut World, client_id: u32) {
    menu::show_admin_html(world, client_id, "pforge/main.htm");
}

pub(super) fn admin_forge_values(world: &mut World, client_id: u32, args: &[&str]) {
    if args.is_empty() {
        return;
    }
    let mut opcodes: Vec<String> = Vec::new();
    let mut rest = args.iter();
    for tok in rest.by_ref() {
        if *tok == ";" {
            break;
        }
        opcodes.push((*tok).to_string());
    }
    if !validate_opcodes(&opcodes) {
        send_message(world, client_id, "Invalid op codes!");
        show_usage(world, client_id, VALUES_USAGE);
        return;
    }
    let format = rest.next().map(|f| (*f).to_string());
    if let Some(f) = &format
        && !validate_format(f)
    {
        send_message(world, client_id, "Format invalid!");
        show_usage(world, client_id, VALUES_USAGE);
        return;
    }
    show_values_page(world, client_id, &opcodes, format.as_deref());
}

const VALUES_USAGE: &str = "Usage: //forge_values opcode1[ opcode2[ opcode3]] ;[ format]";
const SEND_USAGE: &str =
    "Usage: //forge_send sc|sb|cs opcode1[;opcode2[;opcode3]][ format value1 ... valueN] ";

fn show_usage(world: &mut World, client_id: u32, usage: &str) {
    send_message(world, client_id, usage);
    admin_forge(world, client_id);
}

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
        let template = crate::game_loop::helpers::read_htm_for_client(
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
                let _ = write!(send_bypass, " $v{i}");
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

pub(super) fn admin_forge_send(world: &mut World, client_id: u32, gm_oid: i32, args: &[&str]) {
    let Some(method) = args.first() else {
        return;
    };
    if !validate_method(method) {
        send_message(world, client_id, "Invalid method!");
        show_usage(world, client_id, SEND_USAGE);
        return;
    }
    let Some(op_arg) = args.get(1) else {
        show_usage(world, client_id, SEND_USAGE);
        return;
    };
    let opcodes: Vec<String> = op_arg.split(';').map(str::to_string).collect();
    if !validate_opcodes(&opcodes) {
        send_message(world, client_id, "Invalid op codes!");
        show_usage(world, client_id, SEND_USAGE);
        return;
    }
    let format = args.get(2).map(|f| (*f).to_string());
    if let Some(f) = &format
        && !validate_format(f)
    {
        send_message(world, client_id, "Format invalid!");
        show_usage(world, client_id, SEND_USAGE);
        return;
    }
    let values: Vec<String> = args.iter().skip(3).map(|v| (*v).to_string()).collect();

    let bytes = match build_packet(
        world,
        gm_oid,
        &opcodes,
        format.as_deref().unwrap_or(""),
        &values,
    ) {
        Ok(bytes) => bytes,
        Err(BuildError::NotEnoughValues) => {
            send_message(world, client_id, "Not enough values!");
            show_usage(world, client_id, SEND_USAGE);
            return;
        }
        Err(BuildError::Unparsable) => {
            show_usage(world, client_id, SEND_USAGE);
            return;
        }
    };

    match *method {
        "sc" => {
            send_to_client(world, client_id, bytes);
        }
        "sb" => broadcast::broadcast_including_self(world, gm_oid, &bytes),
        _ => {
            show_usage(world, client_id, SEND_USAGE);
            return;
        }
    }
    show_values_page(world, client_id, &opcodes, format.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn opcodes_decode_hex_octal_and_decimal() {
        assert_eq!(decode_i64("0x2F"), Some(47));
        assert_eq!(decode_i64("#2F"), Some(47));
        assert_eq!(decode_i64("047"), Some(39));
        assert_eq!(decode_i64("47"), Some(47));
        assert_eq!(decode_i64("-0x10"), Some(-16));
        assert_eq!(decode_i64("nonsense"), None);
    }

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
        assert_eq!(out('s', "Hi"), vec![b'H', 0, b'i', 0, 0, 0]);
        assert_eq!(out('D', "1"), out('d', "1"));
    }

    #[test]
    fn the_array_operand_is_a_bigendian_bignum() {
        assert_eq!(big_integer_bytes("0"), Some(vec![0]));
        assert_eq!(big_integer_bytes("1"), Some(vec![1]));
        assert_eq!(big_integer_bytes("127"), Some(vec![0x7F]));
        assert_eq!(big_integer_bytes("255"), Some(vec![0x00, 0xFF]));
        assert_eq!(big_integer_bytes("-1"), Some(vec![0xFF]));
        assert_eq!(big_integer_bytes("256"), Some(vec![0x01, 0x00]));
    }

    #[test]
    fn a_missing_value_aborts_the_whole_packet() {
        let (world, ..) = crate::game_loop::testutils::admin_world();
        assert_eq!(
            build_packet(&world, 1, &["0x2F".into()], "dd", &["1".into()]),
            Err(BuildError::NotEnoughValues)
        );
        assert_eq!(
            build_packet(&world, 1, &["0x2F".into()], "d", &["x".into()]),
            Err(BuildError::Unparsable)
        );
        assert!(build_packet(&world, 1, &["0x2F".into()], "dd", &["1".into(), "2".into()]).is_ok());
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
