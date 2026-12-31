//! Antharas — the escalating, capped minion waves.

use commons::number::ToNumber;
use std::ops::RangeInclusive;

use super::*;
use crate::game_loop::helpers::{in_zone, is_dead};

use crate::game_loop::npc::bosses::antharas::{ANTHARAS, AntharasMinions};
use crate::game_loop::npc::bosses::{antharas, boss_threat, grand_boss};

const ANTHARAS_OID: i32 = NPC_OID + 120;
const BEHEMOTH: i32 = 29069;
const TERASQUE: i32 = 29190;

fn antharas_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let npcs = [
        (ANTHARAS, "GrandBoss", 85, 10_000.0),
        (BEHEMOTH, "Monster", 85, 10_000.0),
        (TERASQUE, "Monster", 85, 10_000.0),
    ];
    combat_world_of(0.0, npcs)
}

fn place_antharas(world: &mut World, (x, y, z): (i32, i32, i32)) {
    add_test_npc(world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, x, y, z);
}

/// His record, with `status`: 0 at rest, 1 waiting, 2 in the fight, 3 dead.
fn insert_antharas(world: &mut World, status: i32) {
    let record = model::grand_boss::GrandBoss {
        status,
        ..test_grand_boss(ANTHARAS)
    };
    world.grand_bosses.insert(ANTHARAS, record);
}

fn boss_status(world: &World) -> Option<i32> {
    grand_boss::status(world, ANTHARAS)
}

fn spawned(world: &mut World) -> usize {
    npc_oids_where(world, |n| n.npc_id == BEHEMOTH || n.npc_id == TERASQUE).len()
}

fn state(world: &World) -> AntharasMinions {
    *world.comp::<AntharasMinions>(ANTHARAS_OID)
}

fn set_state(world: &mut World, count: i32, multiplier: i32) {
    world
        .objects
        .add_components(&ANTHARAS_OID, AntharasMinions { count, multiplier });
}

/// The first two waves are a **single pair** each — the multiplier starts at
/// 0 (`resetFightState`) and only a multiplier above 1 buys a bigger wave.
#[test]
fn the_first_two_waves_are_one_pair_each() {
    let (mut world, _db, _l) = antharas_world();
    place_antharas(&mut world, (0, 0, 0));
    antharas::begin_waves(&mut world, ANTHARAS_OID);
    assert_eq!(state(&world).multiplier, 0);

    world.force_roll(50); // > 10: the multiplier grows
    antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(spawned(&mut world), 2, "one Behemoth and one Tarask");
    assert_eq!(state(&world).multiplier, 1);

    world.force_roll(50);
    antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(spawned(&mut world), 4, "again one pair");
    assert_eq!(
        state(&world).multiplier,
        2,
        "and the next wave will be bigger"
    );
}

/// One wave by the lair's population, the multiplier and the growth roll.
#[test]
fn a_wave_follows_the_ladder_up_to_the_cap() {
    for (label, count, multiplier, rolls, adds, next) in [
        // Eight adds is the largest wave, though the roll would grow it.
        ("the multiplier stops at four", 0, 4, &[50][..], 8, 4),
        // Growth is ~89% per wave (a roll above 10), not guaranteed.
        ("a low roll does not grow the wave", 0, 1, &[5], 2, 1),
        // Four pairs would need a count below 92; one pair is the next step.
        ("a pair near the cap", 95, 4, &[5], 2, 4),
        // At 98 a single, randomly chosen dragon (0 = Behemoth) fills the lair
        // to 99: "a pair if there's room for two" would stall it at 98.
        ("the last slot takes one", 98, 1, &[0, 5], 1, 1),
        ("a full lair takes none", 99, 1, &[5], 0, 1),
    ] {
        let (mut world, _db, _l) = antharas_world();
        place_antharas(&mut world, (0, 0, 0));
        set_state(&mut world, count, multiplier);
        let before = world.scheduler.len();
        world.force_rolls(rolls.iter().copied());

        antharas::handle_wave(&mut world, ANTHARAS_OID);

        assert_eq!(spawned(&mut world), adds, "{label}: adds");
        let after = state(&world);
        assert_eq!(after.count, count + adds.to_i32(), "{label}: count");
        assert_eq!(after.multiplier, next, "{label}: next multiplier");
        // Also when full, so the fight recovers as adds are killed.
        assert_eq!(world.scheduler.len(), before + 1, "{label}: next wave");
    }
}

// ---------------------------------------------------------------------------
// The entry cinematic (slice 17)
// ---------------------------------------------------------------------------

/// **Antharas chains, Valakas does not.** Each beat schedules exactly the next
/// one, so at any moment only a single cinematic timer is pending — unlike
/// Valakas, which arms all ten up front. Reusing the Valakas shape here would
/// have quietly changed the timing model, so the difference is pinned.
#[test]
fn the_cinematic_is_a_chain_not_a_batch() {
    let (mut world, _db, _l) = antharas_world();
    place_antharas(&mut world, (0, 0, 0));

    let before = world.scheduler.len();
    antharas::begin_cinematic(&mut world, ANTHARAS_OID);
    assert_eq!(
        world.scheduler.len() - before,
        1,
        "one beat armed, not five"
    );
}

/// Plays one beat of the entry cinematic beside a player. Returns what the
/// player is sent, and how many timers the beat armed.
fn cinematic_beat(beat: u8) -> (UnboundedReceiver<bytes::Bytes>, usize) {
    let (mut world, _db, _l) = antharas_world();
    let mut rx = ingame_caster(&mut world, 1, 9960, 0, 0);
    place_antharas(&mut world, (0, 0, 0));
    drain(&mut rx);

    let before = world.scheduler.len();
    antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, beat);
    (rx, world.scheduler.len() - before)
}

/// Each beat sends its camera shot and arms the next.
#[test]
fn each_beat_sends_a_shot_and_arms_the_next() {
    let (mut rx, armed) = cinematic_beat(0);
    assert_eq!(drain_count(&mut rx, 0xD6), 1, "one camera shot");
    assert_eq!(armed, 1, "and the next beat armed");
}

/// **Beat 3 forks**: it roars *and* schedules a second social action 5.2 s
/// later, independent of the camera chain — the only beat that arms two
/// timers, which a uniform "each beat arms one" port would lose.
#[test]
fn the_third_beat_forks_a_second_social() {
    let (mut rx, armed) = cinematic_beat(2);
    assert_eq!(armed, 2, "the next beat *and* the forked social");
    // `SocialAction` is 0x27 — the roar goes out with the shot, not only the
    // deferred one 5.2 s later.
    assert_eq!(
        drain_count(&mut rx, 0x27),
        1,
        "the roar accompanied the camera shot"
    );
}

/// The forked social fires on its own, 5.2 s after beat 3, when the chain has
/// moved on to its next shots.
#[test]
fn the_forked_social_fires_independently() {
    let (mut world, _db, _l) = antharas_world();
    let mut rx = ingame_caster(&mut world, 1, 9960, 0, 0);
    place_antharas(&mut world, (0, 0, 0));
    antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, 2);
    drain(&mut rx);

    advance_ticks(&mut world, 51);
    assert_eq!(drain_count(&mut rx, 0x27), 0, "not yet");
    advance_ticks(&mut world, 1);
    let second = network::server_packets::social_action(ANTHARAS_OID, 2);
    let socials: Vec<Vec<u8>> = drain(&mut rx)
        .into_iter()
        .filter(|p| p[0] == 0x27)
        .collect();
    assert_eq!(socials.len(), 1);
    assert_eq!(socials[0][..], second[..], "the second social, by itself");
}

/// The tail hands Antharas his AI back and **starts the minion waves** — so a
/// boss standing in its lair un-engaged is not already spawning adds.
#[test]
fn the_cinematic_tail_starts_the_waves() {
    let (mut world, _db, _l) = antharas_world();
    place_antharas(&mut world, (0, 0, 0));

    // One past the last camera beat is `START_MOVE`.
    antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, 5);
    assert!(
        world
            .objects
            .has_component::<AntharasMinions>(&ANTHARAS_OID),
        "the wave state exists, so the waves are running"
    );
}

/// Spawning Antharas runs the cinematic rather than going straight to waves —
/// the ordering that keeps an un-engaged boss quiet.
#[test]
fn spawning_starts_the_cinematic_not_the_waves() {
    let (mut world, _db, _l) = antharas_world();
    place_antharas(&mut world, (0, 0, 0));
    antharas::begin_cinematic(&mut world, ANTHARAS_OID);

    assert!(
        !world
            .objects
            .has_component::<AntharasMinions>(&ANTHARAS_OID),
        "no adds before the fight begins"
    );
}

// ---------------------------------------------------------------------------
// The entry gate (slice 18)
// ---------------------------------------------------------------------------

use crate::game_loop::npc::bosses::antharas::{EntryVerdict, PORTAL_STONE};

const LEADER: i32 = 9940;
const MEMBER: i32 = 9941;

fn gate_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = antharas_world();
    insert_antharas(&mut world, 0); // ALIVE — entry open
    add_quest_items(&mut world, &[(PORTAL_STONE, "Portal Stone", false)]);
    (world, db, l)
}

fn give_stone(world: &mut World, oid: i32) {
    give_item(world, oid, 7_900_000 + oid, PORTAL_STONE, 1);
}

/// The Heart's ladder for a player alone: the boss's state, then the room,
/// then the stone, so the player is told the real reason.
#[test]
fn a_solo_player_enters_by_state_room_and_stone() {
    let admitted = EntryVerdict::Admitted(vec![LEADER]);
    for (label, status, inside, stone, expected) in [
        ("with a stone", 0, 0, true, admitted),
        ("no stone", 0, 0, false, EntryVerdict::NoStone),
        ("dead, no stone", 3, 0, false, EntryVerdict::BossDead),
        (
            "fighting, no stone",
            2,
            0,
            false,
            EntryVerdict::AlreadyFighting,
        ),
        (
            "room for one, no stone",
            0,
            199,
            false,
            EntryVerdict::NoStone,
        ),
        ("full, no stone", 0, 200, false, EntryVerdict::LairFull),
    ] {
        let (mut world, _db, _l) = gate_world();
        let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
        insert_antharas(&mut world, status);
        if stone {
            give_stone(&mut world, LEADER);
        }
        // The lair is empty, so this is `try_enter` for the rows with 0 inside.
        assert_eq!(
            antharas::try_enter_with_occupancy(&mut world, LEADER, LEADER, inside),
            expected,
            "{label}"
        );
    }
}

/// **Only the leader may bring a group in.** A member who talks to the Heart
/// is refused rather than entering alone.
#[test]
fn a_party_member_cannot_let_the_group_in() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    let _rx2 = ingame_caster(&mut world, 2, MEMBER, 20, 0);
    make_party(&mut world, &[LEADER, MEMBER], LootRule::FindersKeepers);
    give_stone(&mut world, MEMBER);

    assert_eq!(
        antharas::try_enter(&mut world, MEMBER, MEMBER),
        EntryVerdict::NotLeader
    );
}

/// The leader brings only the members gathered at the Heart, by 3D distance
/// from the Heart **itself**: one 900 off comes, one 500 off on the map but
/// 900 below it stays behind, as does one far away. The leader stands 200 off
/// it, so that measuring from him would leave the first one out.
#[test]
fn the_leader_brings_only_members_near_the_heart() {
    let (mut world, _db, _l) = gate_world();
    let heart = NPC_OID + 160;
    add_test_npc(&mut world, heart, 13001, "Folk", 80, 0, 0, 0);
    let (below, straggler) = (MEMBER + 1, MEMBER + 2);
    let _rx = ingame_caster(&mut world, 1, LEADER, -200, 0);
    let _rx2 = ingame_caster(&mut world, 2, MEMBER, 900, 0);
    let _rx3 = ingame_caster(&mut world, 3, below, 500, 0);
    world.position_mut(below).z = -900;
    let _rx4 = ingame_caster(&mut world, 4, straggler, 0, 0);
    world.position_mut(straggler).x = 500_000;
    make_party(
        &mut world,
        &[LEADER, MEMBER, below, straggler],
        LootRule::FindersKeepers,
    );
    give_stone(&mut world, LEADER);

    match antharas::try_enter(&mut world, LEADER, heart) {
        EntryVerdict::Admitted(v) => {
            assert!(v.contains(&LEADER) && v.contains(&MEMBER), "{v:?}");
            assert!(!v.contains(&below), "1030 from the Heart: {v:?}");
            assert!(!v.contains(&straggler), "wandered off: {v:?}");
        }
        other => panic!("expected admission, got {other:?}"),
    }
}

/// **A group that would overfill the lair is refused outright**, not admitted
/// up to the limit — a raid is never split in half by the doorway.
///
/// Reached via `try_enter_with_occupancy`, which exists precisely so this rung
/// is testable: filling a 200-player lair for real is impractical, and a branch
/// no test can reach is a branch nothing checks.
#[test]
fn a_group_too_large_for_the_remaining_room_is_refused() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    let _rx2 = ingame_caster(&mut world, 2, MEMBER, 20, 0);
    make_party(&mut world, &[LEADER, MEMBER], LootRule::FindersKeepers);
    give_stone(&mut world, LEADER);

    // 199 already inside: room for one, and the party is two.
    assert_eq!(
        antharas::try_enter_with_occupancy(&mut world, LEADER, LEADER, 199),
        EntryVerdict::LairFull,
        "refused outright rather than admitting only the leader"
    );
    // Room for both, and they get in.
    assert!(matches!(
        antharas::try_enter_with_occupancy(&mut world, LEADER, LEADER, 198),
        EntryVerdict::Admitted(_)
    ));
}

/// In a command channel the **channel** leader brings the whole channel, and
/// a party leader inside it is not a leader here (`isInCC ?
/// cc.getMembers() : party.getMembers()`).
#[test]
fn a_command_channel_enters_under_its_leader() {
    use crate::game_loop::party::command_channel as cc;
    let (mut world, _db, _l) = gate_world();
    let other_leader = MEMBER + 1;
    let other_member = MEMBER + 2;
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    let _rx2 = ingame_caster(&mut world, 2, MEMBER, 20, 0);
    let _rx3 = ingame_caster(&mut world, 3, other_leader, 40, 0);
    let _rx4 = ingame_caster(&mut world, 4, other_member, 60, 0);
    let first = make_party(&mut world, &[LEADER, MEMBER], LootRule::FindersKeepers);
    let second = make_party(
        &mut world,
        &[other_leader, other_member],
        LootRule::FindersKeepers,
    );
    let cc_id = cc::create_channel(&mut world, LEADER, first);
    cc::add_party_to_channel(&mut world, cc_id, second);
    give_stone(&mut world, LEADER);
    give_stone(&mut world, other_leader);

    assert_eq!(
        antharas::try_enter(&mut world, other_leader, other_leader),
        EntryVerdict::NotLeader,
        "a party leader inside a channel does not lead it"
    );
    match antharas::try_enter(&mut world, LEADER, LEADER) {
        EntryVerdict::Admitted(mut v) => {
            v.sort_unstable();
            assert_eq!(v, vec![LEADER, MEMBER, other_leader, other_member]);
        }
        other => panic!("expected admission, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Skill selection (slice 19)
// ---------------------------------------------------------------------------

use crate::game_loop::npc::bosses::antharas::Choice;

const ANTH_JUMP: i32 = 4106;
const ANTH_TAIL: i32 = 4107;
const ANTH_DEBUFF: i32 = 4109;
const ANTH_MOUTH: i32 = 4110;
const ANTH_NORM_ATTACK: i32 = 4112;
const ATTACKER: i32 = 9950;

/// Antharas at the origin, and a target placed by hand so the arcs are exact.
fn skill_world(target_at: (i32, i32)) -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = antharas_world();
    place_antharas(&mut world, (0, 0, 0));
    add_test_npc(
        &mut world,
        ATTACKER,
        BEHEMOTH,
        "Monster",
        80,
        target_at.0,
        target_at.1,
        0,
    );
    (world, db, l)
}

fn wound_to(world: &mut World, fraction: f64) {
    let v = world.vitals_mut(ANTHARAS_OID);
    v.cur_hp = f64::from(v.max_hp) * fraction;
}

/// Force a run of rolls, then choose.
fn choose(world: &mut World, rolls: &[i32]) -> Option<Choice> {
    for r in rolls {
        world.force_roll(*r);
    }
    antharas::choose_skill(world, ANTHARAS_OID, ATTACKER)
}

/// **The tail sweep is gated on an absolute world angle, not on Antharas's
/// facing.** Java compares `calculateDirectionTo(target)` — plain `atan2` —
/// against a window around 180°, and never subtracts his heading. So the sweep
/// lands on a target due **west** of him whichever way he is turned.
///
/// This reads like a rear-arc check that lost its heading term, but the
/// datapack is the specification and "fixing" it would change how often the
/// tail lands. Pinned here so a later reader can see it is deliberate.
#[test]
fn the_tail_sweep_is_gated_on_world_west_not_on_facing() {
    // Due west, well inside 1423 units.
    let (mut world, _db, _l) = skill_world((-800, 0));
    world.position_mut(ANTHARAS_OID).heading = 0; // facing east
    let c = choose(&mut world, &[0]).unwrap();
    assert_eq!(
        c.skill_id, ANTH_TAIL,
        "west of him: the tail lands even facing away"
    );

    // Same distance, due east — the mirror position, and no tail.
    let (mut world, _db, _l) = skill_world((800, 0));
    world.position_mut(ANTHARAS_OID).heading = 32_768; // facing west
    let c = choose(&mut world, &[0, 99, 99, 99, 99, 1, 99]).unwrap();
    assert_ne!(
        c.skill_id, ANTH_TAIL,
        "east of him: no tail, however he faces"
    );
}

/// The arc gate is a **distance-and-angle pair**: the wide window is short
/// ranged and the narrow one reaches further. A target 1000 units west is
/// inside the far window; the same target at 1500 is outside both.
#[test]
fn the_tail_arc_has_two_windows() {
    for (x, expect_tail) in [(-1000, true), (-1500, false)] {
        let (mut world, _db, _l) = skill_world((x, 0));
        let c = choose(&mut world, &[0, 99, 99, 99, 99, 1, 99]).unwrap();
        assert_eq!(c.skill_id == ANTH_TAIL, expect_tail, "target at x={x}");
    }
}

/// **The curse only exists below half health.** A party that has seen Curse of
/// Antharas has burnt him past 50% — above it the branch is not even rolled.
#[test]
fn the_curse_is_a_below_half_health_skill() {
    // Inside the debuff arc (west, 400 units) but outside the tail's far
    // window, so the tail cannot pre-empt it.
    let angles = |w: &mut World| choose(w, &[99, 0]);

    let (mut world, _db, _l) = skill_world((-400, -100));
    wound_to(&mut world, 0.4);
    assert_eq!(
        angles(&mut world).unwrap().skill_id,
        ANTH_DEBUFF,
        "below half: cursed"
    );

    let (mut world, _db, _l) = skill_world((-400, -100));
    wound_to(&mut world, 0.6);
    assert_ne!(
        angles(&mut world).unwrap().skill_id,
        ANTH_DEBUFF,
        "above half: never"
    );
}

/// **Below 25% he leads with the Breath Attack**, before distance or angle is
/// consulted at all — the one skill that opens a band rather than closing it.
/// It goes out at level 2 (`new SkillHolder(4110, 2)`), the rest at level 1.
#[test]
fn the_breath_attack_opens_the_final_band_at_level_two() {
    // Far away, out of every arc.
    let choice_at = |fraction: f64, rolls: &[i32]| {
        let (mut world, _db, _l) = skill_world((5000, 5000));
        wound_to(&mut world, fraction);
        let c = choose(&mut world, rolls).unwrap();
        (c.skill_id, c.level)
    };
    assert_eq!(choice_at(0.1, &[0]), (ANTH_MOUTH, 2));
    assert_ne!(choice_at(0.26, &[0]).0, ANTH_MOUTH, "above the band");
    assert_eq!(choice_at(1.0, &[99; 12]), (ANTH_NORM_ATTACK, 1));
}

/// Every roll missing falls through to the ordinary attack, in **all four
/// bands** — the ladder always yields something.
#[test]
fn every_band_falls_back_to_the_ordinary_attack() {
    for fraction in [1.0, 0.6, 0.4, 0.1] {
        let (mut world, _db, _l) = skill_world((5000, 5000));
        wound_to(&mut world, fraction);
        let c = choose(&mut world, &[99; 12]).unwrap();
        assert_eq!(c.skill_id, ANTH_NORM_ATTACK, "at {fraction} health");
        assert!(!c.on_self, "the ordinary attack is aimed at the target");
    }
}

/// **The areas are cast on Antharas himself.** Java's `castOnTarget == false`
/// means the tail sweep, the curse and the stomp take *him* as their target —
/// they are centred on the boss, not on the player who drew them. Dropping
/// that distinction would make each of them a single-target hit.
#[test]
fn the_area_skills_are_cast_on_antharas_himself() {
    let (mut world, _db, _l) = skill_world((-800, 0));
    assert!(choose(&mut world, &[0]).unwrap().on_self, "tail");

    let (mut world, _db, _l) = skill_world((-400, -100));
    wound_to(&mut world, 0.4);
    assert!(choose(&mut world, &[99, 0]).unwrap().on_self, "curse");

    // The stomp: inside 1100 units but out of both arcs (due east).
    let (mut world, _db, _l) = skill_world((900, 0));
    wound_to(&mut world, 0.4);
    let c = choose(&mut world, &[99, 99, 0]).unwrap();
    assert_eq!(c.skill_id, ANTH_JUMP);
    assert!(c.on_self, "stomp");
}

/// Mid-fight, the attacker within reach of the tail, which is `tail`.
fn fight_with_a_tail(tail: Skill) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 2); // the damage hook only runs mid-fight
    let rx = ingame_caster(&mut world, 1, ATTACKER, -800, 0);
    place_antharas(&mut world, (0, 0, 0));
    set_mp_pool(&mut world, ANTHARAS_OID, 100_000.0, 100_000);
    world.data.skill_data.insert_for_test(tail);
    // In combat: the hit's own `addDamageHate` and stance already ran.
    add_hate(&mut world, ANTHARAS_OID, ATTACKER, 1.0, 0.0);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, ANTHARAS_OID);
    (world, rx)
}

/// **The end of the chain: a hit actually makes him cast.**
///
/// `manage_skills` and its Baium twin choose a skill; nothing called either
/// until this slice, so both bosses decided into the void and only ever swung.
/// This test goes through the real damage hook and asserts a `MagicSkillUse`
/// leaves the server — it fails against the previous commit.
#[test]
fn a_hit_makes_antharas_cast() {
    let (mut world, mut rx) = fight_with_a_tail(Skill {
        id: ANTH_TAIL,
        level: 1,
        ..Default::default()
    });
    drain(&mut rx);

    // No jitter, then the tail's opening roll.
    world.force_roll(0);
    world.force_roll(0);
    world.force_roll(0);
    antharas::on_antharas_damage(&mut world, ANTHARAS_OID, ATTACKER, 500, true);

    let casts = drain_count(&mut rx, 0x48); // MagicSkillUse
    assert_eq!(casts, 1, "the damage hook chose a skill and cast it");
}

/// He does not start a second cast while one is running — Java's
/// `if (npc.isCastingNow()) return`, which is what makes calling `manageSkills`
/// on *every* hit safe.
#[test]
fn a_second_hit_mid_cast_starts_nothing() {
    let (mut world, mut rx) = fight_with_a_tail(Skill {
        id: ANTH_TAIL,
        level: 1,
        hit_time: 5_000,
        ..Default::default()
    });
    // No jitter, the threat decay, the tail's opening roll.
    world.force_rolls([0, 0, 0]);
    antharas::on_antharas_damage(&mut world, ANTHARAS_OID, ATTACKER, 500, true);
    assert_eq!(casting_skill(&world, ANTHARAS_OID), Some(ANTH_TAIL));
    drain(&mut rx);

    world.clear_forced_rolls();
    world.force_rolls([0, 0, 0]);
    antharas::on_antharas_damage(&mut world, ANTHARAS_OID, ATTACKER, 500, true);
    let casts = drain_count(&mut rx, 0x48); // MagicSkillUse
    assert_eq!(casts, 0, "still casting the first");
    assert_eq!(
        world.forced_rolls_len(),
        2,
        "the hit's own jitter is rolled, but no target or skill is chosen"
    );
}

// ---------------------------------------------------------------------------
// Slice 20: the entry flow wired — Heart of Warding → WAITING → SPAWN.
// ---------------------------------------------------------------------------

const DIST_GAME: &str = data::DIST_GAME;

/// `player` stands in the box: its x and y, and about its height.
#[track_caller]
fn assert_teleported(
    world: &World,
    player: i32,
    (x, y, z): (RangeInclusive<i32>, RangeInclusive<i32>, i32),
    label: &str,
) {
    let pos = *world.position(player);
    let there = x.contains(&pos.x) && y.contains(&pos.y) && (pos.z - z).abs() < 100;
    assert!(there, "{label}: {pos:?}");
}

/// The full arc: an admitted player is teleported in, WAITING is set, and the
/// clock is NOT restarted by a second entrant — the boss takes the platform
/// exactly one window after the FIRST entry, crossing regions, flipping
/// `IN_FIGHT`, sounding the lair and arming the camera chain.
#[test]
fn the_heart_admits_waits_and_spawns_antharas() {
    let (mut world, _db, _l) = gate_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(DIST_GAME).into();
    let mut rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    let mut rx2 = ingame_caster(&mut world, 2, MEMBER, 10, 0);
    give_stone(&mut world, LEADER);
    give_stone(&mut world, MEMBER);
    place_antharas(&mut world, (0, 0, 0));
    drain(&mut rx);
    drain(&mut rx2);

    assert_eq!(
        antharas::heart_enter(&mut world, LEADER, LEADER),
        None,
        "admitted"
    );
    let nest = (179_700..=180_400, 113_800..=115_900, -7709);
    assert_teleported(&world, LEADER, nest, "teleported into the nest");
    assert_eq!(boss_status(&world), Some(1), "WAITING");

    // Half the 20-minute window passes; a second player enters. The clock
    // must NOT restart.
    advance_ticks(&mut world, 10 * 60 * 10);
    assert_eq!(
        antharas::heart_enter(&mut world, MEMBER, MEMBER),
        None,
        "second entrant admitted"
    );
    assert_eq!(boss_status(&world), Some(1), "still WAITING");

    // The remaining half elapses → SPAWN_ANTHARAS fires off the FIRST clock.
    advance_ticks(&mut world, 10 * 60 * 10 + 5);
    assert_eq!(boss_status(&world), Some(2), "IN_FIGHT");
    let boss_pos = *world.position(ANTHARAS_OID);
    assert_eq!(
        (boss_pos.x, boss_pos.y, boss_pos.z),
        (181_323, 114_850, -7618),
        "on the platform (teleToLocation's z + 5)"
    );
    // The region index followed the cross-region teleport.
    let new_region = data::model::region::region_of(181_323, 114_850, -7618);
    assert!(
        world
            .npc_regions
            .get(&new_region)
            .is_some_and(|ids| ids.contains(&ANTHARAS_OID)),
        "region index moved with him"
    );
    let old_region = data::model::region::region_of(0, 0, 0);
    assert!(
        !world
            .npc_regions
            .get(&old_region)
            .is_some_and(|ids| ids.contains(&ANTHARAS_OID)),
        "and left the old cell"
    );
    assert!(
        sound_names(&drain(&mut rx)).contains(&"BS02_A".to_string()),
        "the lair player heard BS02_A"
    );
}

/// The refusal htmls: a dead Antharas answers 13001-01, a stoneless visitor
/// 13001-03 — the ladder's verdicts drive the window the player reads.
#[test]
fn the_heart_serves_the_refusal_htmls() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);

    assert_eq!(
        antharas::heart_enter(&mut world, LEADER, LEADER),
        Some("13001-03.html"),
        "no stone"
    );
    world.grand_bosses.get_mut(&ANTHARAS).unwrap().status = 3;
    assert_eq!(
        antharas::heart_enter(&mut world, LEADER, LEADER),
        Some("13001-01.html"),
        "dead boss wins over the missing stone"
    );
}

/// The status-model fix: a killed Antharas stores DEAD as **3** (not the
/// two-state 1, which the four-state ladder reads as WAITING), entry refuses
/// it as `BossDead`, and the boot branch still recognises 3 as dead — an
/// elapsed window respawns him.
#[test]
fn a_dead_antharas_stores_three_and_still_respawns() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    give_stone(&mut world, LEADER);

    grand_boss::on_grand_boss_killed(&mut world, ANTHARAS);
    assert_eq!(boss_status(&world), Some(3), "four-state DEAD");
    assert_eq!(
        antharas::try_enter(&mut world, LEADER, LEADER),
        EntryVerdict::BossDead,
        "a dead boss refuses entry even with the stone"
    );

    // The window elapsed while the server was down: boot must respawn him.
    world.grand_bosses.get_mut(&ANTHARAS).unwrap().respawn_time = 1;
    grand_boss::resolve_at_boot(&mut world);
    assert_eq!(boss_status(&world), Some(0), "back to DORMANT");

    // The simple bosses keep the two-state pair.
    world.grand_bosses.insert(
        crate::game_loop::npc::bosses::core_boss::CORE,
        test_grand_boss(crate::game_loop::npc::bosses::core_boss::CORE),
    );
    grand_boss::on_grand_boss_killed(&mut world, crate::game_loop::npc::bosses::core_boss::CORE);
    assert_eq!(
        grand_boss::status(&world, crate::game_loop::npc::bosses::core_boss::CORE),
        Some(1),
        "Core's DEAD stays 1"
    );
}

/// Puts a folk NPC at `(x, y, z)`, and the leader, who spoke to it last, sends
/// `command`.
fn leader_bypasses_folk(
    world: &mut World,
    oid: i32,
    npc_id: i32,
    (x, y, z): (i32, i32, i32),
    command: &str,
) {
    register_npc_kind(world, npc_id, "Folk");
    add_test_npc(world, oid, npc_id, "Folk", 80, x, y, z);
    world.objects.add_components(&LEADER, LastFolkNpc(oid));
    bypass(world, 1, command);
}

/// The wiring itself — the whole point of this slice: the dist html's
/// `Quest Antharas enter` bypass reaches `heart_enter` through the real
/// bypass router and registered script, not through a direct call. (Slices
/// 12 and 18 both shipped complete, tested, *uncalled* functions; this test
/// is what would have caught them.)
#[test]
fn the_enter_bypass_reaches_the_ladder_through_the_router() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    give_stone(&mut world, LEADER);
    let heart_oid = NPC_OID + 130;
    let press = "Script Antharas ENTER";
    leader_bypasses_folk(&mut world, heart_oid, 13001, (20, 0, 0), press);

    let pos = *world.position(LEADER);
    assert!(
        (179_700..=180_400).contains(&pos.x),
        "the bypass admitted and teleported through the real router: {pos:?}"
    );
    assert_eq!(boss_status(&world), Some(1), "WAITING set");

    // And the cubic's bypass sends them back out — the cubic stands inside
    // the nest beside the teleported player (the Heart is 180k units away
    // now, and the bypass distance guard would rightly refuse it).
    let cube_oid = NPC_OID + 131;
    let beside = (pos.x + 20, pos.y, pos.z);
    let press = "Script Antharas EXIT";
    leader_bypasses_folk(&mut world, cube_oid, 31859, beside, press);
    let pos = *world.position(LEADER);
    assert!(
        (79800..=80400).contains(&pos.x),
        "EXIT through the router: {pos:?}"
    );
}

// ---------------------------------------------------------------------------
// The death tail — exit cube + zone clear (`onKill` / `CLEAR_ZONE`).
// ---------------------------------------------------------------------------

const CUBE: i32 = 31859;
/// A point inside the lair zone (12016) — Java's death-cube location.
const LAIR_POINT: (i32, i32, i32) = (177_615, 114_941, -7709);
const MINION_A: i32 = NPC_OID + 140;
const MINION_B: i32 = NPC_OID + 141;
const KILLER: i32 = 9960;

fn cube_in_lair(world: &World) -> Option<i32> {
    let zone = world.data.zone_data.by_id(70050)?;
    world.npc_regions.values().flatten().copied().find(|oid| {
        world
            .objects
            .get_component::<model::npc::Npc>(oid)
            .is_some_and(|n| n.npc_id == CUBE)
            && in_zone(world, *oid, zone)
    })
}

/// Killing Antharas (through the real `npc_do_die` death path) despawns the
/// adds, drops the exit cube in the lair, and arms the 15-minute zone clear.
#[test]
fn killing_antharas_spawns_the_exit_cube_and_clears_minions() {
    let (mut world, _db, _l) = gate_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(DIST_GAME).into();
    register_cube(&mut world, CUBE);
    let _rx = ingame_caster(&mut world, 1, KILLER, LAIR_POINT.0, LAIR_POINT.1);
    place_antharas(&mut world, LAIR_POINT);
    add_test_npc(
        &mut world,
        MINION_A,
        BEHEMOTH,
        "Monster",
        85,
        LAIR_POINT.0,
        LAIR_POINT.1,
        LAIR_POINT.2,
    );
    add_test_npc(
        &mut world,
        MINION_B,
        TERASQUE,
        "Monster",
        85,
        LAIR_POINT.0,
        LAIR_POINT.1,
        LAIR_POINT.2,
    );
    assert_eq!(spawned(&mut world), 2, "two adds before the kill");

    crate::game_loop::npc::death::npc_do_die(&mut world, ANTHARAS_OID, KILLER);

    assert_eq!(spawned(&mut world), 0, "DESPAWN_MINIONS cleared the adds");
    assert!(
        cube_in_lair(&world).is_some(),
        "the exit cube stands in the lair"
    );
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(|t| matches!(t, ScheduledTask::AntharasClearZone)),
        "CLEAR_ZONE armed"
    );
}

/// Antharas has just died in his lair; the killer stands on the spot.
fn killed_in_his_lair() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = gate_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(DIST_GAME).into();
    register_cube(&mut world, CUBE);
    let rx = ingame_caster(&mut world, 1, KILLER, LAIR_POINT.0, LAIR_POINT.1);
    world.position_mut(KILLER).z = LAIR_POINT.2; // the lair sits deep underground
    place_antharas(&mut world, LAIR_POINT);
    crate::game_loop::npc::death::npc_do_die(&mut world, ANTHARAS_OID, KILLER);
    (world, rx)
}

/// The auto-spawned death cube is talkable: `Quest Antharas teleportOut`
/// through the real bypass router sends the player to the Giran-side exit.
#[test]
fn the_death_cube_teleports_out_through_the_router() {
    let (mut world, _rx) = killed_in_his_lair();
    let cube_oid = cube_in_lair(&world).expect("cube spawned on death");

    // The killer stands beside the cube; the named bypass reaches teleportOut.
    world.objects.add_components(&KILLER, LastFolkNpc(cube_oid));
    bypass(&mut world, 1, "Script Antharas EXIT");

    let giran_side = (79800..=80400, 151_200..=152_300, -3534);
    let label = "the death cube teleported the player out";
    assert_teleported(&world, KILLER, giran_side, label);
}

/// The scheduled `CLEAR_ZONE` task, fired through the loop dispatch, ousts a
/// lingering player to the exit and despawns the cube (and any straggler).
#[test]
fn clear_zone_ousts_players_and_despawns_the_cube_through_the_loop() {
    let (mut world, _rx) = killed_in_his_lair();
    assert!(
        cube_in_lair(&world).is_some(),
        "cube present before the clear"
    );

    // Fire the armed clear immediately through the real dispatch.
    world
        .scheduler
        .schedule(world.tick, ScheduledTask::AntharasClearZone);
    advance_ticks(&mut world, 1);

    let pos = *world.position(KILLER);
    assert!(
        (79800..=80400).contains(&pos.x),
        "the lingering player was ousted to the exit: {pos:?}"
    );
    assert!(
        cube_in_lair(&world).is_none(),
        "the cube was despawned with the zone"
    );
}

// ---------------------------------------------------------------------------
// SET_REGEN + CHECK_ATTACK + the strider leg (the lifecycle/onAttack gaps)
// ---------------------------------------------------------------------------

use crate::game_loop::npc::bosses::combat::BossCombat;
use crate::game_loop::scheduler::ScheduledTask;

const AP_PLAYER: i32 = 9700;

/// **Antharas heals harder the lower his health**: he self-casts the
/// regeneration of the quarter he is in. On a boundary he still has the weaker
/// one (Java's `<`).
#[test]
fn antharas_heals_for_his_current_hp_band() {
    for (fraction, skill) in [
        (1.0, 4125),
        (0.75, 4125),
        (0.74, 4239),
        (0.5, 4239),
        (0.49, 4240),
        (0.25, 4240),
        (0.24, 4241),
    ] {
        let (mut world, _db, _l) = antharas_world();
        insert_antharas(&mut world, 2);
        place_antharas(&mut world, (0, 0, 0));
        set_mp_pool(&mut world, ANTHARAS_OID, 100_000.0, 100_000);
        wound_to(&mut world, fraction);
        for id in [4125, 4239, 4240, 4241] {
            stub_skill(&mut world, id, 1);
        }
        let before = world.scheduler.len();

        antharas::handle_set_regen(&mut world, ANTHARAS_OID);

        assert_eq!(
            casting_skill(&world, ANTHARAS_OID),
            Some(skill),
            "at {fraction} of his health"
        );
        assert!(world.scheduler.len() > before, "the regen beat re-armed");
    }
}

/// The regen beat stops with Antharas's death.
#[test]
fn the_regen_beat_stops_when_antharas_dies() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 3); // DEAD
    place_antharas(&mut world, (0, 0, 0));
    world.vitals_mut(ANTHARAS_OID).dead = true;
    let before = world.scheduler.len();

    antharas::handle_set_regen(&mut world, ANTHARAS_OID);

    assert_eq!(world.scheduler.len(), before, "no re-arm");
    assert_eq!(casting_skill(&world, ANTHARAS_OID), None, "no cast");
}

/// Java arms `SET_REGEN` in `onSpawn` and never checks the fight's state: a
/// resting Antharas heals too, and the beat is armed by his spawn, not by the
/// cinematic.
#[test]
fn the_regen_beat_runs_from_his_spawn_at_rest() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 0); // resting
    grand_boss::resolve_at_boot(&mut world);
    let oid = *world.npcs_with_id(ANTHARAS).first().expect("spawned");
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .contains(&ScheduledTask::AntharasSetRegen { antharas_oid: oid }),
        "armed by the spawn"
    );
    set_mp_pool(&mut world, oid, 100_000.0, 100_000);
    stub_skill(&mut world, 4125, 1);
    antharas::handle_set_regen(&mut world, oid);
    assert_eq!(
        casting_skill(&world, oid),
        Some(4125),
        "healthy band, at rest"
    );
}

/// **Fifteen idle minutes abandon the fight:** Antharas is parked at his resting
/// spot, reverts to the resting (re-enterable) status, and `resetFightState`
/// drops the waves, the threat table and the sandstorm, so a later fight
/// starts from nothing.
#[test]
fn a_fifteen_minute_idle_resets_antharas() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 2);
    place_antharas(&mut world, (179_011, 114_871, -7_704));
    world.objects.add_components(
        &ANTHARAS_OID,
        (
            BossCombat {
                last_attack_tick: 0,
                ..Default::default()
            },
            Sandstorm {
                state: SANDSTORM_WALKING,
                move_retries: 1,
            },
            CoreAiDisabled,
        ),
    );
    set_state(&mut world, 40, 3);
    world.force_roll(0);
    boss_threat::refresh_threat(&mut world, ANTHARAS_OID, AP_PLAYER, 100, 100);
    world.tick = 9_001; // > 15 min since last_attack 0

    antharas::handle_check_attack(&mut world, ANTHARAS_OID);

    assert_eq!(boss_status(&world), Some(0), "reverted to ALIVE");
    assert_eq!(
        at(&world, ANTHARAS_OID),
        (185_708, 114_298, -8_216),
        "parked at his resting spot (teleToLocation's z + 5)"
    );
    let has = &world.objects;
    assert!(
        !has.has_component::<AntharasMinions>(&ANTHARAS_OID),
        "waves"
    );
    assert!(
        !has.has_component::<boss_threat::BossThreat>(&ANTHARAS_OID),
        "threat"
    );
    assert!(!has.has_component::<Sandstorm>(&ANTHARAS_OID), "sandstorm");
    assert!(
        !has.has_component::<CoreAiDisabled>(&ANTHARAS_OID),
        "the storm's walk gave his AI back"
    );

    let before = world.scheduler.len();
    antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(spawned(&mut world), 0, "no wave");
    assert_eq!(world.scheduler.len(), before, "and none re-armed");
}

/// A Behemoth killed by someone inside the nest frees a slot in the count.
#[test]
fn a_behemoth_killed_in_the_nest_frees_a_slot() {
    let (mut world, _db, _l) = antharas_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    place_antharas(&mut world, (0, 0, 0));
    set_state(&mut world, 10, 2);
    let _rx = ingame_caster(&mut world, 1, AP_PLAYER, 0, 0);

    // Far from the nest: the count stands.
    antharas::on_behemoth_killed(&mut world, AP_PLAYER);
    assert_eq!(state(&world).count, 10);

    let p = world.position_mut(AP_PLAYER);
    (p.x, p.y, p.z) = (179_011, 114_871, -7_704);
    antharas::on_behemoth_killed(&mut world, AP_PLAYER);
    assert_eq!(state(&world).count, 9);
}

/// Where an NPC's walk leads, if it is on one.
fn walking_to(world: &World, oid: i32) -> Option<(i32, i32)> {
    let Movement(m) = world.objects.get_component::<Movement>(&oid)?;
    Some((m.dest_x, m.dest_y))
}

/// Antharas and a player in the nest, on the shipped zones.
fn nest_world(
    boss_at: (i32, i32, i32),
    player_at: (i32, i32, i32),
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = antharas_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(DIST_GAME).into();
    place_antharas(&mut world, boss_at);
    let (x, y, z) = player_at;
    let rx = ingame_caster(&mut world, 1, AP_PLAYER, x, y);
    world.position_mut(AP_PLAYER).z = z;
    (world, rx)
}

/// `START_MOVE` walks Antharas to his fighting point rather than placing him
/// there, and names a hero within 4000 to the nest.
#[test]
fn start_move_walks_and_names_a_hero() {
    let (mut world, mut rx) = nest_world((181_323, 114_850, -7_623), (180_000, 114_850, -7_700));
    world.player_mut(AP_PLAYER).is_hero = true;
    drain(&mut rx);

    antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, 5);

    assert_eq!(
        pos(&world, ANTHARAS_OID),
        (181_323, 114_850),
        "not placed at the end point"
    );
    assert_eq!(
        walking_to(&world, ANTHARAS_OID),
        Some((179_011, 114_871)),
        "but on his way there"
    );
    assert!(says(&drain(&mut rx), 1_000_520), "the hero is named");
}

/// The death camera is centred on Antharas, not on object 0.
#[test]
fn the_death_camera_follows_antharas() {
    let (mut world, mut rx) = nest_world((179_011, 114_871, -7_704), (179_100, 114_871, -7_704));
    drain(&mut rx);

    antharas::on_antharas_killed(&mut world, ANTHARAS_OID);

    let camera = network::server_packets::special_camera(
        ANTHARAS_OID,
        1200,
        20,
        -10,
        0,
        10000,
        13000,
        0,
        0,
        0,
        0,
        0,
    );
    assert!(drain(&mut rx).contains(&camera));
}

/// The constructor's restore: a WAITING Antharas rests at the idle point and
/// the entry clock runs again; a fresh respawn shakes every online player.
#[test]
fn a_restart_while_waiting_rearms_the_clock() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 1); // WAITING
    grand_boss::resolve_at_boot(&mut world);
    let oid = *world.npcs_with_id(ANTHARAS).first().expect("restored");
    assert_eq!(at(&world, oid), (185_708, 114_298, -8_221));
    let wait = u64::try_from(world.cfg.grand_boss.antharas_wait_minutes.max(1)).unwrap() * 600;
    advance_ticks(&mut world, wait + 1);
    assert_eq!(
        boss_status(&world),
        Some(2),
        "the window ran out and the fight began"
    );
}

#[test]
fn a_respawned_antharas_shakes_the_world() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 3); // DEAD
    let mut rx = ingame_caster(&mut world, 1, AP_PLAYER, 0, 0);
    drain(&mut rx);
    grand_boss::handle_grand_boss_respawn(&mut world, ANTHARAS);
    let quake = network::server_packets::earthquake(185_708, 114_298, -8_221, 20, 10);
    assert!(drain(&mut rx).contains(&quake), "far away, still felt");
}

/// A recent hit keeps Antharas fighting and re-arms the beat.
#[test]
fn a_recently_hit_antharas_keeps_fighting() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 2);
    place_antharas(&mut world, (0, 0, 0));
    world.tick = 10_000;
    world.objects.add_components(
        &ANTHARAS_OID,
        BossCombat {
            last_attack_tick: world.tick,
            ..Default::default()
        },
    );
    let before = world.scheduler.len();

    antharas::handle_check_attack(&mut world, ANTHARAS_OID);

    assert_eq!(boss_status(&world), Some(2), "still IN_FIGHT");
    assert!(world.scheduler.len() > before, "the beat re-armed");
}

/// A strider-mounted attacker is hindered (skill 4258) — the `onAttack` leg
/// that was missing.
#[test]
fn a_strider_rider_is_hindered_by_antharas() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 2);
    place_antharas(&mut world, (0, 0, 0));
    set_mp_pool(&mut world, ANTHARAS_OID, 100_000.0, 100_000);
    world.objects.add_components(
        &ANTHARAS_OID,
        BossCombat {
            last_attack_tick: 0,
            ..Default::default()
        },
    );
    let _rx = ingame_player(&mut world, 3, AP_PLAYER, 20, 0, 0);
    world.player_mut(AP_PLAYER).mount_type = 1; // STRIDER
    stub_skill(&mut world, 4258, 1);

    antharas::on_antharas_damage(&mut world, ANTHARAS_OID, AP_PLAYER, 100, true);

    assert_eq!(
        casting_skill(&world, ANTHARAS_OID),
        Some(4258),
        "the rider was hindered"
    );
}

// ---------------------------------------------------------------------------
// Round 6: the sandstorm, the bombers and the smaller `manageSkills` legs
// ---------------------------------------------------------------------------

use crate::game_loop::npc::bosses::antharas::{
    BOMBER, SANDSTORM_IDLE, SANDSTORM_RAISED, SANDSTORM_WALKING, Sandstorm,
};
use data::model::components::combat::CoreAiDisabled;

/// `ANTHARAS_FEAR_MOVE_*`.
const FEAR_POINT: (i32, i32, i32) = (177_648, 114_816, -7_735);

fn storm(world: &World) -> Sandstorm {
    world
        .objects
        .get_component::<Sandstorm>(&ANTHARAS_OID)
        .copied()
        .unwrap_or_default()
}

fn pending(world: &World, task: &ScheduledTask) -> bool {
    world.scheduler.pending_tasks_for_test().contains(task)
}

/// `onSpellFinished` through the real hook: every spell has him choose again a
/// second later, and a Terror also starts the sandstorm 7 s after.
#[test]
fn a_finished_terror_arms_the_sandstorm_and_every_spell_the_next_choice() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 2);
    place_antharas(&mut world, (0, 0, 0));
    let manage = ScheduledTask::AntharasManageSkill {
        antharas_oid: ANTHARAS_OID,
    };
    let fear = ScheduledTask::AntharasUsedFear {
        antharas_oid: ANTHARAS_OID,
    };

    crate::game_loop::quests::notify_spell_finished(&mut world, ANTHARAS_OID, ANTHARAS, 4112, 0);
    assert!(pending(&world, &manage), "the next choice in 1 s");
    assert!(
        !pending(&world, &fear),
        "an ordinary attack starts no storm"
    );

    crate::game_loop::quests::notify_spell_finished(&mut world, ANTHARAS_OID, ANTHARAS, 5092, 0);
    let at = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .find(|(_, t)| *t == fear)
        .map(|(tick, _)| tick);
    assert_eq!(at, Some(world.tick + 70), "the short Terror: storm in 7 s");
}

/// `TID_USED_FEAR`: he lets go of the fight and walks for the middle of the
/// nest; the arrival check and the five-minute cooldown are armed.
#[test]
fn the_sandstorm_walk_takes_his_ai_away() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 2);
    place_antharas(&mut world, (179_011, 114_871, -7_704));

    antharas::handle_used_fear(&mut world, ANTHARAS_OID);

    assert_eq!(storm(&world).state, SANDSTORM_WALKING);
    assert!(world.objects.has_component::<CoreAiDisabled>(&ANTHARAS_OID));
    assert_eq!(
        walking_to(&world, ANTHARAS_OID),
        Some((FEAR_POINT.0, FEAR_POINT.1))
    );
    assert!(pending(
        &world,
        &ScheduledTask::AntharasFearMoveTimeover {
            antharas_oid: ANTHARAS_OID
        }
    ));
    assert!(pending(
        &world,
        &ScheduledTask::AntharasFearCooltime {
            antharas_oid: ANTHARAS_OID
        }
    ));
}

/// A storm under way, or one on cooldown, starts no second walk; the cooldown
/// running out opens the way again.
#[test]
fn one_sandstorm_per_cooldown() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 2);
    place_antharas(&mut world, (0, 0, 0));
    world.objects.add_components(
        &ANTHARAS_OID,
        Sandstorm {
            state: SANDSTORM_RAISED,
            move_retries: 0,
        },
    );

    antharas::handle_used_fear(&mut world, ANTHARAS_OID);
    assert_eq!(storm(&world).state, SANDSTORM_RAISED, "no second walk");
    assert!(!world.objects.has_component::<CoreAiDisabled>(&ANTHARAS_OID));

    antharas::handle_fear_cooltime(&mut world, ANTHARAS_OID);
    assert_eq!(storm(&world).state, SANDSTORM_IDLE);
    antharas::handle_used_fear(&mut world, ANTHARAS_OID);
    assert_eq!(
        storm(&world).state,
        SANDSTORM_WALKING,
        "the next one may start"
    );
}

/// Arrived exactly on the point: he takes his AI back and every invisible
/// point sends six bombers — spawned 50-100 off it on each axis, gone in 15 s.
#[test]
fn arriving_raises_the_storm_and_its_bombers() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 2);
    register_npc_hp(&mut world, BOMBER, "Monster", 99, 1_353.0);
    world.data.npc_data.insert_for_test({
        let mut t = data::npc_data::default_template(29077);
        for i in 1..=6 {
            t.ai_params
                .insert(format!("suicide{i}_x"), (177_000 + i * 100).to_string());
            t.ai_params
                .insert(format!("suicide{i}_y"), "111400".to_string());
        }
        t
    });
    place_antharas(&mut world, FEAR_POINT);
    world.objects.add_components(
        &ANTHARAS_OID,
        (
            Sandstorm {
                state: SANDSTORM_WALKING,
                move_retries: 2,
            },
            CoreAiDisabled,
        ),
    );

    antharas::handle_fear_move_timeover(&mut world, ANTHARAS_OID);

    assert_eq!(
        storm(&world),
        Sandstorm {
            state: SANDSTORM_RAISED,
            move_retries: 0
        }
    );
    assert!(!world.objects.has_component::<CoreAiDisabled>(&ANTHARAS_OID));
    let bombers = npc_oids_where(&mut world, |n| n.npc_id == BOMBER);
    assert_eq!(bombers.len(), 6, "six from the one point the dist test has");
    for b in &bombers {
        let p = *world.position(*b);
        let (dx, dy) = ((p.x - 177_229).abs(), (p.y - 113_298).abs());
        assert!(
            (50..=100).contains(&dx) && (50..=100).contains(&dy),
            "spawned off the point: {p:?}"
        );
        assert!(pending(&world, &ScheduledTask::DespawnNpc { npc_oid: *b }));
    }
}

/// Not there yet: the walk is re-issued three times past the first check,
/// then he is put on the point, and the next check raises the storm.
#[test]
fn a_walk_that_does_not_arrive_is_retried_then_forced() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 2);
    place_antharas(&mut world, (179_011, 114_871, -7_704));
    world.objects.add_components(
        &ANTHARAS_OID,
        Sandstorm {
            state: SANDSTORM_WALKING,
            move_retries: 0,
        },
    );
    for retries in 1..=4 {
        antharas::handle_fear_move_timeover(&mut world, ANTHARAS_OID);
        assert_eq!(storm(&world).move_retries, retries);
        // Keep him where he is, as if the walk were blocked.
        world.objects.remove_component::<Movement>(&ANTHARAS_OID);
        set_position(&mut world, ANTHARAS_OID, (179_011, 114_871, -7_704));
    }
    antharas::handle_fear_move_timeover(&mut world, ANTHARAS_OID);
    assert_eq!(
        at(&world, ANTHARAS_OID),
        (FEAR_POINT.0, FEAR_POINT.1, FEAR_POINT.2 + 5),
        "put on the point (teleToLocation's z + 5)"
    );
    assert_eq!(storm(&world).state, SANDSTORM_WALKING);

    antharas::handle_fear_move_timeover(&mut world, ANTHARAS_OID);
    assert_eq!(storm(&world).state, SANDSTORM_RAISED);
}

fn bomber_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>, i32) {
    let (mut world, db, l) = antharas_world();
    register_npc_hp(&mut world, BOMBER, "Monster", 99, 1_353.0);
    stub_skill(&mut world, 5042, 1);
    let bomber = NPC_OID + 150;
    add_test_npc(&mut world, bomber, BOMBER, "Monster", 99, 0, 0, 0);
    (world, db, l, bomber)
}

/// A bomber casts the Dispel Bomb and dies, through the real hooks, when it
/// reaches its point (`onMoveFinished`) and when a player steps into its range
/// (`onAggroRangeEnter`).
#[test]
fn a_bomber_blows_up_on_arrival_and_on_whoever_comes_near() {
    use crate::game_loop::quests;
    for (label, player_x) in [("arrival", 300), ("a player near", 50)] {
        let (mut world, _db, _l, bomber) = bomber_world();
        let mut rx = ingame_caster(&mut world, 1, AP_PLAYER, player_x, 0);
        drain(&mut rx);

        if label == "arrival" {
            quests::dispatch::notify_move_finished(&mut world, bomber, BOMBER);
        } else {
            quests::notify_aggro_range_enter(&mut world, bomber, BOMBER, AP_PLAYER);
        }

        assert_eq!(drain_count(&mut rx, 0x48), 1, "{label}: the Dispel Bomb");
        assert!(is_dead(&world, bomber), "{label}: it died");
    }
}

/// `onAttack(BOMBER)`: only a blow from closer than 230 sets it off.
#[test]
fn a_close_blow_sets_a_bomber_off_and_a_far_one_does_not() {
    let (mut world, _db, _l, bomber) = bomber_world();
    let _rx = ingame_caster(&mut world, 1, AP_PLAYER, 600, 0);

    crate::game_loop::quests::notify_attack(
        &mut world, AP_PLAYER, bomber, BOMBER, None, false, 10.0,
    );
    assert!(!is_dead(&world, bomber), "600 away");

    set_position(&mut world, AP_PLAYER, (200, 0, 0));
    crate::game_loop::quests::notify_attack(
        &mut world, AP_PLAYER, bomber, BOMBER, None, false, 10.0,
    );
    assert!(is_dead(&world, bomber), "200 away");
}

/// `SPAWN_ANTHARAS` takes his AI away for the cinematic; `START_MOVE` gives it
/// back.
#[test]
fn the_cinematic_holds_his_ai_until_he_moves() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 1); // WAITING
    place_antharas(&mut world, (0, 0, 0));

    antharas::handle_spawn_timer(&mut world);
    assert!(world.objects.has_component::<CoreAiDisabled>(&ANTHARAS_OID));

    antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, 5);
    assert!(!world.objects.has_component::<CoreAiDisabled>(&ANTHARAS_OID));
}

/// `manageSkills` returns at once while his AI is off or he is out of combat
/// (`isCoreAIDisabled() || !isInCombat()`), and acts otherwise.
#[test]
fn manage_skills_waits_for_his_ai_and_for_combat() {
    let (mut world, _db, _l) = skill_world((5000, 5000));
    set_mp_pool(&mut world, ANTHARAS_OID, 100_000.0, 100_000);
    stub_skill(&mut world, ANTH_NORM_ATTACK, 1);
    world.force_roll(0);
    boss_threat::refresh_threat(&mut world, ANTHARAS_OID, ATTACKER, 9_000, 9_000);

    // Out of combat: nothing.
    antharas::manage_and_cast(&mut world, ANTHARAS_OID);
    assert_eq!(casting_skill(&world, ANTHARAS_OID), None, "out of combat");

    // In combat but his AI off: nothing.
    add_hate(&mut world, ANTHARAS_OID, ATTACKER, 1.0, 0.0);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, ANTHARAS_OID);
    world.objects.add_components(&ANTHARAS_OID, CoreAiDisabled);
    antharas::manage_and_cast(&mut world, ANTHARAS_OID);
    assert_eq!(casting_skill(&world, ANTHARAS_OID), None, "AI off");

    // Both: no rotation decay, then every ladder roll misses -> the ordinary
    // attack.
    world
        .objects
        .remove_component::<CoreAiDisabled>(&ANTHARAS_OID);
    world.force_rolls([99; 13]);
    antharas::manage_and_cast(&mut world, ANTHARAS_OID);
    assert_eq!(casting_skill(&world, ANTHARAS_OID), Some(ANTH_NORM_ATTACK));
}

/// Antharas breaks threat ties his own way: the secondary slot wins a tie with
/// the primary, and the tertiary has to beat the pick outright.
#[test]
fn antharas_breaks_threat_ties_toward_the_secondary() {
    let (mut world, _db, _l) = antharas_world();
    place_antharas(&mut world, (0, 0, 0));
    for (oid, x) in [(301, 100), (302, 200), (303, 300)] {
        add_test_npc(&mut world, oid, BEHEMOTH, "Monster", 80, x, 0, 0);
    }
    world.objects.add_components(
        &ANTHARAS_OID,
        boss_threat::BossThreat {
            slots: [(301, 5_000), (302, 5_000), (303, 5_000)],
        },
    );
    world.force_roll(99); // no decay
    let top = boss_threat::take_top_threat_by(&mut world, ANTHARAS_OID, antharas::top_threat_slot);
    assert_eq!(top, Some(302), "Baium's first-maximum rule would take 301");
}

/// `CHECK_ATTACK`: each slot above 10 loses `getRandom(10)`, a slot at 10 or
/// below is left alone.
#[test]
fn check_attack_wears_the_threat_down() {
    let (mut world, _db, _l) = antharas_world();
    insert_antharas(&mut world, 2);
    place_antharas(&mut world, (0, 0, 0));
    world.tick = 1_000;
    world.objects.add_components(
        &ANTHARAS_OID,
        (
            BossCombat {
                last_attack_tick: world.tick,
                ..Default::default()
            },
            boss_threat::BossThreat {
                slots: [(301, 5_000), (302, 8), (303, 3_000)],
            },
        ),
    );
    world.force_rolls([7, 4]);

    antharas::handle_check_attack(&mut world, ANTHARAS_OID);

    let t = world.comp::<boss_threat::BossThreat>(ANTHARAS_OID).slots;
    assert_eq!(t, [(301, 4_993), (302, 8), (303, 2_996)]);
}
