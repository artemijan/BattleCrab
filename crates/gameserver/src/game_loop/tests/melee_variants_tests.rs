//! Multi-hit melee swings (G20): dual-weapon split hits and the polearm sweep.

use super::*;

use data::item_data::kinds::{ItemKind, WeaponType};
use data::item_data::template::ItemTemplate;
use data::model::inventory::Inventory;
use data::model::stats::Stat;

pub(super) const ATTACKER: i32 = 2001;
pub(super) const CID: u32 = 1;
const DUAL_ID: i32 = 8200;
const POLE_ID: i32 = 8201;
pub(super) const SWORD_ID: i32 = 8202;

fn weapon_template(item_id: i32, radius: i32, angle: i32) -> ItemTemplate {
    ItemTemplate {
        attack_radius: radius,
        attack_angle: angle,
        ..gear(item_id, ItemKind::Weapon, data::item_data::SLOT_LR_HAND)
    }
}

pub(super) fn melee_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    // Real geometry: a polearm reaches 66 with a 120° arc; a sword 40/120.
    world
        .data
        .item_data
        .insert_for_test(weapon_template(DUAL_ID, 40, 120));
    world
        .data
        .item_data
        .set_weapon_type_for_test(DUAL_ID, WeaponType::Dual);
    world
        .data
        .item_data
        .insert_for_test(weapon_template(POLE_ID, 66, 120));
    world
        .data
        .item_data
        .set_weapon_type_for_test(POLE_ID, WeaponType::Pole);
    world
        .data
        .item_data
        .insert_for_test(weapon_template(SWORD_ID, 40, 120));
    world
        .data
        .item_data
        .set_weapon_type_for_test(SWORD_ID, WeaponType::Sword);
    (world, db, l)
}

pub(super) fn equip(world: &mut World, item_id: i32) {
    let obj_id = 0x5100_0000 + item_id;
    let World { objects, data, .. } = world;
    let inv = objects
        .get_component_mut::<Inventory>(&ATTACKER)
        .expect("inventory");
    inv.add_item(&data.item_data, obj_id, item_id, 1);
    inv.equip_item(
        &data.item_data,
        obj_id,
        data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
}

/// Grant Polearm Mastery's `ATTACK_COUNT_MAX` bonus directly (skill 216 is
/// `HitNumber` amount 5 → 4 extra targets beyond the base 1).
fn grant_hit_number(world: &mut World, extra: f64) {
    set_add_modifier(world, ATTACKER, Stat::AttackCountMax, extra);
}

/// The hits carried by the Attack packet: `(target_id, damage)`, first inline
/// then the additional-hit block.
fn attack_hits(pkts: &[Vec<u8>]) -> Vec<(i32, i32)> {
    let pkt = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::ATTACK)
        .expect("Attack packet");
    let mut r = commons::network::PacketReader::new(&pkt[1..]);
    let _attacker = r.read_i32().unwrap();
    let first_target = r.read_i32().unwrap();
    let _ss_substitute = r.read_i32().unwrap();
    let first_damage = r.read_i32().unwrap();
    let _flags = r.read_i32().unwrap();
    let _grade = r.read_i32().unwrap();
    let (_x, _y, _z) = (
        r.read_i32().unwrap(),
        r.read_i32().unwrap(),
        r.read_i32().unwrap(),
    );
    let extra = r.read_i16().unwrap();
    let mut out = vec![(first_target, first_damage)];
    for _ in 0..extra {
        let t = r.read_i32().unwrap();
        let d = r.read_i32().unwrap();
        let _f = r.read_i32().unwrap();
        let _g = r.read_i32().unwrap();
        out.push((t, d));
    }
    out
}

// ---------------------------------------------------------------------------

/// A **dual** weapon strikes the main target twice, each hit at half damage
/// and **independently rolled** (Java calls `generateHit` twice): pin one
/// crit and one plain hit through the forced-roll tape — under the old
/// shared-roll shape the two damages could never differ.
#[test]
fn dual_weapon_strikes_twice_with_independent_rolls() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, DUAL_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    drain(&mut out);

    // Per hit: miss(1000), crit(100), random-damage (the mob holds no
    // shield, so no shield roll). Hit 1 crits (roll 0), hit 2 doesn't (roll
    // 99); everything else identical.
    world.force_rolls([0, 0, 0, 0, 99, 0]);
    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    world.clear_forced_rolls();
    let hits = attack_hits(&drain(&mut out));

    assert_eq!(hits.len(), 2, "a dual swing carries two hits: {hits:?}");
    assert!(
        hits.iter().all(|(t, _)| *t == NPC_OID),
        "both land on the main target"
    );
    assert!(
        hits[0].1 > hits[1].1,
        "hit 1 crit, hit 2 didn't — the rolls are independent: {hits:?}"
    );
    assert!(hits[1].1 > 0, "the plain half still lands");
}

/// A single-handed weapon still swings once.
#[test]
fn single_weapon_strikes_once() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, SWORD_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    drain(&mut out);

    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    assert_eq!(attack_hits(&drain(&mut out)).len(), 1);
}

/// The polearm sweep: gated on `ATTACK_COUNT_MAX` (Polearm Mastery), not on
/// the weapon type, capped by it, and held to the weapon's radius (66) and arc
/// (120°). **Focus Attack (317)** trades it away: until G34 S4 the toggle was
/// a pure bonus, the sweep it gives up still happening.
#[test]
fn a_polearm_sweeps_its_arc_with_mastery_only() {
    // The mobs hit, as indexes into `at` (their x); the attacker faces +x and
    // swings at the first.
    let swing = |extra: f64, focus: f64, at: &[i32]| -> Vec<i32> {
        let (mut world, _db, _l) = melee_world();
        let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
        equip(&mut world, POLE_ID);
        grant_hit_number(&mut world, extra);
        set_add_modifier(
            &mut world,
            ATTACKER,
            Stat::PhysicalPolearmTargetSingle,
            focus,
        );
        for (oid, &x) in (NPC_OID..).zip(at) {
            add_test_npc(&mut world, oid, 20001, "Monster", 5, x, 0, 0);
        }
        world.position_mut(ATTACKER).heading = 0;
        drain(&mut out);
        combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
        attack_hits(&drain(&mut out))
            .iter()
            .map(|(target, _)| target - NPC_OID)
            .collect()
    };
    // Skill 216 is `HitNumber` amount 5: 4 extra targets beyond the base 1.
    assert_eq!(
        swing(4.0, 0.0, &[40, 55, 900]),
        [0, 1],
        "not the distant one"
    );
    assert_eq!(swing(0.0, 0.0, &[40, 50]), [0], "no mastery, no sweep");
    assert_eq!(swing(4.0, 0.0, &[40, -40]), [0], "180° behind");
    assert_eq!(swing(4.0, 1.0, &[40, 55]), [0], "Focus Attack");
    let capped = swing(1.0, 0.0, &[30, 35, 40, 45]);
    assert_eq!((capped.len(), capped[0]), (2, 0), "the base and one extra");
}

/// Each swept target gets a `generateHit` of its own: the main target's hit
/// lands while the neighbour's own miss roll misses — the extra hit no longer
/// copies the main one.
#[test]
fn each_swept_target_rolls_its_own_hit() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    equip(&mut world, POLE_ID);
    grant_hit_number(&mut world, 1.0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, 20001, "Monster", 5, 55, 0, 0);
    world.position_mut(ATTACKER).heading = 0;
    drain(&mut out);

    // Main: lands (0), no crit (99), random 0 (no shield, no shield roll).
    // Neighbour: its miss roll (999) misses.
    world.force_rolls([0, 99, 0, 999]);
    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    world.clear_forced_rolls();
    let hits = attack_hits(&drain(&mut out));
    assert_eq!(hits.len(), 2, "{hits:?}");
    assert_eq!(hits[0].0, NPC_OID);
    assert!(hits[0].1 > 0, "the main hit lands: {hits:?}");
    assert_eq!(hits[1], (NPC_OID + 1, 0), "the neighbour's own roll missed");
}

/// Java `doAutoAttack`: `!isPlayable() && isAttackDisabled()` refuses an NPC
/// still mid-swing (`isAttackingNow()`). The guard AI thinks on every event,
/// so without it a guard fighting a monster re-swung several times a tick —
/// one `Attack` broadcast per call, the client restarting the animation each.
#[test]
fn npc_mid_swing_does_not_swing_again() {
    const GUARD: i32 = 0x4000_0100;
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    add_test_npc(&mut world, GUARD, 20001, "Guard", 5, 40, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    drain(&mut out);

    let swings = |out: &mut _| {
        drain(out)
            .iter()
            .filter(|p| {
                p[0] == server_packets::opcodes::ATTACK
                    && i32::from_le_bytes(p[1..5].try_into().unwrap()) == GUARD
            })
            .count()
    };
    combat::do_auto_attack(&mut world, GUARD, NPC_OID);
    combat::do_auto_attack(&mut world, GUARD, NPC_OID);
    combat::do_auto_attack(&mut world, GUARD, NPC_OID);
    assert_eq!(swings(&mut out), 1, "one swing while the first is running");

    let end = world
        .comp::<data::model::components::combat::AttackState>(GUARD)
        .attack_end_tick;
    world.tick = end;
    combat::do_auto_attack(&mut world, GUARD, NPC_OID);
    assert_eq!(swings(&mut out), 1, "the next swing once it ended");
}

/// [`ATTACKER`] with a sword whose template says `isAttackWeapon="false"`, and a
/// monster [`NPC_OID`] in reach of it; nothing waits in the queue.
pub(super) fn holding_a_non_attack_weapon() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    world
        .data
        .item_data
        .insert_side_flags_for_test(SWORD_ID, false, false, None);
    equip(&mut world, SWORD_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    drain(&mut out);
    (world, out)
}

/// Round 8: `Creature.doAttack` refuses a non-GM swing with an
/// `isAttackWeapon="false"` weapon (the flags, the corroded rods): the
/// fishing-rod line for a rod, "That weapon cannot perform any attacks."
/// otherwise — no Attack packet.
#[test]
fn a_non_attack_weapon_cannot_swing() {
    let (mut world, mut out) = holding_a_non_attack_weapon();

    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    let pkts = drain(&mut out);
    assert!(pkts.iter().all(|p| p[0] != server_packets::opcodes::ATTACK));
    assert_eq!(
        ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::THAT_WEAPON_CANNOT_PERFORM_ANY_ATTACKS]
    );

    world
        .data
        .item_data
        .set_weapon_type_for_test(SWORD_ID, WeaponType::FishingRod);
    combat::do_auto_attack(&mut world, ATTACKER, NPC_OID);
    assert_eq!(
        ids_after_opcode(&drain(&mut out), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::YOU_LOOK_ODDLY_AT_THE_FISHING_POLE_IN_DISBELIEF_AND_REALIZE_THAT_YOU_CAN_T_ATTACK_ANYTHING_WITH_THIS]
    );
}

/// Round 8: `SkillCaster.checkUseConditions` — a non-GM holding a
/// `useWeaponSkillsOnly="true"` weapon may cast only its NORMAL item skills;
/// one with no `<skills>` at all (Java's null list) gates nothing.
#[test]
fn a_weapon_skills_only_weapon_refuses_other_skills() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    world
        .data
        .item_data
        .insert_side_flags_for_test(SWORD_ID, true, true, None);
    equip(&mut world, SWORD_ID);
    crate::game_loop::combat::target::set_ref(&mut world, ATTACKER, Some(ATTACKER));
    let casting = |world: &World| {
        world
            .objects
            .has_component::<data::model::components::combat::Casting>(&ATTACKER)
    };

    // No `<skills>` on the weapon: the cast starts.
    crate::game_loop::skills::cast::use_magic(&mut world, CID, ATTACKER, 1068, false, false);
    assert!(casting(&world), "a weapon without skills gates nothing");
    crate::game_loop::skills::cast::stop_casting(&mut world, ATTACKER);

    let mut flagged = weapon_template(SWORD_ID, 40, 120);
    flagged.item_skills = vec![(3000, 1)];
    world.data.item_data.insert_for_test(flagged);
    drain(&mut out);
    crate::game_loop::skills::cast::use_magic(&mut world, CID, ATTACKER, 1068, false, false);
    assert!(!casting(&world), "only the weapon's own skill may be cast");
    assert_eq!(
        ids_after_opcode(&drain(&mut out), server_packets::opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::THAT_WEAPON_CANNOT_USE_ANY_OTHER_SKILL_EXCEPT_THE_WEAPON_S_SKILL]
    );
}
