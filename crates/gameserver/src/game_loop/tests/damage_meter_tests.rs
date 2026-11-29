//! `DamageMeterManager`: the client's Damage Meter window.

use super::*;
use crate::game_loop::combat::DamageHit;
use crate::game_loop::upkeep::damage_meter;
use crate::model::components::summons::{PetOf, ServitorOf, SummonRef};
use crate::model::damage_meter::{
    FLAG_LIVE, FLAG_RAID, KIND_PET, KIND_PLAYER, NO_SOURCE, OPTION_KEEP_RECORDING, RowKey,
    SKILL_ATTACK, SKILL_REFLECT, ViewSettings,
};
use crate::network::server_packets::{self as sp, opcodes};

const ME: i32 = 5401;
const MATE: i32 = 5402;
const STRANGER: i32 = 5403;
const PET: i32 = 5404;
const MOB: i32 = game_loop::npc::FIRST_NPC_OBJECT_ID;
const RAID: i32 = MOB + 1;
const NOW: i64 = 1_800_000_000_000;

fn meter_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.cfg.client_ui.flags = sp::UI_FEATURE_DAMAGE_METER;
    let rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let _ = ingame_player(&mut world, 2, MATE, 100, 0, 0);
    let _ = ingame_player(&mut world, 3, STRANGER, 200, 0, 0);
    add_test_npc(&mut world, MOB, 20001, "Monster", 5, 0, 0, 0);
    add_test_npc(&mut world, RAID, 25001, "RaidBoss", 23, 0, 0, 0);
    (world, rx)
}

fn view(open: i32, options: i32, reset_seq: i32) -> ViewSettings {
    ViewSettings {
        open,
        segment: 0,
        tip_source: NO_SOURCE,
        detail_source: NO_SOURCE,
        options,
        reset_seq,
    }
}

fn open(world: &mut World, oid: i32, now: i64) {
    damage_meter::on_subscribe_at(world, oid, view(1, 0, 0), now);
}

fn swing(world: &mut World, attacker: i32, target: i32, amount: f64, now: i64) {
    damage_meter::on_damage_at(
        world,
        attacker,
        target,
        amount,
        DamageHit {
            critical: true,
            ..Default::default()
        },
        now,
    );
}

fn data(world: &World, oid: i32) -> &crate::model::damage_meter::MeterData {
    &world.damage_meter.viewers[&oid].data
}

/// The source total `(slot * 3 + kind)` of the live fight.
fn live_total(world: &World, oid: i32, source: usize) -> i64 {
    data(world, oid).current.as_ref().unwrap().sources[source]
        .as_ref()
        .map_or(0, |s| s.damage)
}

#[test]
fn enter_world_unlocks_the_meter_window() {
    assert_eq!(
        sp::ex_ui_features(32),
        [vec![0xFE, 0x14, 0x01, 0x09], 32i64.to_le_bytes().to_vec()].concat()
    );
}

#[test]
fn a_disabled_meter_answers_disabled() {
    let (mut world, mut rx) = meter_world();
    world.cfg.client_ui.flags = 0;
    drain(&mut rx);
    open(&mut world, ME, NOW);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_UI_FEATURES).unwrap();
    assert_eq!(pkt[3..], [0x0F, 2, 1]);
    assert!(world.damage_meter.viewers.is_empty());
}

#[test]
fn the_ex2_request_subscribes_and_the_meter_answers() {
    let (mut world, mut rx) = meter_world();
    drain(&mut rx);
    // sub 0x11, version 2, open 1, segment 0, tip/detail none, options 0,
    // reset 7.
    let body = [0x11, 2, 1, 0, 0, 0, 0, 255, 255, 0, 7];
    damage_meter::handle_ex2_at(&mut world, 1, &body, NOW);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_UI_FEATURES).unwrap();
    // sub, version, status OK, blocks roster|segments|totals, roster
    // version 1 (the viewer's own slot), select current.
    assert_eq!(pkt[3..10], [0x0F, 2, 0, 7, 1, 0, 0]);
    let v = &world.damage_meter.viewers[&ME];
    assert_eq!(v.reset_seq, 7);
    assert!(v.recording_started && v.subscribed);
    assert_eq!(v.data.roster[0].as_ref().unwrap().object_id, ME);

    // A wrong version, or a short body, is ignored.
    world.damage_meter.viewers.clear();
    damage_meter::handle_ex2_at(
        &mut world,
        1,
        &[0x11, 1, 1, 0, 0, 0, 0, 255, 255, 0, 7],
        NOW,
    );
    damage_meter::handle_ex2_at(&mut world, 1, &[0x11, 2, 1, 0, 0, 0, 0, 255, 255, 0], NOW);
    assert!(world.damage_meter.viewers.is_empty());
}

#[test]
fn only_an_opened_meter_records() {
    let (mut world, _rx) = meter_world();
    // Nobody subscribed: nothing to feed.
    swing(&mut world, ME, MOB, 50.0, NOW);
    assert!(world.damage_meter.viewers.is_empty());
    // A close before any open does not start the recording.
    damage_meter::on_subscribe_at(&mut world, ME, view(0, 0, 0), NOW);
    swing(&mut world, ME, MOB, 50.0, NOW);
    assert!(data(&world, ME).current.is_none());

    open(&mut world, ME, NOW);
    swing(&mut world, ME, MOB, 50.0, NOW);
    swing(&mut world, ME, MOB, 20.0, NOW + 100);
    assert_eq!(live_total(&world, ME, KIND_PLAYER as usize), 70);
    let stats = data(&world, ME).current.as_ref().unwrap().sources[0]
        .clone()
        .unwrap();
    assert_eq!((stats.hits, stats.crits, stats.max_hit), (2, 2, 50));
    assert_eq!(
        stats.rows[0].key,
        RowKey {
            kind: KIND_PLAYER,
            skill_id: SKILL_ATTACK,
            level: 0,
            sub_level: 0,
            dot: false
        }
    );
    // Self-damage is not counted.
    swing(&mut world, ME, ME, 10.0, NOW + 200);
    assert_eq!(live_total(&world, ME, 0), 70);
}

#[test]
fn a_party_member_and_a_pet_fill_their_own_slots() {
    let (mut world, _rx) = meter_world();
    make_party(&mut world, &[ME, MATE], LootRule::FindersKeepers);
    add_test_npc(&mut world, PET, 12077, "Pet", 5, 0, 0, 0);
    world.objects.add_components(
        &PET,
        ServitorOf {
            owner_object_id: MATE,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            life_remaining_ms: 0,
            following: false,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
        },
    );
    world.objects.add_components(
        &PET,
        PetOf {
            collar_object_id: 0,
            fed: 0,
            max_fed: 0,
            level: 7,
            exp: 0,
            sp: 0,
            exp_before_death: 0,
        },
    );
    world.objects.add_components(
        &MATE,
        SummonRef {
            servitor: None,
            pet: Some(PET),
        },
    );
    open(&mut world, ME, NOW);
    // The mate is not subscribed: their own meter stays empty.
    swing(&mut world, MATE, MOB, 30.0, NOW);
    swing(&mut world, PET, MOB, 12.0, NOW);
    swing(&mut world, STRANGER, MOB, 99.0, NOW);
    assert!(!world.damage_meter.viewers.contains_key(&MATE));

    // The opener sits in slot 0, the mate in slot 1 with their pet.
    let d = data(&world, ME);
    assert_eq!(d.roster[1].as_ref().unwrap().object_id, MATE);
    assert!(d.roster[2].is_none(), "a stranger is not recorded");
    assert_eq!(live_total(&world, ME, 3), 30);
    let pet = d.current.as_ref().unwrap().sources[3 + KIND_PET as usize]
        .as_ref()
        .unwrap();
    assert_eq!((pet.damage, pet.npc_id), (12, 12077));
    let mate = d.roster[1].as_ref().unwrap();
    assert_eq!((mate.pet_npc_id, mate.pet_level), (12077, 7));
    assert_eq!(mate.flags(), 2 | 8, "has a pet, and it is out");

    // Leaving the party marks the mate departed on the next send.
    world.parties.clear();
    world.objects.remove_component::<PartyRef>(&ME);
    damage_meter::update_at(&mut world, NOW + 500);
    assert!(data(&world, ME).roster[1].as_ref().unwrap().departed);
}

#[test]
fn five_quiet_seconds_close_a_fight_and_a_raid_labels_it() {
    let (mut world, _rx) = meter_world();
    open(&mut world, ME, NOW);
    swing(&mut world, ME, MOB, 40.0, NOW);
    swing(&mut world, ME, MOB, 10.0, NOW + 2000);
    damage_meter::update_at(&mut world, NOW + 7001);
    assert!(data(&world, ME).current.is_none());
    assert_eq!(data(&world, ME).fights.len(), 1);
    assert_eq!(data(&world, ME).overall_combat_ms, 2000);
    assert_eq!(data(&world, ME).fights[0].label_npc_id(), 20001);

    swing(&mut world, ME, RAID, 5.0, NOW + 8000);
    let current = data(&world, ME).current.as_ref().unwrap();
    assert_eq!(current.seq, 2);
    assert_eq!(current.flags & FLAG_RAID, FLAG_RAID);
    assert_eq!(current.label_npc_id(), 25001);
    let overall = data(&world, ME).overall.as_ref().unwrap();
    assert_eq!(overall.sources[0].as_ref().unwrap().damage, 55);

    // The ninth closed fight pushes the first out. The client heartbeats
    // meanwhile, or a minute of silence would stop the recording.
    for i in 0..9 {
        let t = NOW + 20_000 + i * 10_000;
        open(&mut world, ME, t);
        swing(&mut world, ME, MOB, 1.0, t);
        damage_meter::update_at(&mut world, t + 6000);
    }
    let fights: Vec<i32> = data(&world, ME).fights.iter().map(|f| f.seq).collect();
    assert_eq!(fights, (4..=11).collect::<Vec<_>>());
}

#[test]
fn a_skill_row_is_keyed_by_its_level_and_a_reflect_by_minus_one() {
    let (mut world, _rx) = meter_world();
    open(&mut world, ME, NOW);
    let skill = DamageHit {
        skill: true,
        skill_id: 1177,
        skill_level: 5,
        skill_sub_level: 1001,
        ..Default::default()
    };
    damage_meter::on_damage_at(&mut world, ME, MOB, 30.0, skill, NOW);
    damage_meter::on_damage_at(
        &mut world,
        ME,
        MOB,
        8.0,
        DamageHit {
            reflect: true,
            ..skill
        },
        NOW,
    );
    let rows = &data(&world, ME).current.as_ref().unwrap().sources[0]
        .as_ref()
        .unwrap()
        .rows;
    let keys: Vec<(i32, i32, i32)> = rows
        .iter()
        .map(|r| (r.key.skill_id, r.key.level, r.key.sub_level))
        .collect();
    assert_eq!(keys, [(1177, 5, 1001), (SKILL_REFLECT, 0, 0)]);
}

#[test]
fn a_reset_clears_the_fights_and_a_close_stops_the_recording() {
    let (mut world, _rx) = meter_world();
    open(&mut world, ME, NOW);
    swing(&mut world, ME, MOB, 40.0, NOW);
    // Same counter: a heartbeat, nothing cleared.
    open(&mut world, ME, NOW + 100);
    assert!(data(&world, ME).current.is_some());
    // A new counter (here a wrap to 0 from 255 would count too).
    damage_meter::on_subscribe_at(&mut world, ME, view(1, 0, 1), NOW + 200);
    assert!(data(&world, ME).current.is_none() && data(&world, ME).overall.is_none());
    assert!(data(&world, ME).roster[0].is_some(), "the roster is kept");

    // Closed with keep recording: still recording.
    damage_meter::on_subscribe_at(&mut world, ME, view(0, OPTION_KEEP_RECORDING, 1), NOW + 300);
    swing(&mut world, ME, MOB, 5.0, NOW + 400);
    assert_eq!(live_total(&world, ME, 0), 5);
    // Closed without it, the stop delay 0: recording ends at once.
    damage_meter::on_subscribe_at(&mut world, ME, view(0, 0, 1), NOW + 500);
    swing(&mut world, ME, MOB, 5.0, NOW + 600);
    assert_eq!(live_total(&world, ME, 0), 5);
}

#[test]
fn a_silent_client_stops_and_a_logout_drops_the_meter() {
    let (mut world, mut rx) = meter_world();
    open(&mut world, ME, NOW);
    swing(&mut world, ME, MOB, 40.0, NOW);
    drain(&mut rx);
    // A live fight pushes every second.
    damage_meter::update_at(&mut world, NOW + 1000);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_UI_FEATURES).unwrap();
    assert_eq!(pkt[14] as i32 & FLAG_LIVE, FLAG_LIVE);
    // Nothing moved after the fight closed: no push.
    damage_meter::update_at(&mut world, NOW + 6000);
    drain(&mut rx);
    damage_meter::update_at(&mut world, NOW + 7000);
    assert!(find_ex_opcode(&mut rx, opcodes::EX_UI_FEATURES).is_none());

    // No heartbeat for a minute: closed and no longer recording.
    damage_meter::update_at(&mut world, NOW + 61_000);
    assert!(!world.damage_meter.viewers[&ME].is_recording(NOW + 61_000));
    assert_eq!(world.damage_meter.viewers[&ME].open, 0);

    world.objects.despawn(&ME);
    damage_meter::update_at(&mut world, NOW + 62_000);
    assert!(world.damage_meter.viewers.is_empty());
}

#[test]
fn a_landed_hit_feeds_the_meter() {
    let (mut world, _rx) = meter_world();
    damage_meter::on_subscribe_at(&mut world, ME, view(1, 0, 0), commons::util::now_millis());
    game_loop::combat::apply_physical_damage(&mut world, ME, MOB, 10.0, DamageHit::default());
    assert_eq!(live_total(&world, ME, 0), 10);
}

#[test]
fn the_detail_block_lists_the_rows() {
    let mut d = crate::model::damage_meter::MeterData::default();
    let me = crate::model::damage_meter::RosterView {
        name: "A".into(),
        class_id: 1,
        level: 2,
        ..Default::default()
    };
    let target = crate::model::damage_meter::HitTarget {
        npc_id: 20001,
        raid: false,
        playable: false,
        npc: true,
    };
    let key = RowKey {
        kind: KIND_PLAYER,
        skill_id: 0,
        level: 0,
        sub_level: 0,
        dot: false,
    };
    d.record(ME, &me, KIND_PLAYER, 0, target, key, 9, true, NOW);
    let pkt = sp::ex_damage_meter(
        &d,
        &ViewSettings {
            open: 3,
            segment: 0,
            tip_source: 0,
            detail_source: 0,
            options: 0,
            reset_seq: 4,
        },
        NOW + 500,
    );
    let mut want = vec![0xFE, 0x14, 0x01, 0x0F, 2, 0];
    want.push(1 | 2 | 4 | 8 | 16);
    want.extend_from_slice(&1i16.to_le_bytes()); // roster version
    want.push(0); // select current
    want.extend_from_slice(&1i32.to_le_bytes()); // seq
    want.push(1); // live
    want.extend_from_slice(&500i32.to_le_bytes());
    want.push(4); // reset seq
    // Roster: one entry, slot 0, no flags.
    want.extend_from_slice(&[1, 0, 0]);
    want.extend_from_slice(&ME.to_le_bytes());
    want.extend_from_slice(&1i16.to_le_bytes());
    want.push(2);
    want.extend_from_slice(&1i16.to_le_bytes());
    want.extend_from_slice(&(b'A' as u16).to_le_bytes());
    // Segments: the live one, then overall ms and start seconds.
    want.push(1);
    want.extend_from_slice(&1i32.to_le_bytes());
    want.push(1);
    want.extend_from_slice(&20001i32.to_le_bytes());
    want.extend_from_slice(&500i32.to_le_bytes());
    want.extend_from_slice(&500i32.to_le_bytes());
    want.extend_from_slice(&((NOW / 1000) as i32).to_le_bytes());
    // Totals.
    want.extend_from_slice(&[1, 0]);
    want.extend_from_slice(&9i64.to_le_bytes());
    // The row, as the tip writes it, then as the detail does.
    let row = |w: &mut Vec<u8>, full: bool| {
        w.push(0);
        w.extend_from_slice(&0i32.to_le_bytes());
        w.extend_from_slice(&0i16.to_le_bytes());
        w.extend_from_slice(&0i16.to_le_bytes());
        w.push(0);
        w.extend_from_slice(&9i64.to_le_bytes());
        if full {
            w.extend_from_slice(&1i32.to_le_bytes());
            w.extend_from_slice(&1i32.to_le_bytes());
            w.extend_from_slice(&9i64.to_le_bytes());
        }
    };
    want.extend_from_slice(&[0, 0, 1]);
    row(&mut want, false);
    want.extend_from_slice(&[0, 0]);
    for v in [1i32, 1, 1] {
        want.extend_from_slice(&v.to_le_bytes());
    }
    want.extend_from_slice(&9i64.to_le_bytes());
    want.extend_from_slice(&1i16.to_le_bytes());
    want.push(1);
    row(&mut want, true);
    assert_eq!(pkt, want);
}
