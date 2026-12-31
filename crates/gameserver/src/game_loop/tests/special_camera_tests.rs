use super::*;

#[test]
fn the_wire_carries_eleven_ints_and_drops_range() {
    let pkt = network::server_packets::special_camera(
        1_000, 1_800, 180, -1, 1_500, 15_000, 10_000, 0, 0, 1, 0, 0,
    );
    assert_eq!(pkt.len(), 1 + 11 * 4, "opcode + eleven ints");
    assert_eq!(pkt[0], 0xD6);
    let fields = i32s(&pkt[1..]);
    assert_eq!(
        fields,
        [1_000, 1_800, 180, -1, 1_500, 10_000, 0, 0, 1, 0, 0],
        "object id, force, angle1, angle2, time, duration (not range), \
         relYaw, relPitch, isWide, relAngle, unk"
    );
}
