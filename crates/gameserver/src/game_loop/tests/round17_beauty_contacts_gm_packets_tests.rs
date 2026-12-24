//! Round 17 parity audit: beauty shop, nicknames, contacts, petitions and the
//! GM view packets (network batch 13, first half)
//! (`docs/salvation/parity-audit-2026-12-24-round17-beauty-contacts-gm-packets.md`).

use super::*;

use commons::network::PacketReader;

const GM: i32 = 9801;
const TARGET: i32 = 9802;
/// "Kamaelic Circlet": one `<cond>` block, `races="KAMAEL"`.
const KAMAELIC_CIRCLET: i32 = 9396;
const SWORD: i32 = 2551;
/// A plain (mask 0) item row: mask through the two protocol-140 bytes.
const ROW: usize = 43;
/// The "available" byte's offset inside a row.
const AVAILABLE_AT: usize = 40;

/// A GM (level 100) on client 1 and a Human player on client 2; the GM's
/// receiver, then the target's.
fn gm_and_target() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = admin_world();
    let rx = ingame_player_access(&mut world, 1, GM, 100);
    let target_rx = ingame_player_access(&mut world, 2, TARGET, 0);
    (world, rx, target_rx)
}

fn gm_command(world: &mut World, name: &str, command: i32) {
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.write_i32(command);
    let body = [vec![cop::REQUEST_GM_COMMAND], w.into_bytes()].concat();
    on_packet(world, 1, body);
}

fn find(out: &[Vec<u8>], opcode: u8) -> Vec<u8> {
    out.iter()
        .find(|p| p[0] == opcode)
        .cloned()
        .unwrap_or_else(|| panic!("packet {opcode:#x}"))
}

// --- contacts ---------------------------------------------------------------

/// J, fixed: `ExConfirmAddingContact` goes out as `EX_CONFIRM_ADDING_POST_FRIEND`
/// (FE:0xD3), not Java's High Five number 0xD2 (the clan-hall auction command
/// on this protocol).
#[test]
fn the_contact_confirmation_uses_the_post_friend_opcode() {
    let pkt = server_packets::ex_confirm_adding_contact("Bob", true);
    assert_eq!(&pkt[..3], &[0xFE, 0xD3, 0x00]);
    assert_eq!(&pkt[pkt.len() - 4..], &[1, 0, 0, 0]);
    let list = server_packets::ex_show_contact_list(&[]);
    assert_eq!(&list[..3], &[0xFE, 0xD4, 0x00], "the list stays FE:0xD4");
}

// --- RequestGMCommand -------------------------------------------------------

/// Every pane names the player by `player.getName()`, not as the GM typed it.
#[test]
fn the_gm_panes_name_the_player_as_stored() {
    let (mut world, mut rx, _target_rx) = gm_and_target();
    drain(&mut rx);
    gm_command(&mut world, &format!("p{TARGET}"), 3);
    let pkt = find(&drain(&mut rx), server_packets::opcodes::GM_VIEW_SKILL_INFO);
    let mut r = PacketReader::new(&pkt[1..]);
    assert_eq!(
        r.read_string().as_deref(),
        Some(format!("P{TARGET}").as_str())
    );
}

/// `GMViewSkillInfo` writes `getSkillList()`, the rows `SkillList` writes: a
/// transient clan skill is on it (the port listed the skill book alone).
#[test]
fn the_skill_pane_lists_the_clan_skills_too() {
    let (mut world, mut rx, _target_rx) = gm_and_target();
    world
        .objects
        .get_component_mut::<model::components::skills::ClanSkills>(&TARGET)
        .expect("every player carries the component")
        .0
        .insert(99_001, 1);
    drain(&mut rx);
    gm_command(&mut world, &format!("P{TARGET}"), 3);
    let pkt = find(&drain(&mut rx), server_packets::opcodes::GM_VIEW_SKILL_INFO);
    let rows = crate::game_loop::helpers::skill_list_rows(&world, TARGET).unwrap();
    assert!(
        rows.iter().any(|r| r.id == 99_001),
        "the clan skill is listed"
    );
    assert_eq!(
        pkt,
        server_packets::gm_view_skill_info(&format!("P{TARGET}"), &rows)
    );
}

/// `GMViewItemList` rows carry `Item.isAvailable()` on the owner: the Kamaelic
/// Circlet is red for a Human.
#[test]
fn the_inventory_pane_writes_the_available_byte() {
    let (mut world, mut rx, _target_rx) = gm_and_target();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    inventory::add_inventory_item(&mut world, TARGET, SWORD, 1).unwrap();
    inventory::add_inventory_item(&mut world, TARGET, KAMAELIC_CIRCLET, 1).unwrap();
    let oid_of = |world: &World, item_id| {
        world
            .objects
            .get_component::<Inventory>(&TARGET)
            .and_then(|inv| inv.first_of_item(item_id))
            .map(|it| it.object_id)
            .unwrap()
    };
    let (sword, circlet) = (oid_of(&world, SWORD), oid_of(&world, KAMAELIC_CIRCLET));
    drain(&mut rx);
    gm_command(&mut world, &format!("P{TARGET}"), 5);
    let pkt = find(&drain(&mut rx), 0x9A);
    let mut r = PacketReader::new(&pkt[1..]);
    assert_eq!(r.read_u8(), Some(1));
    r.read_string();
    r.read_i32(); // inventory limit
    let n = r.read_i32().unwrap() as usize;
    let rows: Vec<(i32, u8)> = (0..n)
        .map(|_| {
            let row = r.read_bytes(ROW).expect("a whole row").to_vec();
            assert_eq!(row[0], 0, "a plain row");
            (
                i32::from_le_bytes(row[1..5].try_into().unwrap()),
                row[AVAILABLE_AT],
            )
        })
        .collect();
    assert!(rows.contains(&(sword, 1)));
    assert!(rows.contains(&(circlet, 0)), "the race gate fails: red");
}

/// A clan's warehouse pane is named after the clan leader
/// (`clan.getLeaderName()`), not the clan name the GM typed.
#[test]
fn the_clan_warehouse_pane_names_the_leader() {
    let (mut world, mut rx, _target_rx) = gm_and_target();
    let mut clan = test_clan(77, 3077);
    clan.members.push(clan_member(3077, "Leader"));
    world.clans.insert(77, clan);
    drain(&mut rx);
    gm_command(&mut world, "clan77", 6);
    let out = drain(&mut rx);
    let pkt = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::GM_VIEW_WAREHOUSE_WITHDRAW_LIST && p[1] == 1)
        .expect("the type-1 page");
    let mut r = PacketReader::new(&pkt[2..]);
    assert_eq!(r.read_string().as_deref(), Some("Leader"));
}

/// `GMViewPledgeInfo` writes the clan's rank (a lone level-5 clan is first),
/// where the port wrote 0.
#[test]
fn the_pledge_pane_writes_the_clan_rank() {
    let (mut world, mut rx, _target_rx) = gm_and_target();
    let mut clan = test_clan(77, TARGET);
    clan.members.push(clan_member_p(TARGET));
    world.clans.insert(77, clan);
    world
        .objects
        .get_component_mut::<Player>(&TARGET)
        .unwrap()
        .clan_id = 77;
    // The rank is `updateClanRanks`' cache (round 23).
    crate::game_loop::clans::update_clan_ranks(&mut world);
    drain(&mut rx);
    gm_command(&mut world, &format!("P{TARGET}"), 2);
    let pkt = find(
        &drain(&mut rx),
        server_packets::opcodes::GM_VIEW_PLEDGE_INFO,
    );
    let mut r = PacketReader::new(&pkt[1..]);
    r.read_i32();
    r.read_string();
    assert_eq!(r.read_i32(), Some(77));
    r.read_i32();
    r.read_string(); // clan name
    r.read_string(); // leader
    let ints: Vec<i32> = (0..6).map(|_| r.read_i32().unwrap()).collect();
    // crest, level, castle, hideout, fort, rank
    assert_eq!(ints[1], 5);
    assert_eq!(ints[5], 1, "rank");
}

/// The status pane's "High Five exp %" is Java's float division, widened.
#[test]
fn the_status_pane_exp_fraction_is_a_float_division() {
    let (mut world, mut rx, _target_rx) = gm_and_target();
    let this = world.data.experience.exp_for_level(40);
    let next = world.data.experience.exp_for_level(41);
    let span = next - this;
    {
        let p = world.objects.get_component_mut::<Player>(&TARGET).unwrap();
        p.level = 40;
        p.exp = this + span / 3;
    }
    drain(&mut rx);
    gm_command(&mut world, &format!("P{TARGET}"), 1);
    let pkt = find(
        &drain(&mut rx),
        server_packets::opcodes::GM_VIEW_CHARACTER_INFO,
    );
    let mut r = PacketReader::new(&pkt[1..]);
    for _ in 0..5 {
        r.read_i32();
    }
    r.read_string();
    for _ in 0..4 {
        r.read_i32();
    }
    r.read_i64();
    let written = f64::from_le_bytes(r.read_bytes(8).unwrap().try_into().unwrap());
    let expected = if span > 0 {
        f64::from((span / 3) as f32 / span as f32)
    } else {
        0.0
    };
    assert_eq!(written.to_bits(), expected.to_bits());
}

// --- SendBypassBuildCmd -----------------------------------------------------

/// An empty `//` command reaches the handler as `admin_`, which has none.
#[test]
fn an_empty_build_command_does_not_exist() {
    let (mut world, mut rx, _target_rx) = gm_and_target();
    drain(&mut rx);
    on_packet(&mut world, 1, build_admin(""));
    let texts: Vec<String> = drain(&mut rx)
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert!(
        texts.iter().any(|t| t == "The command '' does not exist!"),
        "{texts:?}"
    );
}
