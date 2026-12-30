//! `SpecialCamera` (0xD6) — the cinematic camera packet.

/// Valakas's opening shot, transcribed from the script. The wire is **eleven**
/// ints after the opcode, not twelve: Java's canonical constructor accepts
/// `range` and never writes it. A port that serialised it would shift every
/// following field by four bytes and desync the whole cinematic.
#[test]
fn the_wire_carries_eleven_ints_and_drops_range() {
    // `new SpecialCamera(npc, 1800, 180, -1, 1500, 15000, 10000, 0, 0, 1, 0, 0)`
    let pkt = network::server_packets::special_camera(
        1_000,  // object id
        1_800,  // force
        180,    // angle1
        -1,     // angle2
        1_500,  // time
        15_000, // range — dropped
        10_000, // duration
        0, 0, 1, 0, 0,
    );
    assert_eq!(pkt.len(), 1 + 11 * 4, "opcode + eleven ints");
    assert_eq!(pkt[0], 0xD6);
    let fields: Vec<i32> = pkt[1..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| i32::from_le_bytes(*b))
        .collect();
    assert_eq!(
        fields,
        [1_000, 1_800, 180, -1, 1_500, 10_000, 0, 0, 1, 0, 0],
        "object id, force, angle1, angle2, time, duration (not range), \
         relYaw, relPitch, isWide, relAngle, unk"
    );
}
