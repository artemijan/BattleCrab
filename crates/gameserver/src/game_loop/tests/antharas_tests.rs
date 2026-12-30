//! Antharas — the escalating, capped minion waves.

use super::*;
use crate::game_loop::helpers::in_zone;

use crate::game_loop::npc::bosses::antharas::{ANTHARAS, AntharasMinions};

const ANTHARAS_OID: i32 = NPC_OID + 120;
const BEHEMOTH: i32 = 29069;
const TERASQUE: i32 = 29190;

fn antharas_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    for (id, kind) in [
        (ANTHARAS, "GrandBoss"),
        (BEHEMOTH, "Monster"),
        (TERASQUE, "Monster"),
    ] {
        register_npc_hp(&mut world, id, kind, 85, 10_000.0);
    }
    (world, db, l)
}

fn spawned(world: &mut World) -> usize {
    npc_oids_where(world, |n| n.npc_id == BEHEMOTH || n.npc_id == TERASQUE).len()
}

fn state(world: &World) -> AntharasMinions {
    *world
        .objects
        .get_component::<AntharasMinions>(&ANTHARAS_OID)
        .unwrap()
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
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    crate::game_loop::npc::bosses::antharas::begin_waves(&mut world, ANTHARAS_OID);
    assert_eq!(state(&world).multiplier, 0);

    world.force_roll(50); // > 10: the multiplier grows
    crate::game_loop::npc::bosses::antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(spawned(&mut world), 2, "one Behemoth and one Tarask");
    assert_eq!(state(&world).multiplier, 1);

    world.force_roll(50);
    crate::game_loop::npc::bosses::antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(spawned(&mut world), 4, "again one pair");
    assert_eq!(
        state(&world).multiplier,
        2,
        "and the next wave will be bigger"
    );
}

/// **Waves grow to a cap of 4** (eight adds), not without bound.
#[test]
fn the_multiplier_stops_at_four() {
    let (mut world, _db, _l) = antharas_world();
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    set_state(&mut world, 0, 4);

    world.force_roll(50); // would grow, if it could
    crate::game_loop::npc::bosses::antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(state(&world).multiplier, 4, "capped");
    assert_eq!(spawned(&mut world), 8, "four pairs is the largest wave");
}

/// A low roll leaves the multiplier alone — growth is ~89% per wave, not
/// guaranteed.
#[test]
fn a_low_roll_does_not_grow_the_wave() {
    let (mut world, _db, _l) = antharas_world();
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    set_state(&mut world, 0, 1);

    world.force_roll(5); // not > 10
    crate::game_loop::npc::bosses::antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(state(&world).multiplier, 1, "still one pair next time");
}

/// **Near the cap, a full wave gives way to a single pair** — the ladder's
/// second step, which keeps the population from overshooting 100.
#[test]
fn a_full_wave_gives_way_to_a_pair_near_the_cap() {
    let (mut world, _db, _l) = antharas_world();
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    // multiplier 4 would want 8, but 100 - 8 = 92 and we are past it.
    set_state(&mut world, 95, 4);

    world.force_roll(5);
    crate::game_loop::npc::bosses::antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(spawned(&mut world), 2, "one pair, not eight");
    assert_eq!(state(&world).count, 97);
}

/// **At 98 the last slot is filled by a single, randomly chosen dragon** —
/// the ladder's third step. Collapsing the ladder to "a pair if there's room
/// for two" would stall the lair at 98 and lose this.
#[test]
fn the_last_slot_takes_one_random_dragon() {
    let (mut world, _db, _l) = antharas_world();
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    set_state(&mut world, 98, 1);

    world.force_roll(0); // picks Behemoth
    world.force_roll(5);
    crate::game_loop::npc::bosses::antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(spawned(&mut world), 1, "exactly one more");
    assert_eq!(state(&world).count, 99, "filling the lair to 99");
}

/// At the cap, a wave adds nothing — but still rearms, so the fight recovers
/// as adds are killed.
#[test]
fn a_full_lair_spawns_nothing_but_keeps_ticking() {
    let (mut world, _db, _l) = antharas_world();
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    set_state(&mut world, 99, 1);

    let before = world.scheduler.len();
    world.force_roll(5);
    crate::game_loop::npc::bosses::antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(spawned(&mut world), 0, "the lair is full");
    assert_eq!(
        world.scheduler.len(),
        before + 1,
        "and the next wave is still armed"
    );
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
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);

    let before = world.scheduler.len();
    crate::game_loop::npc::bosses::antharas::begin_cinematic(&mut world, ANTHARAS_OID);
    assert_eq!(
        world.scheduler.len() - before,
        1,
        "one beat armed, not five"
    );
}

/// Each beat sends its camera shot and arms the next.
#[test]
fn each_beat_sends_a_shot_and_arms_the_next() {
    let (mut world, _db, _l) = antharas_world();
    let mut rx = ingame_caster(&mut world, 1, 9960, 0, 0);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    while rx.try_recv().is_ok() {}

    let before = world.scheduler.len();
    crate::game_loop::npc::bosses::antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, 0);
    assert_eq!(drain_count(&mut rx, 0xD6), 1, "one camera shot");
    assert_eq!(world.scheduler.len(), before + 1, "and the next beat armed");
}

/// **Beat 3 forks**: it roars *and* schedules a second social action 5.2 s
/// later, independent of the camera chain — the only beat that arms two
/// timers, which a uniform "each beat arms one" port would lose.
#[test]
fn the_third_beat_forks_a_second_social() {
    let (mut world, _db, _l) = antharas_world();
    let mut rx = ingame_caster(&mut world, 1, 9960, 0, 0);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    while rx.try_recv().is_ok() {}

    let before = world.scheduler.len();
    crate::game_loop::npc::bosses::antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, 2);
    assert_eq!(
        world.scheduler.len(),
        before + 2,
        "the next beat *and* the forked social"
    );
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
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    crate::game_loop::npc::bosses::antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, 2);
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
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);

    // One past the last camera beat is `START_MOVE`.
    crate::game_loop::npc::bosses::antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, 5);
    assert!(
        world
            .objects
            .get_component::<AntharasMinions>(&ANTHARAS_OID)
            .is_some(),
        "the wave state exists, so the waves are running"
    );
}

/// Spawning Antharas runs the cinematic rather than going straight to waves —
/// the ordering that keeps an un-engaged boss quiet.
#[test]
fn spawning_starts_the_cinematic_not_the_waves() {
    let (mut world, _db, _l) = antharas_world();
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    crate::game_loop::npc::bosses::antharas::begin_cinematic(&mut world, ANTHARAS_OID);

    assert!(
        world
            .objects
            .get_component::<AntharasMinions>(&ANTHARAS_OID)
            .is_none(),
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
    world.grand_bosses.insert(
        ANTHARAS,
        model::grand_boss::GrandBoss {
            boss_id: ANTHARAS,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: 0, // ALIVE — entry open
        },
    );
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = PORTAL_STONE;
    t.name = "Portal Stone".into();
    t.is_stackable = true;
    world.data.item_data.insert_for_test(t);
    (world, db, l)
}

fn give_stone(world: &mut World, oid: i32) {
    let World { data, objects, .. } = world;
    objects
        .get_component_mut::<Inventory>(&oid)
        .unwrap()
        .add_item(&data.item_data, 7_900_000 + oid, PORTAL_STONE, 1);
}

/// A solo player with a Portal Stone gets in.
#[test]
fn a_solo_player_with_a_stone_is_admitted() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    give_stone(&mut world, LEADER);

    assert_eq!(
        crate::game_loop::npc::bosses::antharas::try_enter(&mut world, LEADER, LEADER),
        EntryVerdict::Admitted(vec![LEADER])
    );
}

/// Without the stone, nobody enters.
#[test]
fn no_stone_no_entry() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);

    assert_eq!(
        crate::game_loop::npc::bosses::antharas::try_enter(&mut world, LEADER, LEADER),
        EntryVerdict::NoStone
    );
}

/// A dead or already-fighting Antharas refuses everyone, stone or not — and
/// **before** the stone is even checked, so the player is told the real reason.
#[test]
fn the_boss_state_is_checked_before_the_ticket() {
    for (status, expected) in [
        (3, EntryVerdict::BossDead),
        (2, EntryVerdict::AlreadyFighting),
    ] {
        let (mut world, _db, _l) = gate_world();
        let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
        // No stone: if the ladder were reordered this would report NoStone.
        world.grand_bosses.get_mut(&ANTHARAS).unwrap().status = status;

        assert_eq!(
            crate::game_loop::npc::bosses::antharas::try_enter(&mut world, LEADER, LEADER),
            expected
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
        crate::game_loop::npc::bosses::antharas::try_enter(&mut world, MEMBER, MEMBER),
        EntryVerdict::NotLeader
    );
}

/// The leader brings the party — but **only members gathered at the Heart**.
#[test]
fn the_leader_brings_only_nearby_members() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    let _rx2 = ingame_caster(&mut world, 2, MEMBER, 20, 0);
    let straggler = MEMBER + 1;
    let _rx3 = ingame_caster(&mut world, 3, straggler, 0, 0);
    world
        .objects
        .get_component_mut::<Position>(&straggler)
        .unwrap()
        .x = 500_000;
    make_party(
        &mut world,
        &[LEADER, MEMBER, straggler],
        LootRule::FindersKeepers,
    );
    give_stone(&mut world, LEADER);

    match crate::game_loop::npc::bosses::antharas::try_enter(&mut world, LEADER, LEADER) {
        EntryVerdict::Admitted(v) => {
            assert!(
                v.contains(&LEADER) && v.contains(&MEMBER),
                "the gathered two came"
            );
            assert!(!v.contains(&straggler), "the one who wandered off did not");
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
        crate::game_loop::npc::bosses::antharas::try_enter_with_occupancy(
            &mut world, LEADER, LEADER, 199
        ),
        EntryVerdict::LairFull,
        "refused outright rather than admitting only the leader"
    );
    // Room for both, and they get in.
    assert!(matches!(
        crate::game_loop::npc::bosses::antharas::try_enter_with_occupancy(
            &mut world, LEADER, LEADER, 198
        ),
        EntryVerdict::Admitted(_)
    ));
}

/// In a command channel the **channel** leader brings the whole channel, and
/// a party leader inside it is not a leader here (`isInCC ?
/// cc.getMembers() : party.getMembers()`).
#[test]
fn a_command_channel_enters_under_its_leader() {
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
    use crate::game_loop::party::command_channel as cc;
    let cc_id = cc::create_channel(&mut world, LEADER, first);
    cc::add_party_to_channel(&mut world, cc_id, second);
    give_stone(&mut world, LEADER);
    give_stone(&mut world, other_leader);

    assert_eq!(
        crate::game_loop::npc::bosses::antharas::try_enter(&mut world, other_leader, other_leader),
        EntryVerdict::NotLeader,
        "a party leader inside a channel does not lead it"
    );
    match crate::game_loop::npc::bosses::antharas::try_enter(&mut world, LEADER, LEADER) {
        EntryVerdict::Admitted(mut v) => {
            v.sort_unstable();
            assert_eq!(v, vec![LEADER, MEMBER, other_leader, other_member]);
        }
        other => panic!("expected admission, got {other:?}"),
    }
}

/// A full lair refuses before anything else is considered: the player has no
/// stone either, which is what he hears of while there is room.
#[test]
fn a_full_lair_refuses_immediately() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);

    for (inside, verdict) in [(199, EntryVerdict::NoStone), (200, EntryVerdict::LairFull)] {
        assert_eq!(
            crate::game_loop::npc::bosses::antharas::try_enter_with_occupancy(
                &mut world, LEADER, LEADER, inside
            ),
            verdict,
            "{inside} inside"
        );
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
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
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
    let v = world
        .objects
        .get_component_mut::<Vitals>(&ANTHARAS_OID)
        .unwrap();
    v.cur_hp = v.max_hp as f64 * fraction;
}

/// Force a run of rolls, then choose.
fn choose(world: &mut World, rolls: &[i32]) -> Option<Choice> {
    for r in rolls {
        world.force_roll(*r);
    }
    crate::game_loop::npc::bosses::antharas::choose_skill(world, ANTHARAS_OID, ATTACKER)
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
    world
        .objects
        .get_component_mut::<Position>(&ANTHARAS_OID)
        .unwrap()
        .heading = 0; // facing east
    let c = choose(&mut world, &[0]).unwrap();
    assert_eq!(
        c.skill_id, ANTH_TAIL,
        "west of him: the tail lands even facing away"
    );

    // Same distance, due east — the mirror position, and no tail.
    let (mut world, _db, _l) = skill_world((800, 0));
    world
        .objects
        .get_component_mut::<Position>(&ANTHARAS_OID)
        .unwrap()
        .heading = 32_768; // facing west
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
#[test]
fn the_breath_attack_opens_the_final_band() {
    let (mut world, _db, _l) = skill_world((5000, 5000)); // far away, out of every arc
    wound_to(&mut world, 0.1);
    assert_eq!(choose(&mut world, &[0]).unwrap().skill_id, ANTH_MOUTH);

    // At 26% the same roll gets nothing of the sort.
    let (mut world, _db, _l) = skill_world((5000, 5000));
    wound_to(&mut world, 0.26);
    assert_ne!(choose(&mut world, &[0]).unwrap().skill_id, ANTH_MOUTH);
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

/// **The end of the chain: a hit actually makes him cast.**
///
/// `manage_skills` and its Baium twin choose a skill; nothing called either
/// until this slice, so both bosses decided into the void and only ever swung.
/// This test goes through the real damage hook and asserts a `MagicSkillUse`
/// leaves the server — it fails against the previous commit.
#[test]
fn a_hit_makes_antharas_cast() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world); // the damage hook only runs mid-fight
    let mut rx = ingame_caster(&mut world, 1, ATTACKER, -800, 0);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&ANTHARAS_OID)
            .unwrap();
        v.max_mp = 10_000;
        v.cur_mp = 10_000.0;
    }
    world.data.skill_data.insert_for_test(Skill {
        id: ANTH_TAIL,
        level: 1,
        ..Default::default()
    });
    // In combat: the hit's own `addDamageHate` and stance already ran.
    add_hate(&mut world, ANTHARAS_OID, ATTACKER, 1.0, 0.0);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, ANTHARAS_OID);
    while rx.try_recv().is_ok() {}

    // No jitter, then the tail's opening roll.
    world.force_roll(0);
    world.force_roll(0);
    world.force_roll(0);
    crate::game_loop::npc::bosses::antharas::on_antharas_damage(
        &mut world,
        ANTHARAS_OID,
        ATTACKER,
        500,
        true,
    );

    let casts = drain_count(&mut rx, 0x48); // MagicSkillUse
    assert_eq!(casts, 1, "the damage hook chose a skill and cast it");
}

/// He does not start a second cast while one is running — Java's
/// `if (npc.isCastingNow()) return`, which is what makes calling `manageSkills`
/// on *every* hit safe.
#[test]
fn a_second_hit_mid_cast_starts_nothing() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world); // the damage hook only runs mid-fight
    let mut rx = ingame_caster(&mut world, 1, ATTACKER, -800, 0);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&ANTHARAS_OID)
            .unwrap();
        v.max_mp = 10_000;
        v.cur_mp = 10_000.0;
    }
    world.data.skill_data.insert_for_test(Skill {
        id: ANTH_TAIL,
        level: 1,
        hit_time: 5_000,
        ..Default::default()
    });
    add_hate(&mut world, ANTHARAS_OID, ATTACKER, 1.0, 0.0);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, ANTHARAS_OID);
    // No jitter, the threat decay, the tail's opening roll.
    world.force_rolls([0, 0, 0]);
    crate::game_loop::npc::bosses::antharas::on_antharas_damage(
        &mut world,
        ANTHARAS_OID,
        ATTACKER,
        500,
        true,
    );
    assert_eq!(casting_skill(&world, ANTHARAS_OID), Some(ANTH_TAIL));
    drain(&mut rx);

    world.clear_forced_rolls();
    world.force_rolls([0, 0, 0]);
    crate::game_loop::npc::bosses::antharas::on_antharas_damage(
        &mut world,
        ANTHARAS_OID,
        ATTACKER,
        500,
        true,
    );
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

/// The full arc: an admitted player is teleported in, WAITING is set, and the
/// clock is NOT restarted by a second entrant — the boss takes the platform
/// exactly one window after the FIRST entry, crossing regions, flipping
/// IN_FIGHT, sounding the lair and arming the camera chain.
#[test]
fn the_heart_admits_waits_and_spawns_antharas() {
    let (mut world, _db, _l) = gate_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(DIST_GAME).into();
    let mut rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    let mut rx2 = ingame_caster(&mut world, 2, MEMBER, 10, 0);
    give_stone(&mut world, LEADER);
    give_stone(&mut world, MEMBER);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    while rx.try_recv().is_ok() {}
    while rx2.try_recv().is_ok() {}

    assert_eq!(
        crate::game_loop::npc::bosses::antharas::heart_enter(&mut world, LEADER, LEADER),
        None,
        "admitted"
    );
    let pos = world
        .objects
        .get_component::<Position>(&LEADER)
        .copied()
        .unwrap();
    assert!(
        (179700..=180400).contains(&pos.x)
            && (113800..=115900).contains(&pos.y)
            && (pos.z - -7709).abs() < 100,
        "teleported into the nest: {pos:?}"
    );
    assert_eq!(
        crate::game_loop::npc::bosses::grand_boss::status(&world, ANTHARAS),
        Some(1),
        "WAITING"
    );

    // Half the 20-minute window passes; a second player enters. The clock
    // must NOT restart.
    advance_ticks(&mut world, 10 * 60 * 10);
    assert_eq!(
        crate::game_loop::npc::bosses::antharas::heart_enter(&mut world, MEMBER, MEMBER),
        None,
        "second entrant admitted"
    );
    assert_eq!(
        crate::game_loop::npc::bosses::grand_boss::status(&world, ANTHARAS),
        Some(1),
        "still WAITING"
    );

    // The remaining half elapses → SPAWN_ANTHARAS fires off the FIRST clock.
    advance_ticks(&mut world, 10 * 60 * 10 + 5);
    assert_eq!(
        crate::game_loop::npc::bosses::grand_boss::status(&world, ANTHARAS),
        Some(2),
        "IN_FIGHT"
    );
    let boss_pos = world
        .objects
        .get_component::<Position>(&ANTHARAS_OID)
        .copied()
        .unwrap();
    assert_eq!(
        (boss_pos.x, boss_pos.y, boss_pos.z),
        (181323, 114850, -7618),
        "on the platform (teleToLocation's z + 5)"
    );
    // The region index followed the cross-region teleport.
    let new_region = data::model::region::region_of(181323, 114850, -7618);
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
    // The lair heard BS02_A — the entrants stand inside the lair zone, and
    // PlaySound carries the name as UTF-16.
    let mut heard = Vec::new();
    while let Ok(p) = rx.try_recv() {
        heard.push(p);
    }
    let sound: Vec<u8> = "BS02_A"
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    assert!(
        heard
            .iter()
            .any(|p| p.first() == Some(&0x9E) && p.windows(sound.len()).any(|w| w == sound)),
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
        crate::game_loop::npc::bosses::antharas::heart_enter(&mut world, LEADER, LEADER),
        Some("13001-03.html"),
        "no stone"
    );
    world.grand_bosses.get_mut(&ANTHARAS).unwrap().status = 3;
    assert_eq!(
        crate::game_loop::npc::bosses::antharas::heart_enter(&mut world, LEADER, LEADER),
        Some("13001-01.html"),
        "dead boss wins over the missing stone"
    );
}

/// The Teleportation Cubic sends a player to the Giran side.
#[test]
fn the_cubic_teleports_out() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);

    crate::game_loop::npc::bosses::antharas::teleport_out(&mut world, LEADER);
    let pos = world
        .objects
        .get_component::<Position>(&LEADER)
        .copied()
        .unwrap();
    assert!(
        (79800..=80400).contains(&pos.x)
            && (151200..=152300).contains(&pos.y)
            && (pos.z - -3534).abs() < 100,
        "out to Giran: {pos:?}"
    );
}

/// The status-model fix: a killed Antharas stores DEAD as **3** (not the
/// two-state 1, which the four-state ladder reads as WAITING), entry refuses
/// it as BossDead, and the boot branch still recognises 3 as dead — an
/// elapsed window respawns him.
#[test]
fn a_dead_antharas_stores_three_and_still_respawns() {
    let (mut world, _db, _l) = gate_world();
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    give_stone(&mut world, LEADER);

    crate::game_loop::npc::bosses::grand_boss::on_grand_boss_killed(&mut world, ANTHARAS);
    assert_eq!(
        crate::game_loop::npc::bosses::grand_boss::status(&world, ANTHARAS),
        Some(3),
        "four-state DEAD"
    );
    assert_eq!(
        crate::game_loop::npc::bosses::antharas::try_enter(&mut world, LEADER, LEADER),
        EntryVerdict::BossDead,
        "a dead boss refuses entry even with the stone"
    );

    // The window elapsed while the server was down: boot must respawn him.
    world.grand_bosses.get_mut(&ANTHARAS).unwrap().respawn_time = 1;
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);
    assert_eq!(
        crate::game_loop::npc::bosses::grand_boss::status(&world, ANTHARAS),
        Some(0),
        "back to DORMANT"
    );

    // The simple bosses keep the two-state pair.
    world.grand_bosses.insert(
        crate::game_loop::npc::bosses::core_boss::CORE,
        model::grand_boss::GrandBoss {
            boss_id: crate::game_loop::npc::bosses::core_boss::CORE,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: 0,
        },
    );
    crate::game_loop::npc::bosses::grand_boss::on_grand_boss_killed(
        &mut world,
        crate::game_loop::npc::bosses::core_boss::CORE,
    );
    assert_eq!(
        crate::game_loop::npc::bosses::grand_boss::status(
            &world,
            crate::game_loop::npc::bosses::core_boss::CORE
        ),
        Some(1),
        "Core's DEAD stays 1"
    );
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
    world.data.npc_data.insert_for_test({
        let mut t = data::npc_data::default_template(13001);
        t.type_name = "Folk".into();
        t
    });
    add_test_npc(&mut world, heart_oid, 13001, "Folk", 80, 20, 0, 0);
    world
        .objects
        .add_components(&LEADER, LastFolkNpc(heart_oid));

    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script Antharas ENTER"));

    let pos = world
        .objects
        .get_component::<Position>(&LEADER)
        .copied()
        .unwrap();
    assert!(
        (179700..=180400).contains(&pos.x),
        "the bypass admitted and teleported through the real router: {pos:?}"
    );
    assert_eq!(
        crate::game_loop::npc::bosses::grand_boss::status(&world, ANTHARAS),
        Some(1),
        "WAITING set"
    );

    // And the cubic's bypass sends them back out — the cubic stands inside
    // the nest beside the teleported player (the Heart is 180k units away
    // now, and the bypass distance guard would rightly refuse it).
    let cube_oid = NPC_OID + 131;
    world.data.npc_data.insert_for_test({
        let mut t = data::npc_data::default_template(31859);
        t.type_name = "Folk".into();
        t
    });
    add_test_npc(
        &mut world,
        cube_oid,
        31859,
        "Folk",
        80,
        pos.x + 20,
        pos.y,
        pos.z,
    );
    world.objects.add_components(&LEADER, LastFolkNpc(cube_oid));
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script Antharas EXIT"));
    let pos = world
        .objects
        .get_component::<Position>(&LEADER)
        .copied()
        .unwrap();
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
const LAIR_POINT: (i32, i32, i32) = (177615, 114941, -7709);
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
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        ANTHARAS,
        "GrandBoss",
        85,
        LAIR_POINT.0,
        LAIR_POINT.1,
        LAIR_POINT.2,
    );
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

/// The auto-spawned death cube is talkable: `Quest Antharas teleportOut`
/// through the real bypass router sends the player to the Giran-side exit.
#[test]
fn the_death_cube_teleports_out_through_the_router() {
    let (mut world, _db, _l) = gate_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(DIST_GAME).into();
    register_cube(&mut world, CUBE);
    let _rx = ingame_caster(&mut world, 1, KILLER, LAIR_POINT.0, LAIR_POINT.1);
    world
        .objects
        .get_component_mut::<Position>(&KILLER)
        .unwrap()
        .z = LAIR_POINT.2; // beside the cube, deep underground
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        ANTHARAS,
        "GrandBoss",
        85,
        LAIR_POINT.0,
        LAIR_POINT.1,
        LAIR_POINT.2,
    );

    crate::game_loop::npc::death::npc_do_die(&mut world, ANTHARAS_OID, KILLER);
    let cube_oid = cube_in_lair(&world).expect("cube spawned on death");

    // The killer stands beside the cube; the named bypass reaches teleportOut.
    world.objects.add_components(&KILLER, LastFolkNpc(cube_oid));
    handle_request_bypass_to_server(&mut world, 1, &bypass_body("Script Antharas EXIT"));

    let pos = world
        .objects
        .get_component::<Position>(&KILLER)
        .copied()
        .unwrap();
    assert!(
        (79800..=80400).contains(&pos.x) && (151200..=152300).contains(&pos.y),
        "the death cube teleported the player out: {pos:?}"
    );
}

/// The scheduled `CLEAR_ZONE` task, fired through the loop dispatch, ousts a
/// lingering player to the exit and despawns the cube (and any straggler).
#[test]
fn clear_zone_ousts_players_and_despawns_the_cube_through_the_loop() {
    let (mut world, _db, _l) = gate_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(DIST_GAME).into();
    register_cube(&mut world, CUBE);
    let _rx = ingame_caster(&mut world, 1, KILLER, LAIR_POINT.0, LAIR_POINT.1);
    world
        .objects
        .get_component_mut::<Position>(&KILLER)
        .unwrap()
        .z = LAIR_POINT.2; // the lair sits deep underground
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        ANTHARAS,
        "GrandBoss",
        85,
        LAIR_POINT.0,
        LAIR_POINT.1,
        LAIR_POINT.2,
    );
    crate::game_loop::npc::death::npc_do_die(&mut world, ANTHARAS_OID, KILLER);
    assert!(
        cube_in_lair(&world).is_some(),
        "cube present before the clear"
    );

    // Fire the armed clear immediately through the real dispatch.
    world
        .scheduler
        .schedule(world.tick, ScheduledTask::AntharasClearZone);
    advance_ticks(&mut world, 1);

    let pos = world
        .objects
        .get_component::<Position>(&KILLER)
        .copied()
        .unwrap();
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

fn fighting_antharas(world: &mut World) {
    world.grand_bosses.insert(
        ANTHARAS,
        model::grand_boss::GrandBoss {
            boss_id: ANTHARAS,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: 2, // IN_FIGHT
        },
    );
}

fn casting_skill(world: &World, oid: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Casting>(&oid)
        .map(|c| c.0.skill_id)
}

fn give_mp(world: &mut World, oid: i32) {
    let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
    v.max_mp = 100_000;
    v.cur_mp = 100_000.0;
}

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
        fighting_antharas(&mut world);
        add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
        give_mp(&mut world, ANTHARAS_OID);
        wound_to(&mut world, fraction);
        for id in [4125, 4239, 4240, 4241] {
            stub_skill(&mut world, id, 1);
        }
        let before = world.scheduler.len();

        crate::game_loop::npc::bosses::antharas::handle_set_regen(&mut world, ANTHARAS_OID);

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
    fighting_antharas(&mut world);
    world.grand_bosses.get_mut(&ANTHARAS).unwrap().status = 3; // DEAD
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&ANTHARAS_OID)
        .unwrap()
        .dead = true;
    let before = world.scheduler.len();

    crate::game_loop::npc::bosses::antharas::handle_set_regen(&mut world, ANTHARAS_OID);

    assert_eq!(world.scheduler.len(), before, "no re-arm");
    assert_eq!(casting_skill(&world, ANTHARAS_OID), None, "no cast");
}

/// Java arms `SET_REGEN` in `onSpawn` and never checks the fight's state: a
/// resting Antharas heals too, and the beat is armed by his spawn, not by the
/// cinematic.
#[test]
fn the_regen_beat_runs_from_his_spawn_at_rest() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world);
    world.grand_bosses.get_mut(&ANTHARAS).unwrap().status = 0; // resting
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);
    let oid = *world.npcs_with_id(ANTHARAS).first().expect("spawned");
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .contains(&ScheduledTask::AntharasSetRegen { antharas_oid: oid }),
        "armed by the spawn"
    );
    give_mp(&mut world, oid);
    world.data.skill_data.insert_for_test(Skill {
        id: 4125,
        level: 1,
        ..Default::default()
    });
    crate::game_loop::npc::bosses::antharas::handle_set_regen(&mut world, oid);
    assert_eq!(
        casting_skill(&world, oid),
        Some(4125),
        "healthy band, at rest"
    );
}

/// **Fifteen idle minutes abandon the fight:** Antharas is parked at his resting
/// spot and reverts to the resting (re-enterable) status.
#[test]
fn a_fifteen_minute_idle_resets_antharas() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world);
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        ANTHARAS,
        "GrandBoss",
        85,
        179_011,
        114_871,
        -7_704,
    );
    world.objects.add_components(
        &ANTHARAS_OID,
        BossCombat {
            last_attack_tick: 0,
            ..Default::default()
        },
    );
    world.tick = 9_001; // > 15 min since last_attack 0

    crate::game_loop::npc::bosses::antharas::handle_check_attack(&mut world, ANTHARAS_OID);

    assert_eq!(
        world.grand_bosses.get(&ANTHARAS).unwrap().status,
        0,
        "reverted to ALIVE"
    );
    let p = world
        .objects
        .get_component::<Position>(&ANTHARAS_OID)
        .unwrap();
    assert_eq!(
        (p.x, p.y, p.z),
        (185_708, 114_298, -8_216),
        "parked at his resting spot (teleToLocation's z + 5)"
    );
}

/// `resetFightState` on the idle reset: the wave state and the threat table
/// go, so the wave beat stops and a later fight starts from nothing.
#[test]
fn the_idle_reset_forgets_the_waves_and_the_threat() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    world.objects.add_components(
        &ANTHARAS_OID,
        BossCombat {
            last_attack_tick: 0,
            ..Default::default()
        },
    );
    set_state(&mut world, 40, 3);
    world.force_roll(0);
    crate::game_loop::npc::bosses::boss_threat::refresh_threat(
        &mut world,
        ANTHARAS_OID,
        AP_PLAYER,
        100,
        100,
    );
    world.tick = 9_001;

    crate::game_loop::npc::bosses::antharas::handle_check_attack(&mut world, ANTHARAS_OID);

    assert!(
        world
            .objects
            .get_component::<AntharasMinions>(&ANTHARAS_OID)
            .is_none()
    );
    assert!(
        world
            .objects
            .get_component::<crate::game_loop::npc::bosses::boss_threat::BossThreat>(&ANTHARAS_OID)
            .is_none()
    );
    let before = world.scheduler.len();
    crate::game_loop::npc::bosses::antharas::handle_wave(&mut world, ANTHARAS_OID);
    assert_eq!(spawned(&mut world), 0, "no wave");
    assert_eq!(world.scheduler.len(), before, "and none re-armed");
}

/// A Behemoth killed by someone inside the nest frees a slot in the count.
#[test]
fn a_behemoth_killed_in_the_nest_frees_a_slot() {
    let (mut world, _db, _l) = antharas_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    set_state(&mut world, 10, 2);
    let _rx = ingame_caster(&mut world, 1, AP_PLAYER, 0, 0);

    // Far from the nest: the count stands.
    crate::game_loop::npc::bosses::antharas::on_behemoth_killed(&mut world, AP_PLAYER);
    assert_eq!(state(&world).count, 10);

    let p = world
        .objects
        .get_component_mut::<Position>(&AP_PLAYER)
        .unwrap();
    (p.x, p.y, p.z) = (179_011, 114_871, -7_704);
    crate::game_loop::npc::bosses::antharas::on_behemoth_killed(&mut world, AP_PLAYER);
    assert_eq!(state(&world).count, 9);
}

/// Where an NPC's walk leads, if it is on one.
fn walking_to(world: &World, oid: i32) -> Option<(i32, i32)> {
    let Movement(m) = world.objects.get_component::<Movement>(&oid)?;
    Some((m.dest_x, m.dest_y))
}

/// `START_MOVE` walks Antharas to his fighting point rather than placing him
/// there, and names a hero within 4000 to the nest.
#[test]
fn start_move_walks_and_names_a_hero() {
    let (mut world, _db, _l) = antharas_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        ANTHARAS,
        "GrandBoss",
        85,
        181_323,
        114_850,
        -7_623,
    );
    let mut rx = ingame_caster(&mut world, 1, AP_PLAYER, 180_000, 114_850);
    world
        .objects
        .get_component_mut::<Position>(&AP_PLAYER)
        .unwrap()
        .z = -7_700;
    world
        .objects
        .get_component_mut::<model::Player>(&AP_PLAYER)
        .unwrap()
        .is_hero = true;
    while rx.try_recv().is_ok() {}

    crate::game_loop::npc::bosses::antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, 5);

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
    let hero_line = 1_000_520i32.to_le_bytes();
    assert!(
        drain(&mut rx)
            .iter()
            .any(|pkt| pkt.windows(4).any(|w| w == hero_line)),
        "the hero is named"
    );
}

/// The death camera is centred on Antharas, not on object 0.
#[test]
fn the_death_camera_follows_antharas() {
    let (mut world, _db, _l) = antharas_world();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        ANTHARAS,
        "GrandBoss",
        85,
        179_011,
        114_871,
        -7_704,
    );
    let mut rx = ingame_caster(&mut world, 1, AP_PLAYER, 179_100, 114_871);
    world
        .objects
        .get_component_mut::<Position>(&AP_PLAYER)
        .unwrap()
        .z = -7_704;
    while rx.try_recv().is_ok() {}

    crate::game_loop::npc::bosses::antharas::on_antharas_killed(&mut world, ANTHARAS_OID);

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
    fighting_antharas(&mut world);
    world.grand_bosses.get_mut(&ANTHARAS).unwrap().status = 1; // WAITING
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);
    let oid = *world.npcs_with_id(ANTHARAS).first().expect("restored");
    let p = *world.objects.get_component::<Position>(&oid).unwrap();
    assert_eq!((p.x, p.y, p.z), (185_708, 114_298, -8_221));
    let wait = world.cfg.grand_boss.antharas_wait_minutes.max(1) as u64 * 600;
    advance_ticks(&mut world, wait + 1);
    assert_eq!(
        crate::game_loop::npc::bosses::grand_boss::status(&world, ANTHARAS),
        Some(2),
        "the window ran out and the fight began"
    );
}

#[test]
fn a_respawned_antharas_shakes_the_world() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world);
    world.grand_bosses.get_mut(&ANTHARAS).unwrap().status = 3; // DEAD
    let mut rx = ingame_caster(&mut world, 1, AP_PLAYER, 0, 0);
    while rx.try_recv().is_ok() {}
    crate::game_loop::npc::bosses::grand_boss::handle_grand_boss_respawn(&mut world, ANTHARAS);
    let quake = network::server_packets::earthquake(185_708, 114_298, -8_221, 20, 10);
    assert!(drain(&mut rx).contains(&quake), "far away, still felt");
}

/// A recent hit keeps Antharas fighting and re-arms the beat.
#[test]
fn a_recently_hit_antharas_keeps_fighting() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    world.tick = 10_000;
    world.objects.add_components(
        &ANTHARAS_OID,
        BossCombat {
            last_attack_tick: world.tick,
            ..Default::default()
        },
    );
    let before = world.scheduler.len();

    crate::game_loop::npc::bosses::antharas::handle_check_attack(&mut world, ANTHARAS_OID);

    assert_eq!(
        world.grand_bosses.get(&ANTHARAS).unwrap().status,
        2,
        "still IN_FIGHT"
    );
    assert!(world.scheduler.len() > before, "the beat re-armed");
}

/// A strider-mounted attacker is hindered (skill 4258) — the `onAttack` leg
/// that was missing.
#[test]
fn a_strider_rider_is_hindered_by_antharas() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    give_mp(&mut world, ANTHARAS_OID);
    world.objects.add_components(
        &ANTHARAS_OID,
        BossCombat {
            last_attack_tick: 0,
            ..Default::default()
        },
    );
    let _rx = ingame_player(&mut world, 3, AP_PLAYER, 20, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&AP_PLAYER)
        .unwrap()
        .mount_type = 1; // STRIDER
    world.data.skill_data.insert_for_test(Skill {
        id: 4258,
        level: 1,
        ..Default::default()
    });

    crate::game_loop::npc::bosses::antharas::on_antharas_damage(
        &mut world,
        ANTHARAS_OID,
        AP_PLAYER,
        100,
        true,
    );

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

/// `ANTHARAS_MOUTH_ATTACK = new SkillHolder(4110, 2)`: the Breath Attack goes
/// out at level 2; everything else at level 1.
#[test]
fn the_breath_attack_is_cast_at_level_two() {
    let (mut world, _db, _l) = skill_world((5000, 5000));
    wound_to(&mut world, 0.1);
    let c = choose(&mut world, &[0]).unwrap();
    assert_eq!((c.skill_id, c.level), (ANTH_MOUTH, 2));

    let (mut world, _db, _l) = skill_world((5000, 5000));
    let c = choose(&mut world, &[99; 12]).unwrap();
    assert_eq!((c.skill_id, c.level), (ANTH_NORM_ATTACK, 1));
}

/// `onSpellFinished` through the real hook: every spell has him choose again a
/// second later, and a Terror also starts the sandstorm 7 s after.
#[test]
fn a_finished_terror_arms_the_sandstorm_and_every_spell_the_next_choice() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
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
    fighting_antharas(&mut world);
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        ANTHARAS,
        "GrandBoss",
        85,
        179_011,
        114_871,
        -7_704,
    );

    crate::game_loop::npc::bosses::antharas::handle_used_fear(&mut world, ANTHARAS_OID);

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
    fighting_antharas(&mut world);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    world.objects.add_components(
        &ANTHARAS_OID,
        Sandstorm {
            state: SANDSTORM_RAISED,
            move_retries: 0,
        },
    );

    crate::game_loop::npc::bosses::antharas::handle_used_fear(&mut world, ANTHARAS_OID);
    assert_eq!(storm(&world).state, SANDSTORM_RAISED, "no second walk");
    assert!(!world.objects.has_component::<CoreAiDisabled>(&ANTHARAS_OID));

    crate::game_loop::npc::bosses::antharas::handle_fear_cooltime(&mut world, ANTHARAS_OID);
    assert_eq!(storm(&world).state, SANDSTORM_IDLE);
    crate::game_loop::npc::bosses::antharas::handle_used_fear(&mut world, ANTHARAS_OID);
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
    fighting_antharas(&mut world);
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
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        ANTHARAS,
        "GrandBoss",
        85,
        FEAR_POINT.0,
        FEAR_POINT.1,
        FEAR_POINT.2,
    );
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

    crate::game_loop::npc::bosses::antharas::handle_fear_move_timeover(&mut world, ANTHARAS_OID);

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
        let p = *world.objects.get_component::<Position>(b).unwrap();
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
    fighting_antharas(&mut world);
    add_test_npc(
        &mut world,
        ANTHARAS_OID,
        ANTHARAS,
        "GrandBoss",
        85,
        179_011,
        114_871,
        -7_704,
    );
    world.objects.add_components(
        &ANTHARAS_OID,
        Sandstorm {
            state: SANDSTORM_WALKING,
            move_retries: 0,
        },
    );
    for retries in 1..=4 {
        crate::game_loop::npc::bosses::antharas::handle_fear_move_timeover(
            &mut world,
            ANTHARAS_OID,
        );
        assert_eq!(storm(&world).move_retries, retries);
        // Keep him where he is, as if the walk were blocked.
        world.objects.remove_component::<Movement>(&ANTHARAS_OID);
        set_position(&mut world, ANTHARAS_OID, (179_011, 114_871, -7_704));
    }
    crate::game_loop::npc::bosses::antharas::handle_fear_move_timeover(&mut world, ANTHARAS_OID);
    let p = *world
        .objects
        .get_component::<Position>(&ANTHARAS_OID)
        .unwrap();
    assert_eq!(
        (p.x, p.y, p.z),
        (FEAR_POINT.0, FEAR_POINT.1, FEAR_POINT.2 + 5),
        "put on the point (teleToLocation's z + 5)"
    );
    assert_eq!(storm(&world).state, SANDSTORM_WALKING);

    crate::game_loop::npc::bosses::antharas::handle_fear_move_timeover(&mut world, ANTHARAS_OID);
    assert_eq!(storm(&world).state, SANDSTORM_RAISED);
}

/// The idle reset drops the sandstorm with the rest of the fight state.
#[test]
fn the_idle_reset_ends_a_sandstorm() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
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
    world.tick = 9_001;

    crate::game_loop::npc::bosses::antharas::handle_check_attack(&mut world, ANTHARAS_OID);

    assert!(
        world
            .objects
            .get_component::<Sandstorm>(&ANTHARAS_OID)
            .is_none()
    );
    assert!(!world.objects.has_component::<CoreAiDisabled>(&ANTHARAS_OID));
}

fn bomber_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>, i32) {
    let (mut world, db, l) = antharas_world();
    register_npc_hp(&mut world, BOMBER, "Monster", 99, 1_353.0);
    world.data.skill_data.insert_for_test(Skill {
        id: 5042,
        level: 1,
        ..Default::default()
    });
    let bomber = NPC_OID + 150;
    add_test_npc(&mut world, bomber, BOMBER, "Monster", 99, 0, 0, 0);
    (world, db, l, bomber)
}

/// `onMoveFinished(BOMBER)` through the real hook: it reached its point, so it
/// casts the Dispel Bomb and dies.
#[test]
fn a_bomber_blows_up_where_it_arrives() {
    let (mut world, _db, _l, bomber) = bomber_world();
    let mut rx = ingame_caster(&mut world, 1, AP_PLAYER, 300, 0);
    while rx.try_recv().is_ok() {}

    crate::game_loop::quests::dispatch::notify_move_finished(&mut world, bomber, BOMBER);

    assert_eq!(drain_count(&mut rx, 0x48), 1, "the Dispel Bomb went off");
    assert!(crate::game_loop::helpers::is_dead(&world, bomber));
}

/// `onAggroRangeEnter(BOMBER)`: a player stepping into its range sets it off.
#[test]
fn a_bomber_blows_up_on_whoever_comes_near() {
    let (mut world, _db, _l, bomber) = bomber_world();
    let _rx = ingame_caster(&mut world, 1, AP_PLAYER, 50, 0);

    crate::game_loop::quests::notify_aggro_range_enter(&mut world, bomber, BOMBER, AP_PLAYER);

    assert!(crate::game_loop::helpers::is_dead(&world, bomber));
}

/// `onAttack(BOMBER)`: only a blow from closer than 230 sets it off.
#[test]
fn a_close_blow_sets_a_bomber_off_and_a_far_one_does_not() {
    let (mut world, _db, _l, bomber) = bomber_world();
    let _rx = ingame_caster(&mut world, 1, AP_PLAYER, 600, 0);

    crate::game_loop::quests::notify_attack(
        &mut world, AP_PLAYER, bomber, BOMBER, None, false, 10.0,
    );
    assert!(
        !crate::game_loop::helpers::is_dead(&world, bomber),
        "600 away"
    );

    set_position(&mut world, AP_PLAYER, (200, 0, 0));
    crate::game_loop::quests::notify_attack(
        &mut world, AP_PLAYER, bomber, BOMBER, None, false, 10.0,
    );
    assert!(
        crate::game_loop::helpers::is_dead(&world, bomber),
        "200 away"
    );
}

/// `SPAWN_ANTHARAS` takes his AI away for the cinematic; `START_MOVE` gives it
/// back.
#[test]
fn the_cinematic_holds_his_ai_until_he_moves() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world);
    world.grand_bosses.get_mut(&ANTHARAS).unwrap().status = 1; // WAITING
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);

    crate::game_loop::npc::bosses::antharas::handle_spawn_timer(&mut world);
    assert!(world.objects.has_component::<CoreAiDisabled>(&ANTHARAS_OID));

    crate::game_loop::npc::bosses::antharas::handle_cinematic_step(&mut world, ANTHARAS_OID, 5);
    assert!(!world.objects.has_component::<CoreAiDisabled>(&ANTHARAS_OID));
}

/// `manageSkills` returns at once while his AI is off or he is out of combat
/// (`isCoreAIDisabled() || !isInCombat()`), and acts otherwise.
#[test]
fn manage_skills_waits_for_his_ai_and_for_combat() {
    let (mut world, _db, _l) = skill_world((5000, 5000));
    give_mp(&mut world, ANTHARAS_OID);
    world.data.skill_data.insert_for_test(Skill {
        id: ANTH_NORM_ATTACK,
        level: 1,
        ..Default::default()
    });
    world.force_roll(0);
    crate::game_loop::npc::bosses::boss_threat::refresh_threat(
        &mut world,
        ANTHARAS_OID,
        ATTACKER,
        9_000,
        9_000,
    );

    // Out of combat: nothing.
    crate::game_loop::npc::bosses::antharas::manage_and_cast(&mut world, ANTHARAS_OID);
    assert_eq!(casting_skill(&world, ANTHARAS_OID), None, "out of combat");

    // In combat but his AI off: nothing.
    add_hate(&mut world, ANTHARAS_OID, ATTACKER, 1.0, 0.0);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, ANTHARAS_OID);
    world.objects.add_components(&ANTHARAS_OID, CoreAiDisabled);
    crate::game_loop::npc::bosses::antharas::manage_and_cast(&mut world, ANTHARAS_OID);
    assert_eq!(casting_skill(&world, ANTHARAS_OID), None, "AI off");

    // Both: no rotation decay, then every ladder roll misses -> the ordinary
    // attack.
    world
        .objects
        .remove_component::<CoreAiDisabled>(&ANTHARAS_OID);
    world.force_rolls([99; 13]);
    crate::game_loop::npc::bosses::antharas::manage_and_cast(&mut world, ANTHARAS_OID);
    assert_eq!(casting_skill(&world, ANTHARAS_OID), Some(ANTH_NORM_ATTACK));
}

/// Antharas breaks threat ties his own way: the secondary slot wins a tie with
/// the primary, and the tertiary has to beat the pick outright.
#[test]
fn antharas_breaks_threat_ties_toward_the_secondary() {
    let (mut world, _db, _l) = antharas_world();
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    for (oid, x) in [(301, 100), (302, 200), (303, 300)] {
        add_test_npc(&mut world, oid, BEHEMOTH, "Monster", 80, x, 0, 0);
    }
    world.objects.add_components(
        &ANTHARAS_OID,
        crate::game_loop::npc::bosses::boss_threat::BossThreat {
            slots: [(301, 5_000), (302, 5_000), (303, 5_000)],
        },
    );
    world.force_roll(99); // no decay
    let top = crate::game_loop::npc::bosses::boss_threat::take_top_threat_by(
        &mut world,
        ANTHARAS_OID,
        crate::game_loop::npc::bosses::antharas::top_threat_slot,
    );
    assert_eq!(top, Some(302), "Baium's first-maximum rule would take 301");
}

/// `CHECK_ATTACK`: each slot above 10 loses `getRandom(10)`, a slot at 10 or
/// below is left alone.
#[test]
fn check_attack_wears_the_threat_down() {
    let (mut world, _db, _l) = antharas_world();
    fighting_antharas(&mut world);
    add_test_npc(&mut world, ANTHARAS_OID, ANTHARAS, "GrandBoss", 85, 0, 0, 0);
    world.tick = 1_000;
    world.objects.add_components(
        &ANTHARAS_OID,
        (
            BossCombat {
                last_attack_tick: world.tick,
                ..Default::default()
            },
            crate::game_loop::npc::bosses::boss_threat::BossThreat {
                slots: [(301, 5_000), (302, 8), (303, 3_000)],
            },
        ),
    );
    world.force_rolls([7, 4]);

    crate::game_loop::npc::bosses::antharas::handle_check_attack(&mut world, ANTHARAS_OID);

    let t = world
        .objects
        .get_component::<crate::game_loop::npc::bosses::boss_threat::BossThreat>(&ANTHARAS_OID)
        .unwrap()
        .slots;
    assert_eq!(t, [(301, 4_993), (302, 8), (303, 2_996)]);
}

/// The Heart gathers a party by 3D distance from **itself**: a member 500 off
/// the leader on the map but 900 below the Heart stays behind.
#[test]
fn the_heart_gathers_members_by_3d_distance_from_itself() {
    let (mut world, _db, _l) = gate_world();
    let heart = NPC_OID + 160;
    add_test_npc(&mut world, heart, 13001, "Folk", 80, 0, 0, 0);
    let _rx = ingame_caster(&mut world, 1, LEADER, 0, 0);
    let _rx2 = ingame_caster(&mut world, 2, MEMBER, 900, 0);
    let below = MEMBER + 1;
    let _rx3 = ingame_caster(&mut world, 3, below, 500, 0);
    world
        .objects
        .get_component_mut::<Position>(&below)
        .unwrap()
        .z = -900;
    make_party(
        &mut world,
        &[LEADER, MEMBER, below],
        LootRule::FindersKeepers,
    );
    give_stone(&mut world, LEADER);

    match crate::game_loop::npc::bosses::antharas::try_enter(&mut world, LEADER, heart) {
        EntryVerdict::Admitted(v) => {
            assert!(v.contains(&LEADER) && v.contains(&MEMBER), "{v:?}");
            assert!(!v.contains(&below), "1030 from the Heart: {v:?}");
        }
        other => panic!("expected admission, got {other:?}"),
    }
}
