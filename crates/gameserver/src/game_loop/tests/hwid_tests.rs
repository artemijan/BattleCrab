//! HWID subsystem (G31 slice 5): the `RequestHardWareInfo` parse, HWID
//! punishment matching, and the post-enter-world re-check.

use super::*;

use crate::game_loop::moderation::punishment;
use crate::model::punishment::{PunishmentAffect, PunishmentType};
use crate::network::client_packets::session::HardwareInfo;

/// An Essence `RequestHardWareInfo` body, padding included.
fn hwinfo_body(mac: &str, cpu: &str, vga: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(mac);
    for v in [6i32, 10, 0, 22000] {
        w.write_i32(v); // platform, major, minor, build
    }
    w.write_i32(9); // directxVersion
    w.write_i32(1); // directxRevision
    w.write_bytes(&[0xEE; 16]);
    w.write_string(cpu);
    w.write_i32(3600); // cpuSpeed
    w.write_u8(8); // cpuCoreCount
    w.write_i32(-1);
    for v in [1i32, 16, 8192, 8192, 0] {
        w.write_i32(v); // vgaCount, vgaPcxSpeed, mem1-3
    }
    w.write_u8(0xEE);
    w.write_i32(24576); // videoMemory
    w.write_i32(-1);
    w.write_i16(12); // vgaVersion
    w.write_string(vga);
    w.write_string("31.0.15");
    w.into_bytes()
}

/// Register a hwid directly on a client (the ex-packet path's effect).
fn set_hwid(world: &mut World, client_id: u32, mac: &str) {
    world.hwids.insert(
        client_id,
        HardwareInfo {
            mac_address: mac.to_string(),
            ..Default::default()
        },
    );
}

#[test]
fn hardware_info_parses_every_kept_field() {
    let body = hwinfo_body("AA:BB:CC:DD:EE:FF", "Ryzen 9", "RTX 4090");
    let hw = HardwareInfo::read(&body).expect("parses");
    assert_eq!(hw.mac_address, "AA:BB:CC:DD:EE:FF");
    assert_eq!(hw.windows_major_version, 10);
    assert_eq!(hw.windows_build_number, 22000);
    assert_eq!(hw.cpu_name, "Ryzen 9");
    assert_eq!(hw.cpu_speed, 3600);
    assert_eq!(hw.cpu_core_count, 8);
    assert_eq!((hw.directx_version, hw.directx_revision), (9, 1));
    assert_eq!((hw.vga_count, hw.vga_pcx_speed), (1, 16));
    assert_eq!(
        (
            hw.phys_memory_slot1,
            hw.phys_memory_slot2,
            hw.phys_memory_slot3
        ),
        (8192, 8192, 0)
    );
    assert_eq!((hw.video_memory, hw.vga_version), (24576, 12));
    assert_eq!(hw.vga_name, "RTX 4090");
    assert_eq!(hw.vga_driver_version, "31.0.15");
    // The account variable's tab-joined form reads back whole.
    assert_eq!(HardwareInfo::from_stored(&hw.to_stored()), Some(hw));
}

#[test]
fn a_hwid_ban_disconnects_the_matching_client() {
    let (mut world, _tx, _rx, _link) = test_world();
    let _victim = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    set_hwid(&mut world, 2, "MAC-1");

    // Banning that HWID drives Java `BanHandler.onStart` over the matching player.
    punishment::start_punishment(
        &mut world,
        "MAC-1".to_string(),
        PunishmentAffect::Hwid,
        PunishmentType::Ban,
        0,
        "r".into(),
        "gm".into(),
    );
    assert!(
        world.clients.get(&2).is_none(),
        "the HWID-banned session was dropped"
    );
    // A different fingerprint is untouched.
    assert!(punishment::is_banned(
        &world,
        9,
        "acc",
        "1.2.3.4",
        Some("MAC-1")
    ));
    assert!(!punishment::is_banned(
        &world,
        9,
        "acc",
        "1.2.3.4",
        Some("MAC-2")
    ));
}

/// A player in the world with an account-variable store and a route trace.
fn hwid_player(world: &mut World, client_id: u32, oid: i32, hop: u8) {
    let _ = ingame_player(world, client_id, oid, 0, 0, 0);
    world.objects.add_components(
        &oid,
        crate::model::components::player::AccountVariables::default(),
    );
    world.client_traces.insert(client_id, [[hop, 0, 0, 1]; 5]);
}

fn stored_hwid(world: &World, oid: i32) -> String {
    crate::game_loop::helpers::account_var_int(world, oid, "HWID", String::new())
}

/// `EnterWorld`'s delayed check kicks a fingerprint banned by HWID, after
/// storing it on the account.
#[test]
fn the_delayed_check_kicks_a_hwid_ban() {
    let (mut world, _tx, _rx, _link) = test_world();
    punishment::start_punishment(
        &mut world,
        "MAC-9".to_string(),
        PunishmentAffect::Hwid,
        PunishmentType::Ban,
        0,
        "r".into(),
        "gm".into(),
    );
    hwid_player(&mut world, 2, 3002, 10);
    // The fingerprint arriving does nothing by itself.
    set_hwid(&mut world, 2, "MAC-9");
    assert!(world.clients.get(&2).is_some());
    punishment::delayed_hwid_check(&mut world, 2, 3002);
    assert!(world.clients.get(&2).is_none());
}

/// No fingerprint from the client: the last one seen on the same route
/// trace, else the account's stored one; `KickMissingHWID` kicks when
/// neither exists.
#[test]
fn a_missing_fingerprint_comes_from_the_trace_or_the_account() {
    let (mut world, _tx, _rx, _link) = test_world();
    hwid_player(&mut world, 2, 3002, 10);
    set_hwid(&mut world, 2, "MAC-1");
    punishment::delayed_hwid_check(&mut world, 2, 3002);
    assert!(stored_hwid(&world, 3002).starts_with("MAC-1\t"));

    // Same trace, no packet: inherits MAC-1.
    hwid_player(&mut world, 3, 3003, 10);
    punishment::delayed_hwid_check(&mut world, 3, 3003);
    assert_eq!(
        world.hwids.get(&3).map(|h| h.mac_address.as_str()),
        Some("MAC-1")
    );
    assert!(stored_hwid(&world, 3003).starts_with("MAC-1\t"));

    // Another trace, but the account remembers one.
    hwid_player(&mut world, 4, 3004, 20);
    let stored = HardwareInfo {
        mac_address: "MAC-4".into(),
        ..Default::default()
    }
    .to_stored();
    crate::game_loop::helpers::set_account_var_int(&mut world, 3004, "HWID", stored);
    punishment::delayed_hwid_check(&mut world, 4, 3004);
    assert_eq!(
        world.hwids.get(&4).map(|h| h.mac_address.as_str()),
        Some("MAC-4")
    );

    // Nothing anywhere: kept unless `KickMissingHWID`.
    hwid_player(&mut world, 5, 3005, 30);
    punishment::delayed_hwid_check(&mut world, 5, 3005);
    assert!(world.clients.get(&5).is_some());
    world.cfg.server.kick_missing_hwid = true;
    punishment::delayed_hwid_check(&mut world, 5, 3005);
    assert!(world.clients.get(&5).is_none());
}

/// `MaxPlayersPerHWID` counts every online player on the MAC, the newcomer
/// included, and kicks the newcomer past the limit.
#[test]
fn max_players_per_hwid_kicks_the_one_over() {
    let (mut world, _tx, _rx, _link) = test_world();
    world.cfg.server.max_players_per_hwid = 1;
    hwid_player(&mut world, 2, 3002, 10);
    set_hwid(&mut world, 2, "MAC-1");
    punishment::delayed_hwid_check(&mut world, 2, 3002);
    assert!(world.clients.get(&2).is_some());
    hwid_player(&mut world, 3, 3003, 20);
    set_hwid(&mut world, 3, "MAC-1");
    punishment::delayed_hwid_check(&mut world, 3, 3003);
    assert!(world.clients.get(&3).is_none());
    assert!(world.clients.get(&2).is_some());
}

/// `ServerConfig`: a per-HWID limit turns `KickMissingHWID` on.
#[test]
fn a_hwid_limit_forces_kick_missing() {
    let dir = std::env::temp_dir().join(format!("hwid_cfg_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("config")).unwrap();
    std::fs::write(dir.join("config/Server.ini"), "MaxPlayersPerHWID = 2\n").unwrap();
    let cfg = crate::config::ServerConfig::load_from(&format!("{}/", dir.display()));
    assert!(cfg.kick_missing_hwid);
    assert_eq!(cfg.max_players_per_hwid, 2);
    let _ = std::fs::remove_dir_all(dir);
}

/// **`//hwid` fills `charhwinfo.htm`, and a missing file is Java's
/// `setHtml(null)` NPE.**
#[test]
fn admin_hwid_shows_the_page_or_throws() {
    use crate::model::components::combat::TargetRef;
    let (mut world, ..) = admin_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7980, 100);
    let _p = ingame_player_access(&mut world, 2, 7981, 0);
    set_hwid(&mut world, 2, "MAC-7");
    world.objects.add_components(&7980, TargetRef(Some(7981)));
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("hwid"));
    let html = drain(&mut gm_rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("charhwinfo.htm");
    assert!(html.contains("MAC-7") && !html.contains("%macAddress%"));

    world.data.root = "/nonexistent/".to_string();
    on_packet(&mut world, 1, build_admin("hwinfo"));
    assert_eq!(
        drain(&mut gm_rx)
            .iter()
            .filter_map(|p| system_message_text(p))
            .collect::<Vec<_>>(),
        vec!["Exception during execution of  'admin_hwinfo': java.lang.NullPointerException: Cannot invoke \"String.length()\" because \"html\" is null".to_string()]
    );
}
