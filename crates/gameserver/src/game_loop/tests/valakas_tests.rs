//! Valakas: his lair's gate, both cinematics, and how he picks and casts.

use super::*;

use crate::game_loop::npc::bosses::combat::BossCombat;
use crate::game_loop::npc::bosses::valakas::{
    self, AttackVerdict, DEAD, DORMANT, FIGHTING, MAX_PEOPLE, VACUALITE, VALAKAS, WAITING,
};
use crate::game_loop::scheduler::ScheduledTask;

const VALAKAS_OID: i32 = NPC_OID + 100;
const PLAYER: i32 = 9990;
const CID: u32 = 1;
const DIST: &str = data::DIST_GAME;
/// A point inside zone 12010 ("Valakas Boss"), taken from the boss's own lair.
const IN_LAIR: (i32, i32, i32) = (212_852, -114_842, -1_632);
/// Far from zone 12010.
const OPEN_FIELD: (i32, i32, i32) = (10_000, 10_000, 0);

fn valakas_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    // The real zone data — the whole mechanic is "is the attacker inside it".
    world.data.zone_data = data::zone_data::ZoneData::load_from(DIST).into();
    // Otherwise every "inside" test would test the outside path.
    assert!(
        world
            .data
            .zone_data
            .by_id(12010)
            .expect("the lair zone")
            .contains(IN_LAIR.0, IN_LAIR.1, IN_LAIR.2),
        "the fixture's point is inside the lair"
    );
    register_npc_hp(&mut world, VALAKAS, "GrandBoss", 85, 1_000_000.0);
    world.grand_bosses.insert(
        VALAKAS,
        model::grand_boss::GrandBoss {
            loc_x: IN_LAIR.0,
            loc_y: IN_LAIR.1,
            loc_z: IN_LAIR.2,
            status: FIGHTING,
            ..test_grand_boss(VALAKAS)
        },
    );
    (world, db, l)
}

/// Valakas standing at `spot`, his fight on.
fn boss_at(spot: (i32, i32, i32)) -> World {
    let (mut world, ..) = valakas_world();
    let (x, y, z) = spot;
    add_test_npc(&mut world, VALAKAS_OID, VALAKAS, "GrandBoss", 85, x, y, z);
    world
}

/// [`boss_at`] with the mana for his skills and nobody yet his victim.
fn fighting_at(spot: (i32, i32, i32)) -> World {
    let mut world = boss_at(spot);
    let v = world.vitals_mut(VALAKAS_OID);
    (v.max_mp, v.cur_mp) = (100_000, 100_000.0);
    last_hit_at(&mut world, 0);
    world
}

fn last_hit_at(world: &mut World, tick: u64) {
    let combat = BossCombat {
        last_attack_tick: tick,
        actual_victim: 0,
    };
    world.objects.add_components(&VALAKAS_OID, combat);
}

fn boss_status(world: &World) -> Option<i32> {
    crate::game_loop::npc::bosses::grand_boss::status(world, VALAKAS)
}

fn set_boss_status(world: &mut World, status: i32) {
    world.grand_bosses.get_mut(&VALAKAS).unwrap().status = status;
}

/// **Attacking from outside the lair kills you.** Java's `attacker.doDie()` —
/// a hard anti-exploit against plinking at Valakas from safety. The zone check
/// comes first: with Valakas dead, an out-of-zone attacker still dies rather
/// than merely being teleported — the half a reordering would silently lose.
/// Inside, one who strikes before the fight has begun is bounced out, not
/// killed, and an ordinary hit in the fight is allowed through.
#[test]
fn valakas_judges_an_attacker_by_the_lair_then_by_the_fight() {
    use AttackVerdict::{Allowed, KilledForAttackingFromOutside, RemovedNotFighting};
    const OUTSIDE: (i32, i32, i32) = (0, 0, 0);
    /// `ATTACKER_REMOVE`.
    const BOUNCED: (i32, i32) = (150_037, -57_255);
    let lair = (IN_LAIR.0, IN_LAIR.1);
    for (label, from, status, verdict, dead, ends_at) in [
        (
            "outside",
            OUTSIDE,
            FIGHTING,
            KilledForAttackingFromOutside,
            true,
            (0, 0),
        ),
        (
            "outside, he is dead",
            OUTSIDE,
            DEAD,
            KilledForAttackingFromOutside,
            true,
            (0, 0),
        ),
        (
            "before the fight",
            IN_LAIR,
            WAITING,
            RemovedNotFighting,
            false,
            BOUNCED,
        ),
        ("in the fight", IN_LAIR, FIGHTING, Allowed, false, lair),
    ] {
        let mut world = boss_at(IN_LAIR);
        let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        set_boss_status(&mut world, status);
        stand(&mut world, PLAYER, from);

        assert_eq!(
            valakas::on_valakas_attacked(&mut world, VALAKAS_OID, PLAYER),
            verdict,
            "{label}"
        );
        assert_eq!(world.vitals(PLAYER).dead, dead, "{label}");
        assert_eq!(pos(&world, PLAYER), ends_at, "{label}");
    }
}

// ---------------------------------------------------------------------------
// The entry cinematic (slice 15)
// ---------------------------------------------------------------------------

/// The cinematic moves Valakas into his lair first — the camera shots are
/// framed on him, so a boss still at its spawn point would show the wrong
/// scene — arms all ten beats up front, and its last beat starts the fight.
///
/// The beats are **not evenly spaced** — 330 ms between two of them and 6.7 s
/// between two others. Scheduling them as a chain of equal steps would look
/// right and play wrong, so the spacing is pinned.
#[test]
fn the_cinematic_plays_its_ten_uneven_beats_in_the_lair_and_starts_the_fight() {
    let mut world = boss_at((0, 0, 0));
    set_boss_status(&mut world, WAITING);
    let (base, before) = (world.tick, world.scheduler.len());

    valakas::begin_cinematic(&mut world, VALAKAS_OID);
    assert_eq!(
        at(&world, VALAKAS_OID),
        (IN_LAIR.0, IN_LAIR.1, IN_LAIR.2 + 5),
        "moved to the lair (teleToLocation's z + 5)"
    );
    assert_eq!(world.scheduler.len() - before, 10, "all ten armed at once");

    let mut ticks: Vec<u64> = world.scheduler.pending_ticks_for_test();
    ticks.sort_unstable();
    ticks.dedup();
    // Every beat on its own tick, at its millisecond rounded up to the next
    // 100 ms: steps 5 and 6 (12 100 and 12 430 ms) are 121 and 125, not one
    // whole second apiece.
    assert_eq!(ticks.len(), 10, "on distinct ticks: {ticks:?}");
    assert!(ticks.contains(&(base + 121)) && ticks.contains(&(base + 125)));
    assert!(ticks.contains(&(base + 17)), "the first beat at 1 700 ms");
    let span = ticks.last().unwrap() - base;
    assert_eq!(span, 260, "the sequence runs 26 s end to end");

    advance_ticks(&mut world, 255);
    assert_eq!(boss_status(&world), Some(WAITING), "one beat to go");
    advance_ticks(&mut world, 10);
    assert_eq!(
        boss_status(&world),
        Some(FIGHTING),
        "entry locked, fight on"
    );
}

/// **The cinematic plays for the lair, not the neighbourhood.** A player
/// inside sees it; one outside sees nothing — which is why Java broadcasts on
/// the zone rather than the boss's region.
#[test]
fn only_players_inside_the_lair_see_the_cinematic() {
    let mut world = boss_at(IN_LAIR);

    let mut inside_rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let outsider = PLAYER + 1;
    let mut outside_rx = ingame_caster(&mut world, CID + 1, outsider, 0, 0);
    stand(&mut world, PLAYER, IN_LAIR);
    drain(&mut inside_rx);
    drain(&mut outside_rx);

    valakas::handle_cinematic_step(&mut world, VALAKAS_OID, 0);

    assert_eq!(
        drain_count(&mut inside_rx, 0xD6),
        1,
        "the player in the lair saw the shot"
    );
    assert_eq!(
        drain_count(&mut outside_rx, 0xD6),
        0,
        "the player outside saw nothing"
    );
}

// ---------------------------------------------------------------------------
// Slice 21: the entry flow wired — Klein → Heart of Volcano → beginning.
// ---------------------------------------------------------------------------

/// A world with a DORMANT, spawned Valakas and the item template registered.
fn entry_world() -> World {
    let mut world = boss_at(IN_LAIR);
    set_boss_status(&mut world, DORMANT);
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = VACUALITE;
    t.name = "Vacualite Floating Stone".into();
    t.is_stackable = true;
    world.data.item_data.insert_for_test(t);
    world
}

fn give_stone(world: &mut World, oid: i32) {
    let World { data, objects, .. } = world;
    objects
        .get_component_mut::<Inventory>(&oid)
        .unwrap()
        .add_item(&data.item_data, 8_100_000 + oid, VACUALITE, 1);
}

/// Klein refuses a stoneless visitor (`31540-06`); with the stone, the player
/// is teleported to the Hall of Flames and gains the `allowEnter` flag, which
/// the Heart of Volcano asks for at the lair's door.
#[test]
fn klein_gates_the_antechamber_on_the_vacualite_stone() {
    let mut world = entry_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);

    assert_eq!(
        valakas::enter_hall_of_flames(&mut world, PLAYER),
        Some("31540-06.htm"),
        "no stone, no antechamber"
    );
    assert_eq!(
        valakas::heart_enter(&mut world, PLAYER),
        Some("31385-04.htm"),
        "and no allowEnter flag"
    );

    give_stone(&mut world, PLAYER);
    assert_eq!(
        valakas::enter_hall_of_flames(&mut world, PLAYER),
        None,
        "admitted"
    );
    let p = world
        .objects
        .get_component::<Position>(&PLAYER)
        .copied()
        .unwrap();
    assert_eq!(
        (p.x, p.y),
        (183_813, -115_157),
        "teleported to the Hall of Flames"
    );
    assert!((p.z - -3_303).abs() < 50, "z near the Hall floor: {}", p.z);
    assert_eq!(
        valakas::heart_enter(&mut world, PLAYER),
        None,
        "the flag opens the lair's door"
    );
}

/// Klein's crowding html tracks the lifetime count across the thresholds.
#[test]
fn klein_shows_the_crowding_html_by_count() {
    let mut world = entry_world();
    for (count, html) in [
        (0, "31540-01.htm"),
        (50, "31540-02.htm"),
        (150, "31540-04.htm"),
        (200, "31540-05.htm"),
    ] {
        world.valakas_entry_count = count;
        assert_eq!(valakas::klein_status_html(&world), html, "at {count}");
    }
}

/// The Heart of Volcano refuses without the antechamber flag (`31385-04`),
/// while fighting (`-02`), and at the cap (`-03`).
#[test]
fn the_heart_refuses_without_the_flag_or_when_locked() {
    let mut world = entry_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);

    assert_eq!(
        valakas::heart_enter(&mut world, PLAYER),
        Some("31385-04.htm"),
        "no allowEnter flag"
    );

    set_boss_status(&mut world, FIGHTING);
    assert_eq!(
        valakas::heart_enter(&mut world, PLAYER),
        Some("31385-02.htm"),
        "fighting"
    );

    set_boss_status(&mut world, DORMANT);
    world.valakas_entry_count = MAX_PEOPLE;
    assert_eq!(
        valakas::heart_enter(&mut world, PLAYER),
        Some("31385-03.htm"),
        "full"
    );
}

/// The full first-entry arc: admitted into the lair, the count ticks, the
/// FIRST entry arms `beginning` + WAITING, and a second entrant during the
/// window does NOT re-arm the clock — the boss begins exactly once, on the
/// first deadline.
#[test]
fn the_first_entry_arms_beginning_and_the_second_does_not() {
    let mut world = entry_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let _rx2 = ingame_caster(&mut world, 2, PLAYER + 1, 10, 0);
    // Both have the antechamber flag (from Klein).
    for oid in [PLAYER, PLAYER + 1] {
        world
            .comp_mut::<model::components::player::PlayerVariables>(oid)
            .0
            .insert("VALAKAS_ALLOW_ENTER".into(), "1".into());
    }

    let before = world.scheduler.len();
    assert_eq!(
        valakas::heart_enter(&mut world, PLAYER),
        None,
        "first admitted"
    );
    assert_eq!(world.valakas_entry_count, 1);
    assert_eq!(boss_status(&world), Some(WAITING), "WAITING");
    assert_eq!(world.scheduler.len() - before, 1, "beginning armed once");
    let pos = world
        .objects
        .get_component::<Position>(&PLAYER)
        .copied()
        .unwrap();
    assert!((204_328..=204_928).contains(&pos.x), "in the lair: {pos:?}");
    // The flag was consumed — a re-talk without a fresh Klein visit is refused.
    assert_eq!(
        valakas::heart_enter(&mut world, PLAYER),
        Some("31385-04.htm"),
        "flag consumed"
    );

    // Second player enters mid-window: count ticks, no new timer.
    let mid = world.scheduler.len();
    assert_eq!(
        valakas::heart_enter(&mut world, PLAYER + 1),
        None,
        "second admitted"
    );
    assert_eq!(world.valakas_entry_count, 2);
    assert_eq!(world.scheduler.len(), mid, "the clock is NOT restarted");

    // The window elapses → beginning fires → the cinematic runs (boss on the
    // lair coords, ten beats scheduled).
    advance_ticks(&mut world, 30 * 60 * 10 + 5);
    // begin_cinematic teleported the boss to the lair and armed the beats;
    // running them out flips FIGHTING.
    advance_ticks(&mut world, 300);
    assert_eq!(boss_status(&world), Some(FIGHTING), "the fight began");
}

/// The count starts afresh when he is back after his death. Java's static
/// `playerCount` only increments, which locks the lair for good after 200
/// entries (J, fixed in round 18).
#[test]
fn the_entry_count_resets_when_he_returns() {
    let mut world = entry_world();
    world.valakas_entry_count = 7;

    crate::game_loop::npc::bosses::grand_boss::on_grand_boss_killed(&mut world, VALAKAS);
    world.grand_bosses.get_mut(&VALAKAS).unwrap().respawn_time = 1;
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);

    assert_eq!(world.valakas_entry_count, 0, "a respawn starts a new count");
}

/// The router e2e (the slice-20 lesson): the Heart of Volcano's dist-html
/// `Quest ValakasTeleporters` bypass reaches the entry through the real bypass
/// router and registered script — not a direct call.
#[test]
fn the_bypass_reaches_the_entry_through_the_router() {
    let mut world = entry_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world
        .comp_mut::<model::components::player::PlayerVariables>(PLAYER)
        .0
        .insert("VALAKAS_ALLOW_ENTER".into(), "1".into());
    let heart_oid = NPC_OID + 101;
    world.data.npc_data.insert_for_test({
        let mut t = data::npc_data::default_template(31385);
        t.type_name = "Folk".into();
        t
    });
    add_test_npc(&mut world, heart_oid, 31385, "Folk", 70, 20, 0, 0);
    world
        .objects
        .add_components(&PLAYER, LastFolkNpc(heart_oid));

    bypass(&mut world, CID, "Script ValakasTeleporters");

    assert_eq!(
        world.valakas_entry_count, 1,
        "the bypass admitted through the router"
    );
    assert_eq!(boss_status(&world), Some(WAITING), "WAITING set");
}

// ---------------------------------------------------------------------------
// The death tail — exit cubes + zone clear (`onKill` / `remove_players`).
// ---------------------------------------------------------------------------

const CUBE: i32 = 31759;

/// The death cinematic's final beat (`die_8`) drops the fifteen exit cubes and
/// arms the 15-minute `remove_players` oust — driven through the loop
/// dispatch. The cubes carry Java's 15-minute `addSpawn` lifetime too: without
/// it they stand in an empty lair until the next restart, and the next Valakas
/// fight adds fifteen more on top of them.
#[test]
fn the_death_cinematic_drops_fifteen_exit_cubes_for_a_quarter_of_an_hour() {
    let mut world = boss_at(IN_LAIR);
    register_cube(&mut world, CUBE);
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);

    crate::game_loop::npc::death::npc_do_die(&mut world, VALAKAS_OID, PLAYER);
    assert_eq!(npc_count(&mut world, CUBE), 0, "no cubes until die_8");

    // die_8 fires at 16_500 ms → 160 ticks; advance past it.
    advance_ticks(&mut world, 170);
    assert_eq!(npc_count(&mut world, CUBE), 15, "die_8 dropped them all");
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(|t| matches!(t, ScheduledTask::ValakasRemovePlayers)),
        "remove_players armed"
    );

    advance_ticks(&mut world, 15 * 60 * 10 - 20);
    assert_eq!(npc_count(&mut world, CUBE), 15, "not yet");
    advance_ticks(&mut world, 20);
    assert_eq!(npc_count(&mut world, CUBE), 0, "every cube is gone again");
}

/// `remove_players`, fired through the loop dispatch, sends whoever lingers in
/// the lair to the region's town (`oustAllPlayers`), not to the cube's exit,
/// and leaves alone those outside the lair.
#[test]
fn remove_players_ousts_lingering_players_through_the_loop() {
    const OUTSIDER: i32 = PLAYER + 1;
    const TOWN: (i32, i32, i32) = (147_450, 27_120, -2_208);
    /// The Hall of Flames, before the lair's door.
    const HALL: (i32, i32, i32) = (183_813, -115_157, -3_303);
    let (mut world, _db, _l) = valakas_world();
    // One region over the lair and the hall, so that the outsider has a town
    // to be sent to as well.
    let tile = |p: (i32, i32, i32)| data::MapRegionData::tile_of(p.0, p.1);
    world.data.map_region = data::MapRegionData::from_regions(vec![data::map_region::MapRegion {
        name: "lair".into(),
        loc_id: 0,
        bbs: 0,
        respawn_points: vec![TOWN],
        tiles: vec![tile(IN_LAIR), tile(HALL)],
    }])
    .into();
    let _rx = ingame_player(&mut world, CID, PLAYER, IN_LAIR.0, IN_LAIR.1, IN_LAIR.2);
    let _out_rx = ingame_player(&mut world, CID + 1, OUTSIDER, HALL.0, HALL.1, HALL.2);

    world
        .scheduler
        .schedule(world.tick, ScheduledTask::ValakasRemovePlayers);
    advance_ticks(&mut world, 1);

    assert_eq!(pos(&world, PLAYER), (TOWN.0, TOWN.1), "ousted to the town");
    assert_eq!(at(&world, OUTSIDER), HALL, "not in the lair: stays");
}

/// A summoner who sends his servitor at Valakas from outside the lair dies,
/// as if he had struck himself (`onAttack(..., isSummon)` judges the owner).
#[test]
fn a_summons_hit_from_outside_kills_its_owner() {
    const SUMMON: i32 = PLAYER + 50;
    let mut world = boss_at(IN_LAIR);
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(
        &mut world, SUMMON, 12077, "Servitor", 5, IN_LAIR.0, IN_LAIR.1, IN_LAIR.2,
    );
    world.set_summon_owner(SUMMON, servitor_of(PLAYER));
    stand(&mut world, PLAYER, (0, 0, 0));

    let verdict = valakas::on_valakas_attacked(&mut world, VALAKAS_OID, SUMMON);
    assert_eq!(verdict, AttackVerdict::KilledForAttackingFromOutside);
    assert!(world.vitals(PLAYER).dead);
}

/// A cast that ends with Valakas off the lair floor (zone 13010) puts him
/// back at `LOC_VALAKAS_LAIR`; one on the floor leaves him be.
#[test]
fn a_cast_off_the_lair_floor_snaps_him_back() {
    let mut world = boss_at(IN_LAIR);
    valakas::on_spell_finished(&mut world, VALAKAS_OID);
    assert_eq!(at(&world, VALAKAS_OID), IN_LAIR, "on the floor: unmoved");

    let p = world.position_mut(VALAKAS_OID);
    (p.x, p.y, p.z) = (230_000, -100_000, -1_600);
    valakas::on_spell_finished(&mut world, VALAKAS_OID);
    assert_eq!(
        at(&world, VALAKAS_OID),
        (212_852, -114_842, -1_627),
        "snapped back to the lair (teleToLocation's z + 5)"
    );
}

/// The recovery is cast (`doCast`), not laid on, and only when the level he
/// wears differs from the one his health calls for.
#[test]
fn valakas_casts_his_recovery_when_its_level_changes() {
    let mut world = fighting_at(IN_LAIR);
    let now = world.tick;
    last_hit_at(&mut world, now);
    insert_valakas_skill(&mut world, 4691, 0);
    world.data.skill_data.insert_for_test(Skill {
        id: 4691,
        level: 2,
        ..Default::default()
    });
    let beat = |world: &mut World| {
        valakas::handle_regen(world, VALAKAS_OID);
        let cast = world
            .objects
            .get_component::<Casting>(&VALAKAS_OID)
            .map(|c| (c.0.skill_id, c.0.skill_level));
        world.objects.remove_component::<Casting>(&VALAKAS_OID);
        cast
    };

    assert_eq!(
        beat(&mut world),
        Some((4691, 1)),
        "a cast, at full health level 1"
    );

    // He wears it now: the next beat has nothing to add.
    world.objects.add_components(
        &VALAKAS_OID,
        Buffs(vec![model::skill::active_buff::ActiveBuff {
            skill_id: 4691,
            skill_level: 1,
            ..test_buff()
        }]),
    );
    assert_eq!(
        beat(&mut world),
        None,
        "the level he wears is the right one"
    );

    // Under three quarters of his health the second level is due.
    let v = world.vitals_mut(VALAKAS_OID);
    v.cur_hp = v.max_hp as f64 * 0.6;
    assert_eq!(beat(&mut world), Some((4691, 2)), "level 1 no longer fits");
}

/// `(int) (hpRatio * 100)`: at 50.5 % he is at 50, so the low-HP pool (with
/// 4690) is the one he draws from.
#[test]
fn valakas_reads_his_health_in_whole_percents() {
    let mut world = fighting_at(IN_LAIR);
    {
        let v = world.vitals_mut(VALAKAS_OID);
        v.cur_hp = v.max_hp as f64 * 0.505;
    }
    let _rx = ingame_player(&mut world, 7, PLAYER, IN_LAIR.0, IN_LAIR.1, IN_LAIR.2);
    insert_valakas_skill(&mut world, 4690, 40);
    // target, Lava Skin's 1-in-150 (missed), the pick: 4 is 4690 in the
    // five-skill low-HP pool (the regular pool has only four).
    world.force_rolls([0, 1, 4]);

    valakas::handle_skill_task(&mut world, VALAKAS_OID);

    assert_eq!(
        world
            .objects
            .get_component::<Casting>(&VALAKAS_OID)
            .map(|c| c.0.skill_id),
        Some(4690)
    );
}

/// A Valakas hit within the window keeps fighting and the regen beat re-arms.
/// Fifteen minutes with nobody landing a hit resets the fight: he goes home,
/// reverts to DORMANT and heals to full (Java `regen_task`).
#[test]
fn only_a_fifteen_minute_idle_resets_valakas() {
    let mut world = boss_at(IN_LAIR);
    world.tick = 10_000;
    last_hit_at(&mut world, 10_000);
    let before = world.scheduler.len();
    valakas::handle_regen(&mut world, VALAKAS_OID);
    assert_eq!(boss_status(&world), Some(FIGHTING), "still fighting");
    assert!(world.scheduler.len() > before, "the regen beat re-arms");

    world.vitals_mut(VALAKAS_OID).cur_hp = 50.0;
    last_hit_at(&mut world, 0); // past the 9000-tick idle window
    valakas::handle_regen(&mut world, VALAKAS_OID);
    assert_eq!(boss_status(&world), Some(DORMANT), "reverted to dormant");
    assert_eq!(pos(&world, VALAKAS_OID), (-105_200, -253_104), "sent home");
    let v = world.vitals(VALAKAS_OID);
    assert_eq!(v.cur_hp, f64::from(v.max_hp), "healed to full");
}

// ---------------------------------------------------------------------------
// skill_task — the combat skill AI
// ---------------------------------------------------------------------------

fn insert_valakas_skill(world: &mut World, id: i32, cast_range: i32) {
    world.data.skill_data.insert_for_test(Skill {
        id,
        level: 1,
        cast_range,
        ..Default::default()
    });
}

/// **Valakas picks a living lair target and breathes on it.** At full HP and
/// unsurrounded he draws from the regular pool; the first entry (4681) is short
/// range, floored to 600, and the target is right on top of him, so he casts.
#[test]
fn valakas_casts_a_skill_at_a_lair_target() {
    let mut world = fighting_at(IN_LAIR);
    let _rx = ingame_player(&mut world, 7, PLAYER, IN_LAIR.0, IN_LAIR.1, IN_LAIR.2);
    insert_valakas_skill(&mut world, 4681, 40);
    world.force_roll(0); // random target (only one alive)
    world.force_roll(0); // regular-pool pick -> 4681

    valakas::handle_skill_task(&mut world, VALAKAS_OID);

    assert!(
        world.objects.has_component::<Casting>(&VALAKAS_OID),
        "Valakas cast a breath skill at the lair target"
    );
    assert_eq!(
        world.comp::<BossCombat>(VALAKAS_OID).actual_victim,
        PLAYER,
        "the target was recorded"
    );
}

/// Valakas's victim is any living playable he can see, not only who stands in
/// the lair zone (`getRandomTarget` over `forEachVisibleObject`).
#[test]
fn valakas_picks_a_visible_player_outside_the_lair() {
    let mut world = fighting_at(OPEN_FIELD);
    let (x, y, z) = OPEN_FIELD;
    let _rx = ingame_player(&mut world, 7, PLAYER, x + 50, y, z);
    insert_valakas_skill(&mut world, 4681, 40);
    world.force_rolls([0, 0]); // the one candidate; the regular pool's first

    valakas::handle_skill_task(&mut world, VALAKAS_OID);

    let victim = world.comp::<BossCombat>(VALAKAS_OID).actual_victim;
    assert_eq!(victim, PLAYER);
    assert!(world.objects.has_component::<Casting>(&VALAKAS_OID));
}

/// A servitor is a playable too; a hidden GM is not a candidate.
#[test]
fn valakas_takes_a_servitor_and_skips_a_hidden_gm() {
    const SUMMON: i32 = 9_100;
    let mut world = fighting_at(OPEN_FIELD);
    let (x, y, z) = OPEN_FIELD;
    let _rx = ingame_player(&mut world, 7, PLAYER, x + 50, y, z);
    let hidden = AdminFlags {
        hidden: true,
        ..Default::default()
    };
    world.objects.add_components(&PLAYER, hidden);
    add_test_npc(&mut world, SUMMON, 12077, "Servitor", 5, x + 80, y, z);
    world.set_summon_owner(SUMMON, servitor_of(PLAYER));
    insert_valakas_skill(&mut world, 4681, 40);
    world.force_rolls([0, 0]);

    valakas::handle_skill_task(&mut world, VALAKAS_OID);

    let victim = world.comp::<BossCombat>(VALAKAS_OID).actual_victim;
    assert_eq!(victim, SUMMON, "the only visible candidate is the servitor");
}

/// The beat stops once the fight is over — a dead/reset Valakas doesn't keep
/// casting or re-arming.
#[test]
fn the_skill_task_stops_when_the_fight_is_over() {
    let mut world = boss_at(IN_LAIR);
    set_boss_status(&mut world, DEAD);
    let before = world.scheduler.len();

    valakas::handle_skill_task(&mut world, VALAKAS_OID);

    assert_eq!(world.scheduler.len(), before, "the beat did not re-arm");
    assert!(!world.objects.has_component::<Casting>(&VALAKAS_OID));
}

/// **A dead victim is dropped for a living one.** Valakas holds `_actualVictim`
/// between beats, but the next beat re-picks when that victim has died.
#[test]
fn valakas_re_picks_a_dead_victim() {
    let mut world = fighting_at(IN_LAIR);
    let dead_player = PLAYER;
    let live_player = PLAYER + 1;
    let _r1 = ingame_player(&mut world, 7, dead_player, IN_LAIR.0, IN_LAIR.1, IN_LAIR.2);
    let _r2 = ingame_player(&mut world, 8, live_player, IN_LAIR.0, IN_LAIR.1, IN_LAIR.2);
    world.vitals_mut(dead_player).dead = true;
    world.objects.add_components(
        &VALAKAS_OID,
        BossCombat {
            last_attack_tick: 0,
            actual_victim: dead_player, // stale, now dead
        },
    );
    insert_valakas_skill(&mut world, 4681, 40);
    world.force_roll(0); // random target among the living
    world.force_roll(0); // skill pick

    valakas::handle_skill_task(&mut world, VALAKAS_OID);

    assert_eq!(
        world.comp::<BossCombat>(VALAKAS_OID).actual_victim,
        live_player,
        "the dead victim was replaced by the living one"
    );
}

/// Java's `"broadcast_spawn"` — the lair theme and Valakas' roar animation,
/// armed 100 ms into `"beginning"`. The port had the cinematic beats but not
/// the two packets that open them, so the fight started in silence with no
/// roar.
///
/// The theme is `PlaySound(1, …)`, the **music** shape — not the type-0
/// quest-sound form, which is a different packet to the client rather than a
/// cosmetic variant of the same one.
#[test]
fn beginning_the_cinematic_plays_the_lair_theme_and_the_roar() {
    use network::server_packets::opcodes;

    let mut world = boss_at(IN_LAIR);
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    stand(&mut world, PLAYER, IN_LAIR);
    drain(&mut rx);

    valakas::begin_cinematic(&mut world, VALAKAS_OID);

    let packets = drain(&mut rx);
    let sound = packets
        .iter()
        .find(|p| p[0] == opcodes::PLAY_SOUND)
        .expect("the lair theme is played");
    assert_eq!(
        i32::from_le_bytes([sound[1], sound[2], sound[3], sound[4]]),
        1,
        "type 1 — the music shape, not the type-0 quest sound"
    );
    assert!(
        packets
            .iter()
            .any(|p| is_for(p, opcodes::SOCIAL_ACTION, VALAKAS_OID)
                && i32::from_le_bytes([p[5], p[6], p[7], p[8]]) == 3),
        "and Valakas performs social action 3"
    );
}

/// `spawnDormantValakas`: a respawned Valakas waits at `LOC_VALAKAS_HIDE`,
/// invulnerable; the last cinematic beat makes him mortal and, with
/// `ValakasRecognizeHero`, names the hero standing in the lair.
#[test]
fn a_respawned_valakas_hides_invulnerable_until_his_fight() {
    let (mut world, _db, _l) = valakas_world();
    {
        let b = world.grand_bosses.get_mut(&VALAKAS).unwrap();
        b.status = DEAD;
        b.respawn_time = 1;
    }
    crate::game_loop::npc::bosses::grand_boss::handle_grand_boss_respawn(&mut world, VALAKAS);
    let oid = *world.npcs_with_id(VALAKAS).first().expect("he is back");
    assert_eq!(at(&world, oid), (220_963, -104_895, -1_620), "hidden");
    let invul = |world: &World| {
        world
            .objects
            .get_component::<model::components::player::AdminFlags>(&oid)
            .is_some_and(|f| f.invul)
    };
    assert!(invul(&world), "untouchable while he waits");

    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    stand(&mut world, PLAYER, IN_LAIR);
    world.player_mut(PLAYER).is_hero = true;
    drain(&mut rx);
    // The tenth beat is the one that starts the fight.
    valakas::handle_cinematic_step(&mut world, oid, 9);
    assert!(!invul(&world), "mortal once the fight is on");
    let hero_line = 1_000_520i32.to_le_bytes();
    assert!(
        drain(&mut rx)
            .iter()
            .any(|pkt| pkt.windows(4).any(|w| w == hero_line)),
        "the hero is named on screen"
    );
}

/// A restart mid-fight keeps the fight going: the regen and skill beats are
/// armed again for the restored Valakas.
#[test]
fn a_restart_mid_fight_rearms_valakas() {
    let (mut world, _db, _l) = valakas_world();
    let before = world.scheduler.len();
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);
    let oid = *world.npcs_with_id(VALAKAS).first().expect("restored");
    assert_eq!(at(&world, oid), IN_LAIR, "where he was stored");
    assert!(
        world.scheduler.len() >= before + 2,
        "regen and skill beats armed"
    );
}
