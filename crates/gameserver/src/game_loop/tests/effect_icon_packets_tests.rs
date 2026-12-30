//! The effect packets beside `AbnormalStatusUpdate`: `PartySpelled` (the
//! party's view of a member's or summon's buffs), `ShortBuffStatusUpdate`
//! (the healing-potion slot), `NpcInfoAbnormalVisualEffect` (an NPC's changed
//! visual effects) and `ServerObjectInfo` (an NPC whose run speed is 0).

use super::*;
use commons::network::PacketWriter;
use data::model::components::skills::Buffs;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::OperateType;

const A: i32 = 3001;
const B: i32 = 3002;
const SERVITOR_NPC: i32 = 14799;

/// A timed self-buff with one stat modifier, so it lands and stays.
fn timed_buff(id: i32, abnormal_type: &str, abnormal_time: i32) -> Skill {
    Skill {
        id,
        level: 2,
        operate_type: OperateType::Active,
        is_continuous: true,
        abnormal_time,
        abnormal_type: abnormal_type.into(),
        effects: vec![SkillEffect::StatModifier(test_stat_modifier_effect())],
        ..Default::default()
    }
}

/// Registers `skill` and lands it as `caster`'s continuous effect.
fn register_and_land(world: &mut World, caster: i32, target: i32, skill: &Skill) {
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_continuous_effects(world, caster, target, skill, None);
}

fn last_with(pkts: &[Vec<u8>], opcode: u8) -> Option<Vec<u8>> {
    pkts.iter()
        .rev()
        .find(|p| p.first() == Some(&opcode))
        .cloned()
}

fn buff_on(world: &World, oid: i32, skill_id: i32) -> model::skill::active_buff::ActiveBuff {
    let buffs = world.comp::<Buffs>(oid);
    let landed = buffs.0.iter().find(|x| x.skill_id == skill_id);
    landed.expect("the buff landed").clone()
}

/// `PartySpelled` as Java writes one buff row.
fn party_spelled_bytes(kind: i32, oid: i32, rows: &[(i32, i16, i32, i16)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0xF4);
    w.write_i32(kind);
    w.write_i32(oid);
    w.write_i32(rows.len() as i32);
    for &(id, level, client_id, secs) in rows {
        w.write_i32(id);
        w.write_i16(level);
        w.write_i16(0);
        w.write_i32(client_id);
        w.write_i16(secs);
    }
    w.into_bytes()
}

/// `EffectList.updateEffectIcons`: a party member's buff goes to the whole
/// party as `PartySpelled` (type 0, the member's id); a toggle stays off it.
#[test]
fn party_spelled_shows_a_members_buffs_to_the_party_without_toggles() {
    let (mut world, ..) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, A, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, B, 100, 0);
    make_party(&mut world, &[A, B], LootRule::FindersKeepers);
    let toggle = Skill {
        operate_type: OperateType::Toggle,
        abnormal_time: 0,
        ..timed_buff(9601, "TEST_TOGGLE", 0)
    };
    register_and_land(&mut world, A, A, &toggle);
    drain(&mut a_rx);
    drain(&mut b_rx);

    let buff = timed_buff(9602, "TEST_PARTY_BUFF", 600);
    register_and_land(&mut world, A, A, &buff);
    let client_id = buff_on(&world, A, 9602).abnormal_type_client_id;
    let expected = party_spelled_bytes(0, A, &[(9602, 2, client_id, 600)]);
    assert_eq!(
        last_with(&drain(&mut b_rx), 0xF4),
        Some(expected.clone()),
        "the other member"
    );
    assert_eq!(
        last_with(&drain(&mut a_rx), 0xF4),
        Some(expected),
        "and the member itself"
    );
}

/// `Party.addPartyMember` ("update partySpelled"): a buffed player joining
/// shows the party its buffs at once.
#[test]
fn party_spelled_goes_out_when_a_buffed_player_joins() {
    let (mut world, ..) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, A, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, B, 100, 0);
    register_and_land(&mut world, A, A, &timed_buff(9602, "TEST_PARTY_BUFF", 600));
    let client_id = buff_on(&world, A, 9602).abnormal_type_client_id;
    let party = make_party(&mut world, &[B], LootRule::FindersKeepers);
    drain(&mut a_rx);
    drain(&mut b_rx);

    crate::game_loop::party::membership::add_party_member(&mut world, party, A);
    let expected = party_spelled_bytes(0, A, &[(9602, 2, client_id, 600)]);
    assert!(
        drain(&mut b_rx).contains(&expected),
        "the member already there"
    );
    assert!(
        drain(&mut a_rx).contains(&expected),
        "and the one who joined"
    );
}

/// Out of a party, a player's buffs go to nobody as `PartySpelled`.
#[test]
fn party_spelled_is_not_sent_for_a_player_out_of_a_party() {
    let (mut world, ..) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, A, 0, 0);
    drain(&mut a_rx);
    register_and_land(&mut world, A, A, &timed_buff(9602, "TEST_PARTY_BUFF", 600));
    assert_eq!(last_with(&drain(&mut a_rx), 0xF4), None);
}

/// A servitor's buffs go to its unpartied owner as `PartySpelled` type 2.
#[test]
fn party_spelled_shows_a_servitors_buffs_to_its_owner() {
    let (mut world, ..) = combat_test_world();
    let mut t = data::npc_data::default_template(SERVITOR_NPC);
    t.type_name = "Servitor".into();
    t.level = 20;
    t.base_hp_max = 400.0;
    t.base_mp_max = 200.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    let mut a_rx = ingame_caster(&mut world, 1, A, 0, 0);
    let servitor =
        crate::game_loop::servitor::summon_servitor(&mut world, A, SERVITOR_NPC, 1111, 1200, 0, 0)
            .expect("summoned");
    drain(&mut a_rx);

    register_and_land(
        &mut world,
        A,
        servitor,
        &timed_buff(9603, "TEST_SERVITOR_BUFF", 300),
    );
    let client_id = buff_on(&world, servitor, 9603).abnormal_type_client_id;
    assert_eq!(
        last_with(&drain(&mut a_rx), 0xF4),
        Some(party_spelled_bytes(
            2,
            servitor,
            &[(9603, 2, client_id, 300)]
        ))
    );
}

/// A healing potion (`HP_RECOVER`) takes the short-buff slot: the drinker gets
/// `ShortBuffStatusUpdate(id, level, 0, seconds)` and no bar icon for it, and
/// the all-zero reset when it wears off.
#[test]
fn short_buff_status_update_shows_and_clears_a_healing_potion() {
    let (mut world, ..) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, A, 0, 0);
    drain(&mut a_rx);

    register_and_land(&mut world, A, A, &timed_buff(9604, "HP_RECOVER", 15));
    let out = drain(&mut a_rx);
    let mut w = PacketWriter::new();
    w.write_u8(0xFA);
    w.write_i32(9604);
    w.write_i16(2);
    w.write_i16(0);
    w.write_i32(15);
    assert_eq!(last_with(&out, 0xFA), Some(w.into_bytes()));
    let bar = last_with(&out, 0x85).expect("AbnormalStatusUpdate");
    assert_eq!(
        &bar[1..3],
        &0i16.to_le_bytes(),
        "no bar icon for the potion"
    );

    effects::handle_buff_expire(&mut world, A, 9604);
    assert_eq!(
        last_with(&drain(&mut a_rx), 0xFA),
        Some(vec![0xFA, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
    );
}

/// `Npc.updateAbnormalVisualEffects`: a buff with a visual effect landing on
/// an NPC, and wearing off, sends the players around it
/// `NpcInfoAbnormalVisualEffect` with the current set.
#[test]
fn npc_info_abnormal_visual_effect_follows_an_npcs_visual_set() {
    let (mut world, ..) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, A, 0, 0);
    add_test_npc(&mut world, NPC_OID, 40001, "Monster", 5, 60, 0, 0);
    drain(&mut a_rx);

    let stun = Skill {
        abnormal_visuals: vec![7],
        ..timed_buff(9605, "TEST_VISUAL", 30)
    };
    register_and_land(&mut world, A, NPC_OID, &stun);
    let mut w = PacketWriter::new();
    w.write_u8(0x4B);
    w.write_i32(NPC_OID);
    w.write_i32(0); // transformation display id
    w.write_i16(1);
    w.write_i16(7);
    assert_eq!(last_with(&drain(&mut a_rx), 0x4B), Some(w.into_bytes()));

    effects::handle_buff_expire(&mut world, NPC_OID, 9605);
    let mut w = PacketWriter::new();
    w.write_u8(0x4B);
    w.write_i32(NPC_OID);
    w.write_i32(0);
    w.write_i16(0);
    assert_eq!(last_with(&drain(&mut a_rx), 0x4B), Some(w.into_bytes()));
}

/// An NPC whose run speed is 0 (Java's only way there is a fixed-value
/// `RUN_SPEED` override) is shown as `ServerObjectInfo`, written per viewer:
/// a monster is auto-attackable, so its HP pair is filled in.
#[test]
fn server_object_info_replaces_npc_info_at_run_speed_zero() {
    let (mut world, ..) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, A, 0, 0);
    add_test_npc(&mut world, NPC_OID, 40001, "Monster", 5, 60, 0, 0);
    world
        .comp_mut::<model::components::stats::Speeds>(NPC_OID)
        .run_spd = 0.0;
    drain(&mut a_rx);

    game_loop::npc::introduce_npc(&mut world, NPC_OID);
    let out = drain(&mut a_rx);
    assert!(!has_opcode(&out, 0x0C), "no NpcInfo");
    let t = world.data.npc_data.get(40001).unwrap();
    let v = *world.vitals(NPC_OID);
    let c = *world.comp::<model::components::space::Collision>(NPC_OID);
    let mut w = PacketWriter::new();
    w.write_u8(0x92);
    w.write_i32(NPC_OID);
    w.write_i32(t.display_id + 1_000_000);
    w.write_string(""); // no server-side name
    w.write_i32(1); // auto-attackable
    w.write_i32(60);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0); // heading
    w.write_f64(1.0);
    w.write_f64(1.0);
    w.write_f64(c.radius);
    w.write_f64(c.height);
    w.write_i32(v.cur_hp as i32);
    w.write_i32(v.max_hp);
    w.write_i32(1);
    w.write_i32(0);
    assert_eq!(last_with(&out, 0x92), Some(w.into_bytes()));
}

/// `ExAbnormalStatusUpdateFromTarget`: every in-use effect but toggles (no
/// `isDisplayedForEffected` gate here), each with the caster's object id —
/// the "cast by" tooltip.
#[test]
fn target_window_buffs_skip_toggles_and_name_their_caster() {
    let (mut world, ..) = combat_test_world();
    let _a_rx = ingame_caster(&mut world, 1, A, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, B, 100, 0);
    let toggle = Skill {
        operate_type: OperateType::Toggle,
        abnormal_time: 0,
        ..timed_buff(9611, "TEST_TOGGLE", 0)
    };
    register_and_land(&mut world, B, B, &toggle);
    register_and_land(&mut world, A, B, &timed_buff(9612, "TEST_BUFF", 60));

    let buffs = world.comp::<Buffs>(B);
    let pkt = network::enter_world::ex_abnormal_status_update_from_target(
        B,
        buffs,
        &world.data.skill_data,
        world.tick,
    );
    assert_eq!(i32::from_le_bytes(pkt[3..7].try_into().unwrap()), B);
    assert_eq!(
        i16::from_le_bytes(pkt[7..9].try_into().unwrap()),
        1,
        "the toggle is left out"
    );
    assert_eq!(i32::from_le_bytes(pkt[9..13].try_into().unwrap()), 9612);
    // id, level, sub-level, abnormal type (short), time (short) — then the
    // effector.
    assert_eq!(
        i32::from_le_bytes(pkt[21..25].try_into().unwrap()),
        A,
        "cast by A"
    );
}

/// `AbnormalStatusUpdate` writes the remaining time with `writeOptionalInt`:
/// past `Short.MAX_VALUE` seconds a 0x7FFF marker and the full int, instead
/// of a wrapped short.
#[test]
fn abnormal_status_update_writes_long_durations_as_an_optional_int() {
    let (mut world, ..) = combat_test_world();
    let _a_rx = ingame_caster(&mut world, 1, A, 0, 0);
    register_and_land(&mut world, A, A, &timed_buff(9613, "TEST_LONG", 40_000));

    let buffs = world.comp::<Buffs>(A);
    let row = buffs.0.iter().find(|b| b.skill_id == 9613).unwrap();
    let secs = row.remaining_secs(world.tick);
    assert!(secs > i16::MAX as i32);
    let pkt =
        network::enter_world::abnormal_status_update(&Buffs(vec![row.clone()]), &[], world.tick);
    // 0x85, count, id(4) level(2) sub(2) type(4), then the time.
    assert_eq!(pkt[15..17], i16::MAX.to_le_bytes(), "the marker");
    assert_eq!(i32::from_le_bytes(pkt[17..21].try_into().unwrap()), secs);
    assert_eq!(pkt.len(), 21);
}

/// `BuffInfo.setInUse(true)`: a buff coming back into use is felt again, but
/// one restored at login (`hideStartMessage`) says nothing.
#[test]
fn a_restored_buff_coming_back_into_use_is_not_felt() {
    for restored in [false, true] {
        let (mut world, ..) = test_world();
        let mut rx = ingame_player(&mut world, 1, A, 0, 0, 0);
        world.data.skill_data.insert_for_test(Skill {
            id: 9_241,
            name: "Restored".into(),
            ..Default::default()
        });
        let mut buff = model::skill::active_buff::ActiveBuff::passive_pump(9_241, 1, Vec::new());
        buff.passive = false;
        buff.hide_start_message = restored;
        world.comp_mut::<Buffs>(A).0.push(buff);
        drain(&mut rx);
        // Hidden before, in use now: `setInUse(true)`.
        effects::notify_buff_list_change(&world, A, &[(9_241, 1, false, true, 0, 0)], None);
        assert_eq!(
            has_sm(
                &drain(&mut rx),
                server_packets::sm_ids::S1_S_EFFECT_CAN_BE_FELT
            ),
            !restored,
            "restored at login: {restored}"
        );
    }
}
