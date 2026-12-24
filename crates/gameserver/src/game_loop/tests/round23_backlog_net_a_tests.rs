//! Round 23 backlog, first half of "Network/packets"
//! (`parity-audit-2026-12-24-round23-backlog-net-a.md`). Deterministic: no
//! roll, no wall clock.

use super::*;
use crate::model::components::stats::BarCheck;
use crate::network::server_packets::opcodes;

const ME: i32 = 23_101;
const OTHER: i32 = 23_102;
const MOB: i32 = 23_201;

// --- §4: NPC attack stance --------------------------------------------------

/// `clientStartAutoAttack`: the first hit broadcasts `AutoAttackStart`, a
/// second while the flag is up does not; `clientStopAutoAttack` (the ACTIVE
/// intention) broadcasts `AutoAttackStop` once.
#[test]
fn an_npc_broadcasts_its_attack_stance_once() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    add_test_npc(&mut world, MOB, 23_901, "Monster", 10, 1100, 1000, 0);
    drain(&mut rx);

    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, MOB);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, MOB);
    let pkts = drain(&mut rx);
    let starts = pkts
        .iter()
        .filter(|p| p.first() == Some(&opcodes::AUTO_ATTACK_START))
        .count();
    assert_eq!(starts, 1, "one AutoAttackStart for the two hits");
    assert!(crate::game_loop::combat::has_attack_stance(&world, MOB));

    crate::game_loop::npc::ai::set_active(&mut world, MOB);
    crate::game_loop::combat::npc_client_stop_auto_attack(&mut world, MOB);
    assert_eq!(
        drain_count(&mut rx, opcodes::AUTO_ATTACK_STOP),
        1,
        "the stop goes out once"
    );
    assert!(!crate::game_loop::combat::has_attack_stance(&world, MOB));
}

// --- §5: teleport packet order ----------------------------------------------

/// `teleToLocation`: `ActionFailed` on the second casting bar ahead of the
/// `TeleportToLocation`.
#[test]
fn a_teleport_sends_the_second_bar_action_failed_first() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    drain(&mut rx);
    crate::game_loop::combat::death::teleport_player(&mut world, ME, 5000, 5000, 0);
    let pkts = drain(&mut rx);
    let bar = server_packets::action_failed_bar(1);
    let bar_at = pkts.iter().position(|p| *p == bar);
    let tele_at = pkts
        .iter()
        .position(|p| p.first() == Some(&opcodes::TELEPORT_TO_LOCATION));
    assert!(bar_at.is_some(), "ActionFailed(NORMAL_SECOND) sent");
    assert!(tele_at.is_some(), "TeleportToLocation sent");
    assert!(bar_at < tele_at);
}

// --- §10, §11: AbnormalStatusUpdate sub-level and aura time -----------------

#[test]
fn abnormal_status_update_writes_the_sub_level_and_an_untimed_aura() {
    let buffs = crate::model::components::skills::Buffs(vec![
        model::skill::active_buff::ActiveBuff {
            skill_id: 1_068,
            skill_level: 3,
            sub_level: 1_005,
            expires_at_tick: 1_200,
            ..test_buff()
        },
        model::skill::active_buff::ActiveBuff {
            skill_id: 1_284,
            skill_level: 1,
            aura: true,
            expires_at_tick: 1_200,
            ..test_buff()
        },
    ]);
    let pkt = crate::network::enter_world::abnormal_status_update(&buffs, 0);
    // opcode, count, then per entry: id i32, level i16, sub i16, type i32,
    // time i16.
    let entry = |i: usize| 3 + i * 14;
    let sub = i16::from_le_bytes([pkt[entry(0) + 6], pkt[entry(0) + 7]]);
    assert_eq!(sub, 1_005, "the enchanted buff keeps its sub-level");
    let aura_time = i16::from_le_bytes([pkt[entry(1) + 12], pkt[entry(1) + 13]]);
    assert_eq!(aura_time, -1, "an aura reads -1");
}

// --- §22: MagicSkillUse ground point -----------------------------------------

#[test]
fn a_raw_magic_skill_use_carries_the_ground_point() {
    let with = server_packets::magic_skill_use_raw(
        (1, 0, 0, 0),
        (1, 0, 0, 0),
        5103,
        1,
        0,
        0,
        Some((10, 20, 30)),
    );
    let without =
        server_packets::magic_skill_use_raw((1, 0, 0, 0), (1, 0, 0, 0), 5103, 1, 0, 0, None);
    assert_eq!(with.len(), without.len() + 12);
    // opcode + 8 ints + caster xyz = 45, then the ground-skill short.
    assert_eq!(i16::from_le_bytes([with[47], with[48]]), 1);
    assert_eq!(
        i32::from_le_bytes([with[49], with[50], with[51], with[52]]),
        10
    );
}

// --- §24: onActionRequest after the packet's refusals -----------------------

/// An unknown skill is refused by `RequestMagicSkillUse` itself, before
/// `onActionRequest`: the spawn protection stands.
#[test]
fn a_refused_unknown_skill_keeps_the_spawn_protection() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .spawn_protect_end_tick = world.tick + 6_000;
    let mut w = PacketWriter::new();
    w.write_i32(999_999); // no such skill
    w.write_i32(0);
    w.write_u8(0);
    crate::game_loop::skills::cast::handle_request_magic_skill_use(&mut world, 1, &w.into_bytes());
    assert!(crate::game_loop::combat::spawn_protection::is_protected(
        &world, ME
    ));
}

// --- §28, §31: relation loop ------------------------------------------------

/// `updatePvPFlag`'s visible-player loop skips an onlooker the hidden GM is
/// not visible for — its summons' entries included.
#[test]
fn a_hidden_gm_flag_change_tells_no_onlooker() {
    let (mut world, ..) = test_world();
    let _me = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    let mut other = ingame_player(&mut world, 2, OTHER, 1100, 1000, 0);
    crate::game_loop::helpers::update_admin_flags(&mut world, ME, |f| f.hidden = true);
    drain(&mut other);
    crate::game_loop::combat::pvp::update_pvp_flag(&mut world, ME, 1);
    assert_eq!(drain_count(&mut other, opcodes::RELATION_CHANGED), 0);
}

/// The same loop records what the onlooker now knows, so a later check with
/// nothing changed sends no second `RelationChanged`.
#[test]
fn a_flag_change_records_the_onlookers_relation() {
    let (mut world, ..) = test_world();
    let _me = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    let mut other = ingame_player(&mut world, 2, OTHER, 1100, 1000, 0);
    drain(&mut other);
    crate::game_loop::combat::pvp::update_pvp_flag(&mut world, ME, 1);
    assert_eq!(drain_count(&mut other, opcodes::RELATION_CHANGED), 1);
    assert!(
        world
            .objects
            .get_component::<Player>(&ME)
            .unwrap()
            .known_relations
            .contains_key(&OTHER)
    );
    crate::game_loop::character::player_info::refresh_relations_to_onlookers(&mut world, ME);
    assert_eq!(drain_count(&mut other, opcodes::RELATION_CHANGED), 0);
}

// --- §30: party window bar brackets -----------------------------------------

/// `needHpUpdate`: a bar seeded at 352 points moves one bracket per point;
/// a change inside the bracket is not news, leaving it is.
#[test]
fn a_bar_update_waits_for_the_bar_to_leave_its_bracket() {
    let mut bar = BarCheck::new(352.0);
    assert!(!bar.need(351.5, 1000.0), "inside the first bracket");
    assert!(bar.need(300.4, 1000.0), "left it");
    assert_eq!((bar.dec, bar.inc), (300.0, 301.0));
    assert!(!bar.need(300.9, 1000.0), "same bracket");
    assert!(bar.need(1.0, 1000.0), "1 HP or less always");
    assert!(bar.need(200.0, 300.0), "a bar under 352 points always");
}

// --- §34: trade rows ----------------------------------------------------------

/// `new ItemInfo(TradeItem)`: no mana (-1), no time (-9999).
#[test]
fn a_trade_row_carries_no_mana_or_time() {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    let template = world
        .data
        .item_data
        .get(crate::data::item_data::ADENA_ID)
        .expect("adena");
    let mut item = model::inventory::ItemInstance::new(5_001, crate::data::item_data::ADENA_ID, 1);
    item.mana_left = 30;
    let pkt = server_packets::trade_add(1, true, &item, template);
    // opcode, send type, the added count, then the row: mask, object id,
    // item id, T1, count, type2, customType1, equipped, body part, enchant,
    // customType2 — mana at 38, time at 42.
    let int_at = |o: usize| i32::from_le_bytes([pkt[o], pkt[o + 1], pkt[o + 2], pkt[o + 3]]);
    assert_eq!(int_at(38), -1, "no mana");
    assert_eq!(int_at(42), -9999, "no time");
}
