//! `ai/areas` slice 1 — the talk/teleporter NPCs: the Elroki ferry pair, the Pagan Temple door gatekeepers, and Tunatun.

use super::*;
use crate::game_loop;

use crate::game_loop::npc::area;
use crate::game_loop::quests;

/// Orahochin ferries a peaceful player across, but refuses one whose attack
/// stance is still running (Java `talker.isInCombat()`).
#[test]
fn elroki_teleporter_refuses_combat_then_ferries() {
    let (mut world, _db, _l) = combat_test_world();
    const ORAHOCHIN: i32 = 32111;
    add_test_npc(&mut world, NPC_OID, ORAHOCHIN, "Folk", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    // In combat: no teleport.
    world.objects.add_components(
        &5001,
        model::components::combat::AttackState {
            attack_end_tick: 0,
            stance_until_tick: world.tick + 150,
            swing_seq: 0,
            finish_cancelled: false,
            auto_attacking: true,
        },
    );
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Script ElrokiTeleporters TELEPORT")),
    );
    let pos = world.objects.get_component::<Position>(&5001).unwrap();
    assert_eq!((pos.x, pos.y), (60, 0), "still standing at the chasm");

    // Stance over: ferried to the island.
    world
        .objects
        .get_component_mut::<model::components::combat::AttackState>(&5001)
        .unwrap()
        .stance_until_tick = 0;
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Script ElrokiTeleporters TELEPORT")),
    );
    let pos = world.objects.get_component::<Position>(&5001).unwrap();
    // z is geo-grounded + 5 by `teleport_player` (Java `teleToLocation`).
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (5361, -2638, -3171),
        "Orahochin's island drop-off"
    );
}

/// The way-out gatekeeper (32035, no mark needed) opens the outer temple
/// door, and the scripted 10 s timer shuts it again.
#[test]
fn pagan_gatekeeper_opens_the_door_and_it_closes_itself() {
    let (mut world, _db, _l) = combat_test_world();
    const GATEKEEPER_OUT: i32 = 32035;
    const OUTER_DOOR: i32 = 19_160_001;
    crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        data::door_data::DoorTemplate {
            id: OUTER_DOOR,
            name: "pagan_outer".into(),
            node_x: [-16654; 4],
            node_y: [-36864; 4],
            node_z: -10759,
            height: 150,
            collision_radius: 20,
            check_collision: true,
            x: -16654,
            y: -36864,
            z: -10759,
            hp_max: 100,
            p_def: 0,
            m_def: 0,
            targetable: false,
            show_hp: false,
            open_by_default: false,
            open_method: data::door_data::DoorOpenMethod::None,
            open_time: 0,
            close_time: -1,
            random_time: 0,
            is_wall: false,
        },
    );
    assert!(!world.geo.doors.is_open(OUTER_DOOR));

    // The door consumed `next_npc_object_id` (== NPC_OID) — a fixture NPC on
    // the same oid would clobber it (the classic fixture/allocator collision).
    let gatekeeper_oid = NPC_OID + 7;
    add_test_npc(
        &mut world,
        gatekeeper_oid,
        GATEKEEPER_OUT,
        "Folk",
        40,
        100,
        0,
        0,
    );
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{gatekeeper_oid}_Script PaganTeleporters")),
    );
    assert!(
        world.geo.doors.is_open(OUTER_DOOR),
        "the gatekeeper opened the way out"
    );

    // Java `Close_Door1` at 10 s.
    advance_ticks(&mut world, 101);
    assert!(
        !world.geo.doors.is_open(OUTER_DOOR),
        "the door shuts itself"
    );
}

/// The outside gatekeeper (32034) demands a mark: an empty-handed visitor
/// does not get the door, one with a Visitor's Mark does.
#[test]
fn pagan_outer_gatekeeper_demands_a_mark() {
    let (mut world, _db, _l) = combat_test_world();
    const GATEKEEPER_IN: i32 = 32034;
    const OUTER_DOOR: i32 = 19_160_001;
    const VISITORS_MARK: i32 = 8064;
    add_quest_items(&mut world, &[(VISITORS_MARK, "Visitor's Mark", false)]);
    crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(OUTER_DOOR, data::door_data::DoorOpenMethod::None),
    );
    // Not NPC_OID: the door took it (see the test above).
    let gatekeeper = NPC_OID + 7;
    add_test_npc(&mut world, gatekeeper, GATEKEEPER_IN, "Folk", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);
    let ask = bypass_body(&format!("npc_{gatekeeper}_Script PaganTeleporters"));

    handle_request_bypass_to_server(&mut world, 1, &ask);
    assert!(!world.geo.doors.is_open(OUTER_DOOR), "no mark, no door");

    give_item(&mut world, 5001, 0x3000_0001, VISITORS_MARK, 1);
    handle_request_bypass_to_server(&mut world, 1, &ask);
    assert!(world.geo.doors.is_open(OUTER_DOOR), "the mark opens it");
}

/// Tunatun's whip: level 82+ gets it once; below, a refusal; asking again
/// with one in the bag is refused too.
#[test]
fn tunatun_hands_out_one_whip_at_level_82() {
    let (mut world, _db, _l) = combat_test_world();
    const TUNATUN: i32 = 31537;
    const WHIP: i32 = 15473;
    // `give_items` refuses an id the datapack does not declare (Java
    // `ItemContainer.addItem` logs `Invalid ItemId`), so the fixture must
    // declare what the script hands out.
    add_quest_items(&mut world, &[(WHIP, "Kitchen Whip", false)]);
    add_test_npc(&mut world, NPC_OID, TUNATUN, "Folk", 70, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    // Under-leveled: refused.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Script Tunatun whip")),
    );
    assert_eq!(item_count(&world, 5001, WHIP), 0, "level 5 gets nothing");

    // Level 82: whip granted — once.
    world
        .objects
        .get_component_mut::<Player>(&5001)
        .unwrap()
        .level = 82;
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Script Tunatun whip")),
    );
    assert_eq!(item_count(&world, 5001, WHIP), 1, "whip granted");
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Script Tunatun whip")),
    );
    assert_eq!(item_count(&world, 5001, WHIP), 1, "never a second whip");
}

// ---------------------------------------------------------------------------
// Slice 2 — the small combat scripts
// ---------------------------------------------------------------------------

/// Frozen Labyrinth: a physical *skill* blow shatters a Pronghorn into six
/// spirits; a magic one does not.
#[test]
fn frozen_labyrinth_shatters_on_physical_skill_only() {
    let (mut world, _db, _l) = combat_test_world();
    const PRONGHORN: i32 = 22088;
    const SPIRIT: i32 = 22087;
    for id in [PRONGHORN, SPIRIT] {
        world
            .data
            .npc_data
            .insert_for_test(data::npc_data::default_template(id));
    }
    let mut physical = passive_clan_test_skill(9001);
    physical.magic_type = 0;
    world.data.skill_data.insert_for_test(physical);
    let mut magic = passive_clan_test_skill(9002);
    magic.magic_type = 1;
    world.data.skill_data.insert_for_test(magic);

    add_test_npc(&mut world, NPC_OID, PRONGHORN, "Monster", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    // Magic skill: nothing happens.
    quests::notify_attack(&mut world, 5001, NPC_OID, PRONGHORN, Some(9002), false, 1.0);
    assert_eq!(npc_count(&mut world, SPIRIT), 0, "magic does not shatter");

    // Physical skill: six spirits, original gone.
    quests::notify_attack(&mut world, 5001, NPC_OID, PRONGHORN, Some(9001), false, 1.0);
    assert_eq!(npc_count(&mut world, SPIRIT), 6, "six spirits");
    assert_eq!(npc_count(&mut world, PRONGHORN), 0, "pronghorn gone");
}

/// Pagan keys: 10% kill proc — ground drop owned by the killer with
/// auto-loot off, straight to the bag with it on.
#[test]
fn pagan_keys_honor_auto_loot() {
    let (mut world, _db, _l) = combat_test_world();
    const ZOMBIE_WORKER: i32 = 22140;
    const ANTEROOM_KEY: i32 = 8273;
    add_quest_items(&mut world, &[(ANTEROOM_KEY, "Anteroom Key", true)]);
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(ZOMBIE_WORKER));
    add_test_npc(&mut world, NPC_OID, ZOMBIE_WORKER, "Monster", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    // Auto-loot off: the key lands on the ground, killer-owned.
    world.cfg.character.auto_loot = false;
    world.force_roll(5);
    quests::notify_kill(&mut world, 5001, NPC_OID, ZOMBIE_WORKER, false);
    let mut ground = None;
    world
        .objects
        .for_each_mut::<&model::components::commerce::GroundItem>(|g| {
            if g.item_id == ANTEROOM_KEY {
                ground = Some((g.owner_id, g.count));
            }
        });
    assert_eq!(ground, Some((5001, 1)), "killer-protected ground key");
    assert_eq!(item_count(&world, 5001, ANTEROOM_KEY), 0);

    // Auto-loot on: straight to the inventory.
    world.cfg.character.auto_loot = true;
    add_test_npc(
        &mut world,
        NPC_OID + 1,
        ZOMBIE_WORKER,
        "Monster",
        40,
        100,
        0,
        0,
    );
    world.force_roll(5);
    quests::notify_kill(&mut world, 5001, NPC_OID + 1, ZOMBIE_WORKER, false);
    assert_eq!(item_count(&world, 5001, ANTEROOM_KEY), 1, "auto-looted");
}

/// Plains of Dion: interrupting a duelist calls every idle clansman in help
/// range onto the attacker — and only once per lizardman.
#[test]
fn plains_of_dion_calls_the_clan() {
    let (mut world, _db, _l) = combat_test_world();
    const SUPPLIER: i32 = 21104;
    let mut t = data::npc_data::default_template(SUPPLIER);
    t.clan_help_range = 1000;
    world.data.npc_data.insert_for_test(t);

    add_test_npc(&mut world, NPC_OID, SUPPLIER, "Monster", 40, 100, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, SUPPLIER, "Monster", 40, 300, 0, 0);
    add_test_npc(&mut world, NPC_OID + 2, SUPPLIER, "Monster", 40, 1300, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    quests::notify_attack(&mut world, 5001, NPC_OID, SUPPLIER, None, false, 1.0);
    assert!(
        hate_on(&world, NPC_OID + 1, 5001) > 0.0,
        "the idle clansman joins in"
    );
    assert_eq!(
        hate_on(&world, NPC_OID + 2, 5001),
        0.0,
        "1200 away is out of help range"
    );

    // The helper forgets him; a second blow does not call again.
    world
        .objects
        .get_component_mut::<AggroList>(&(NPC_OID + 1))
        .unwrap()
        .0
        .clear();
    quests::notify_attack(&mut world, 5001, NPC_OID, SUPPLIER, None, false, 1.0);
    assert_eq!(hate_on(&world, NPC_OID + 1, 5001), 0.0, "called only once");
}

/// Eilhalder von Hellmann: night spawns him, daybreak despawns him — unless
/// he is mid-fight, in which case the 30 s retry keeps checking.
#[test]
fn eilhalder_walks_at_night_and_vanishes_by_day() {
    let (mut world, _db, _l) = combat_test_world();
    use crate::game_loop::npc::area::{self, EILHALDER};
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(EILHALDER));

    area::eilhalder_on_day_night_change(&mut world, true);
    assert_eq!(npc_count(&mut world, EILHALDER), 1, "night: he walks");

    area::eilhalder_on_day_night_change(&mut world, false);
    assert_eq!(npc_count(&mut world, EILHALDER), 0, "day: gone");

    // Night again, but this time he is fighting at daybreak.
    area::eilhalder_on_day_night_change(&mut world, true);
    let oid = find_npc_object_id(&mut world, EILHALDER).unwrap();
    // `isInCombat()`: his AI is auto-attacking.
    world.objects.add_components(
        &oid,
        data::model::components::combat::AttackState {
            auto_attacking: true,
            ..Default::default()
        },
    );
    area::eilhalder_on_day_night_change(&mut world, false);
    assert_eq!(npc_count(&mut world, EILHALDER), 1, "fighting: he stays");

    // Fight over → the retry removes him.
    world
        .objects
        .get_component_mut::<data::model::components::combat::AttackState>(&oid)
        .unwrap()
        .auto_attacking = false;
    area::handle_eilhalder_despawn_retry(&mut world);
    assert_eq!(
        npc_count(&mut world, EILHALDER),
        0,
        "retry finishes the job"
    );
}

/// Hot Springs: each proc casts the disease one level above what the victim
/// already carries.
#[test]
fn hot_springs_disease_escalates_with_the_victims_level() {
    let (mut world, _db, _l) = combat_test_world();
    const ATROX: i32 = 21321;
    const MALARIA: i32 = 4554;
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(ATROX));
    for level in [1, 4] {
        let mut s = passive_clan_test_skill(MALARIA);
        s.level = level;
        s.magic_type = 1;
        s.operate_type = OperateType::Active;
        world.data.skill_data.insert_for_test(s);
    }
    add_test_npc(&mut world, NPC_OID, ATROX, "Monster", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    // First proc (malaria roll hits, type roll misses): level 1.
    world.force_roll(5);
    world.force_roll(50);
    quests::notify_attack(&mut world, 5001, NPC_OID, ATROX, None, false, 1.0);
    let cast = world
        .objects
        .get_component::<Casting>(&NPC_OID)
        .map(|c| (c.0.skill_id, c.0.skill_level));
    assert_eq!(cast, Some((MALARIA, 1)), "fresh victim gets level 1");

    // Victim already carries level 3 → the next proc casts level 4.
    world.objects.remove_component::<Casting>(&NPC_OID);
    let mut buffs = Buffs::default();
    buffs.0.push(model::skill::active_buff::ActiveBuff {
        skill_id: MALARIA,
        skill_level: 3,
        slot: model::skill::BuffSlot::Uncapped,
        ..test_buff()
    });
    world.objects.add_components(&5001, buffs);
    world.force_roll(5);
    world.force_roll(50);
    quests::notify_attack(&mut world, 5001, NPC_OID, ATROX, None, false, 1.0);
    let cast = world
        .objects
        .get_component::<Casting>(&NPC_OID)
        .map(|c| (c.0.skill_id, c.0.skill_level));
    assert_eq!(cast, Some((MALARIA, 4)), "level 3 victim gets level 4");
}

// ---------------------------------------------------------------------------
// Slice 3 — Den of Evil's Ragna Orcs
// ---------------------------------------------------------------------------

/// The Commander spawns his *named* escort groups: always Privates1, plus
/// one of Privates2/3 — never all three (the flattened-groups over-spawn).
#[test]
fn ragna_commander_picks_named_escort_groups() {
    let (mut world, _db, _l) = combat_test_world();
    const COMMANDER: i32 = 22694;
    let mut t = data::npc_data::default_template(COMMANDER);
    t.minions = vec![
        data::npc_data::MinionHolder {
            npc_id: 22695,
            count: 1,
            group: "Privates1".into(),
        },
        data::npc_data::MinionHolder {
            npc_id: 22693,
            count: 1,
            group: "Privates2".into(),
        },
        data::npc_data::MinionHolder {
            npc_id: 22697,
            count: 1,
            group: "Privates3".into(),
        },
    ];
    world.data.npc_data.insert_for_test(t);
    for id in [22695, 22693, 22697] {
        world
            .data
            .npc_data
            .insert_for_test(data::npc_data::default_template(id));
    }

    game_loop::npc::spawn::spawn_npc_at(&mut world, COMMANDER, 0, 0, 0, 0);
    let p1 = npc_count(&mut world, 22695);
    let extra = npc_count(&mut world, 22693) + npc_count(&mut world, 22697);
    assert_eq!(p1, 1, "Privates1 always comes out");
    assert_eq!(extra, 1, "exactly one of Privates2/Privates3 — not both");
}

/// The Frightened Ragna Orc's bribe: at low HP he promises 10M adena; ten
/// seconds later the jackpot roll pays out ten owned ground stacks and he
/// vanishes.
#[test]
fn frightened_orc_bribe_pays_out_and_he_vanishes() {
    let (mut world, _db, _l) = combat_test_world();
    const ORC: i32 = 18807;
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(ORC));
    add_test_npc(&mut world, NPC_OID, ORC, "Monster", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    // First hit: he starts whimpering (script value 1).
    quests::notify_attack(&mut world, 5001, NPC_OID, ORC, None, false, 1.0);
    // Low HP + second hit: the bribe (script value 2) and the 10 s reward.
    world
        .objects
        .get_component_mut::<Vitals>(&NPC_OID)
        .unwrap()
        .cur_hp = 1.0;
    quests::notify_attack(&mut world, 5001, NPC_OID, ORC, None, false, 1.0);

    // Jackpot roll (10-in-100 000) + message coin flip.
    world.force_roll(5);
    world.force_roll(0);
    advance_ticks(&mut world, 101);
    let mut stacks = 0;
    let mut total = 0i64;
    world
        .objects
        .for_each_mut::<&model::components::commerce::GroundItem>(|g| {
            // `npc.dropItem(player, …)`: each stack is locked to the briber
            // (`DropProtection`; the loot owner is only set with AutoLoot off).
            if g.item_id == 57 && g.protect_owner == 5001 {
                stacks += 1;
                total += g.count;
            }
        });
    assert_eq!(stacks, 10, "ten separate adena stacks");
    assert_eq!(total, 10_000_000, "the promised ten million");

    // The 1 s despawn: he keeps his word and disappears.
    advance_ticks(&mut world, 15);
    assert_eq!(npc_count(&mut world, ORC), 0, "gone as promised");
}

fn give_test_item(world: &mut World, player: i32, item_id: i32, count: i64) {
    let World { data, objects, .. } = world;
    objects
        .get_component_mut::<Inventory>(&player)
        .unwrap()
        .add_item(&data.item_data, 8_100_000 + item_id, item_id, count);
}

// ---------------------------------------------------------------------------
// Slice 5 — Forge of the Gods
// ---------------------------------------------------------------------------

/// A hot kill streak in the upper forge erupts a Newborn Lavasaurus onto
/// the killer; the 15 s refresh beat cools the streak back down.
#[test]
fn forge_kill_streak_erupts_a_lavasaurus_and_refresh_cools_it() {
    let (mut world, _db, _l) = combat_test_world();
    const WORKER: i32 = 22634;
    const NEWBORN: i32 = 18799;
    for id in [WORKER, NEWBORN] {
        world
            .data
            .npc_data
            .insert_for_test(data::npc_data::default_template(id));
    }
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    // Place ALL fixtures before any eruption: `add_test_npc` advances the
    // runtime allocator past its oid, so a fixture added *after* a runtime
    // spawn can land exactly on it and clobber it (the fixture/allocator
    // collision, third sighting).
    let w = |i: i32| NPC_OID + 500 + i;
    for i in 0..4 {
        add_test_npc(&mut world, w(i), WORKER, "Monster", 40, 100, 0, 0);
    }
    // Kills 1 and 2: under MOBCOUNT_BONUS_MIN, nothing erupts even on a
    // lucky roll.
    for i in 0..2 {
        world.force_roll(5);
        quests::notify_kill(&mut world, 5001, w(i), WORKER, false);
    }
    assert_eq!(npc_count(&mut world, NEWBORN), 0, "streak too short");

    // Kill 3 with rand <= 20: the Newborn erupts, hating the killer.
    world.force_roll(5);
    quests::notify_kill(&mut world, 5001, w(2), WORKER, false);
    assert_eq!(npc_count(&mut world, NEWBORN), 1, "the forge answers");

    // The refresh beat resets the streak: the next lucky kill is kill #1.
    area::handle_fog_refresh(&mut world);
    world.force_roll(5);
    quests::notify_kill(&mut world, 5001, w(3), WORKER, false);
    assert_eq!(
        npc_count(&mut world, NEWBORN),
        1,
        "cooled: no second eruption"
    );
}

/// A lavasaurus that outlives its minute **dies** — Java's "suicide" event is
/// `doDie(null)`, not a despawn, so it plays the death animation and leaves a
/// corpse instead of blinking out in front of whoever was fighting it.
#[test]
fn an_expiring_lavasaurus_dies_rather_than_vanishing() {
    use data::model::components::stats::Vitals;

    let (mut world, _db, _l) = combat_test_world();
    const WORKER: i32 = 22634;
    const NEWBORN: i32 = 18799;
    for id in [WORKER, NEWBORN] {
        world
            .data
            .npc_data
            .insert_for_test(data::npc_data::default_template(id));
    }
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);
    let w = |i: i32| NPC_OID + 700 + i;
    for i in 0..3 {
        add_test_npc(&mut world, w(i), WORKER, "Monster", 40, 100, 0, 0);
    }
    for i in 0..3 {
        world.force_roll(5);
        quests::notify_kill(&mut world, 5001, w(i), WORKER, false);
    }
    let beast = find_npc_object_id(&mut world, NEWBORN).unwrap_or(0);
    assert_ne!(beast, 0, "the forge erupted");

    // Still alive well inside its minute.
    advance_world(&mut world, 300);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&beast)
            .is_some_and(|v| !v.dead),
        "not yet"
    );

    // Just past 60 s it is dead — present as a corpse, not simply gone.
    // Asserting "dead" rather than "absent" is the whole point: a despawn
    // would also make it absent, so absence proves nothing. The window is
    // tight on purpose — wait much longer and the corpse decays, which looks
    // exactly like the despawn this is meant to rule out.
    advance_world(&mut world, 305);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&beast)
            .is_some_and(|v| v.dead),
        "the lavasaurus dies on expiry, and the corpse is still there to see"
    );
}

// ---------------------------------------------------------------------------
// Slice 6 — the Beast Farm (`ai/areas/BeastFarm/BeastFarm`)
// ---------------------------------------------------------------------------

const BABY_KOOKABURRA: i32 = 18873;
const KOOKABURRA_GOLD_1: i32 = 18874;
const KOOKABURRA_GOLD_2: i32 = 18876;
const KOOKABURRA_TOP: i32 = 18878;
const TAMED_KOOKABURRA: i32 = 18869;
const SKILL_GOLDEN_SPICE: i32 = 9049;
const SKILL_CRYSTAL_SPICE: i32 = 9050;
const GOLDEN_SPICE: i32 = 15474;

/// A world with the kookaburra line registered and `npc_id` beside player
/// 5001.
fn beast_farm_world(npc_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = combat_test_world();
    for id in [
        BABY_KOOKABURRA,
        KOOKABURRA_GOLD_1,
        18875,
        KOOKABURRA_GOLD_2,
        KOOKABURRA_TOP,
        TAMED_KOOKABURRA,
    ] {
        world
            .data
            .npc_data
            .insert_for_test(data::npc_data::default_template(id));
    }
    add_test_npc(&mut world, NPC_OID + 900, npc_id, "Monster", 40, 100, 0, 0);
    let rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);
    (world, rx)
}

fn feed(world: &mut World, player: i32, beast: i32, skill: i32) {
    let npc_id = crate::game_loop::npc::npc_id_of(world, beast).unwrap();
    quests::notify_skill_see(world, player, beast, npc_id, skill, 1, &[beast], false);
}

/// Golden spice on a baby grows it (the first stage always grows), and the
/// grown animal turns on its feeder. Crystal spice on the golden line is
/// eaten without effect, and a cast that did not target the animal is
/// ignored.
#[test]
fn spice_grows_the_baby_and_the_wrong_spice_does_not() {
    let (mut world, _rx) = beast_farm_world(BABY_KOOKABURRA);

    quests::notify_skill_see(
        &mut world,
        5001,
        NPC_OID + 900,
        BABY_KOOKABURRA,
        SKILL_GOLDEN_SPICE,
        1,
        &[5001],
        false,
    );
    assert_eq!(npc_count(&mut world, BABY_KOOKABURRA), 1, "not a target");

    world.force_roll(0); // 0 < 100
    feed(&mut world, 5001, NPC_OID + 900, SKILL_GOLDEN_SPICE);
    assert_eq!(
        npc_count(&mut world, BABY_KOOKABURRA),
        0,
        "the baby grew up"
    );
    let grown = find_npc_object_id(&mut world, KOOKABURRA_GOLD_1).expect("stage one");
    assert_eq!(
        world
            .objects
            .get_component::<model::npc::Npc>(&grown)
            .and_then(|n| n.vars.get("feeder").copied()),
        Some(5001),
        "raised by 5001"
    );
    assert_eq!(
        crate::game_loop::combat::target::current(&world, 5001),
        Some(grown),
        "the feeder targets it"
    );

    feed(&mut world, 5001, grown, SKILL_CRYSTAL_SPICE);
    assert_eq!(
        npc_count(&mut world, KOOKABURRA_GOLD_1),
        1,
        "crystal does nothing"
    );
}

/// F23: another player's spice on someone's raised animal is eaten without
/// effect, even on a roll that would grow it.
#[test]
fn a_raised_animal_grows_only_for_its_feeder() {
    let (mut world, _rx) = beast_farm_world(KOOKABURRA_GOLD_1);
    let _rx2 = ingame_player(&mut world, 2, 5002, 60, 10, 0);
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&(NPC_OID + 900))
        .unwrap()
        .vars
        .insert("feeder".into(), 5001);

    world.force_roll(0); // 0 < 40
    feed(&mut world, 5002, NPC_OID + 900, SKILL_GOLDEN_SPICE);
    assert_eq!(npc_count(&mut world, KOOKABURRA_GOLD_1), 1, "not for 5002");

    world.clear_forced_rolls();
    world.force_roll(0);
    feed(&mut world, 5001, NPC_OID + 900, SKILL_GOLDEN_SPICE);
    assert_eq!(npc_count(&mut world, KOOKABURRA_GOLD_2), 1, "but for 5001");
}

/// The second stage tames on a 20% roll: the tamed kookaburra carries its
/// owner's name, follows them, and eats one golden spice a minute from their
/// bag, leaving when there is none.
#[test]
fn the_second_stage_tames_a_beast_that_eats_from_the_owners_bag() {
    let (mut world, _rx) = beast_farm_world(KOOKABURRA_GOLD_2);
    world.force_rolls([0, 0]); // tame roll 0 < 20, then the name pick
    feed(&mut world, 5001, NPC_OID + 900, SKILL_GOLDEN_SPICE);
    assert_eq!(
        npc_count(&mut world, KOOKABURRA_GOLD_2),
        0,
        "the wild one is gone"
    );
    let beast = find_npc_object_id(&mut world, TAMED_KOOKABURRA).expect("tamed");
    let t = *world
        .objects
        .get_component::<model::components::summons::TamedBeastOf>(&beast)
        .unwrap();
    assert_eq!((t.owner, t.food_item), (5001, GOLDEN_SPICE));
    let npc = world
        .objects
        .get_component::<model::npc::Npc>(&beast)
        .unwrap();
    assert!(npc.show_summon_animation);
    assert_eq!(
        npc.title_override.as_deref(),
        world
            .objects
            .get_component::<Player>(&5001)
            .map(|p| p.name.as_str())
    );

    give_test_item(&mut world, 5001, GOLDEN_SPICE, 1);
    crate::game_loop::servitor::tamed_beast::handle_duration(&mut world, beast);
    assert_eq!(item_count(&world, 5001, GOLDEN_SPICE), 0, "one spice eaten");
    assert_eq!(npc_count(&mut world, TAMED_KOOKABURRA), 1, "and it stays");

    crate::game_loop::servitor::tamed_beast::handle_duration(&mut world, beast);
    assert_eq!(
        npc_count(&mut world, TAMED_KOOKABURRA),
        0,
        "no spice, it leaves"
    );
}

/// `Player.onTeleported`: "Trained beast is lost after teleport".
#[test]
fn a_teleport_loses_the_tamed_beast() {
    let (mut world, _rx) = beast_farm_world(KOOKABURRA_GOLD_2);
    world.force_rolls([0, 0]);
    feed(&mut world, 5001, NPC_OID + 900, SKILL_GOLDEN_SPICE);
    world.clear_forced_rolls();
    assert_eq!(npc_count(&mut world, TAMED_KOOKABURRA), 1);
    crate::game_loop::combat::death::restart::teleport_player(&mut world, 5001, 5000, 5000, 0);
    game_loop::death::handle_appearing(&mut world, 1);
    assert_eq!(npc_count(&mut world, TAMED_KOOKABURRA), 0);
}

/// A fully grown animal spits the spice out at the feeder's feet.
#[test]
fn a_grown_animal_spits_the_spice_out() {
    let (mut world, mut rx) = beast_farm_world(KOOKABURRA_TOP);
    drain(&mut rx);
    feed(&mut world, 5001, NPC_OID + 900, SKILL_GOLDEN_SPICE);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| contains_utf16(p, "The beast spit out the feed instead of eating it.")),
        "the message"
    );
    assert_eq!(npc_count(&mut world, KOOKABURRA_TOP), 1);
}

// ---------------------------------------------------------------------------
// Slice 7 — Primeval Isle (the aggro-enter / spell-finished hooks)
// ---------------------------------------------------------------------------

fn trex_template() -> data::npc_data::NpcTemplate {
    let mut t = data::npc_data::default_template(22215);
    t.type_name = "Monster".into();
    t.level = 76;
    t.base_hp_max = 50_000.0;
    t.is_aggressive = true;
    t.aggro_range = 450;
    t.collision_radius = 10.0;
    t
}

/// A wanderer entering the Tyrannosaurus's range triggers the curiosity
/// pause (the new aggro-range-enter hook), and only after the 6 s
/// `TREX_ATTACK` does it charge.
#[test]
fn trex_sizes_you_up_before_charging() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.npc_data.insert_for_test(trex_template());
    let mut stun = passive_clan_test_skill(5120);
    stun.operate_type = OperateType::Active;
    world.data.skill_data.insert_for_test(stun);
    add_test_npc(&mut world, NPC_OID + 700, 22215, "Monster", 76, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 200, 0, 0);

    // The scan warms up (global_aggro -10 → 0) and notices the player: the
    // curiosity gate trips instead of an immediate charge.
    advance_world(&mut world, 130);
    let sv = world
        .objects
        .get_component::<model::npc::Npc>(&(NPC_OID + 700))
        .unwrap()
        .script_value;
    assert_eq!(sv, 1, "noticed — and paused, not charging");

    // Six seconds later the sizing-up ends: state resets and he commits.
    advance_world(&mut world, 100);
    let (sv, hate) = {
        let n = world
            .objects
            .get_component::<model::npc::Npc>(&(NPC_OID + 700))
            .unwrap();
        let h = world
            .objects
            .get_component::<AggroList>(&(NPC_OID + 700))
            .and_then(|a| a.0.get(&5001).map(|i| i.hate))
            .unwrap_or(0.0);
        (n.script_value, h)
    };
    assert_eq!(sv, 0, "the pause is over");
    assert!(hate > 0.0, "and the charge is on");
}

/// The spell-finished hook: a Berserk that lands under 60% HP locks the
/// ladder (script value 3) and slams 555 hate onto the most hated.
#[test]
fn trex_berserk_locks_the_ladder() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.npc_data.insert_for_test(trex_template());
    add_test_npc(&mut world, NPC_OID + 700, 22215, "Monster", 76, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 200, 0, 0);
    {
        let v = world
            .objects
            .get_component_mut::<Vitals>(&(NPC_OID + 700))
            .unwrap();
        v.cur_hp = v.max_hp as f64 * 0.4;
    }
    let mut aggro = AggroList::default();
    aggro.0.insert(
        5001,
        model::npc::AggroInfo {
            hate: 100.0,
            damage: 0.0,
        },
    );
    world.objects.add_components(&(NPC_OID + 700), aggro);

    quests::notify_spell_finished(&mut world, NPC_OID + 700, 22215, 5087, NPC_OID + 700);
    let n = world
        .objects
        .get_component::<model::npc::Npc>(&(NPC_OID + 700))
        .unwrap();
    assert_eq!(n.script_value, 3, "ladder locked");
    // The +555 lands, then `seed_attack` (the port's addAttackPlayerDesire)
    // stacks its own attack-desire hate on top — the floor is what matters.
    let hate = world
        .objects
        .get_component::<AggroList>(&(NPC_OID + 700))
        .unwrap()
        .0[&5001]
        .hate;
    assert!(hate >= 655.0, "hate slammed on the most hated ({hate})");
}

/// Striking an Ancient Egg wakes the jungle — nearby monsters coin-flip
/// onto the striker.
#[test]
fn ancient_egg_wakes_the_jungle() {
    let (mut world, _db, _l) = combat_test_world();
    const EGG: i32 = 18344;
    // `forEachVisibleObjectInRange(npc, Attackable.class, 500)`: the
    // raptors must be monsters by template, not only by the spawn's label.
    for id in [EGG, 22198] {
        let mut t = data::npc_data::default_template(id);
        t.type_name = "Monster".into();
        world.data.npc_data.insert_for_test(t);
    }
    add_test_npc(&mut world, NPC_OID + 700, EGG, "Monster", 40, 100, 0, 0);
    add_test_npc(&mut world, NPC_OID + 701, 22198, "Monster", 40, 300, 0, 0);
    add_test_npc(&mut world, NPC_OID + 702, 22198, "Monster", 40, 5000, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    // 80% roll hits; the one near raptor flips heads, the far one is out of
    // range entirely.
    world.force_roll(10);
    world.force_roll(0);
    quests::notify_attack(&mut world, 5001, NPC_OID + 700, EGG, None, false, 1.0);
    let hates = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<AggroList>(&oid)
            .is_some_and(|a| a.0.contains_key(&5001))
    };
    assert!(hates(&world, NPC_OID + 701), "the jungle answers");
    assert!(!hates(&world, NPC_OID + 702), "but not from a screen away");
}

/// Sprigants cast their trap on a 15 s cycle that starts at the spawn and
/// ends with their death.
#[test]
fn sprigant_casts_its_trap() {
    let (mut world, _db, _l) = combat_test_world();
    const SPRIGANT: i32 = 18345;
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(SPRIGANT));
    let mut trap = passive_clan_test_skill(5085);
    trap.operate_type = OperateType::Active;
    trap.hit_time = 1000;
    world.data.skill_data.insert_for_test(trap);
    let sprigant =
        game_loop::npc::spawn::spawn_npc_at(&mut world, SPRIGANT, 100, 0, 0, 0).expect("spawned");
    let casting = |world: &World| {
        world
            .objects
            .get_component::<Casting>(&sprigant)
            .map(|c| c.0.skill_id)
    };

    for round in 1..=2 {
        advance_ticks(&mut world, 149);
        assert_eq!(casting(&world), None, "round {round}: not before 15 s");
        advance_ticks(&mut world, 1);
        assert_eq!(casting(&world), Some(5085), "round {round}: the trap fires");
    }

    advance_ticks(&mut world, 100);
    mark_dead(&mut world, sprigant);
    advance_ticks(&mut world, 50);
    assert_eq!(casting(&world), None, "a dead one casts no more");
}

// ---------------------------------------------------------------------------
// Slice 8 — Four Sepulchers
// ---------------------------------------------------------------------------

/// The hall coordinates the test zone must cover (sepulcher 1).
pub(super) const FS_HALL: (i32, i32) = (182000, -85500);

pub(super) fn fs_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    // Sepulcher 1's script zone, generously covering the whole hall strip.
    world.data.zone_data.insert(data::zone_data::Zone {
        id: 200221,
        name: "royal_rush_script_1".into(),
        kind: data::zone_data::ZoneKind::Script,
        territory: Territory {
            form: data::spawn_data::ZoneForm::Cuboid {
                x1: 179000,
                x2: 192000,
                y1: -87000,
                y2: -84000,
            },
            min_z: -8000,
            max_z: -6000,
        },
        castle_id: 0,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        sayune_shut: false,
        rules: Default::default(),
        teleport: None,
    });
    for id in [
        crate::game_loop::activities::four_sepulchers::CONQUEROR_MANAGER,
        crate::game_loop::activities::four_sepulchers::MYSTERIOUS_CHEST,
        crate::game_loop::activities::four_sepulchers::KEY_CHEST,
        crate::game_loop::activities::four_sepulchers::TELEPORTER,
        18120, // wave rewarder
        25346, // Conqueror boss
    ] {
        world
            .data
            .npc_data
            .insert_for_test(data::npc_data::default_template(id));
    }
    // A one-row wave table for sepulcher 1: wave 2 spawns one rewarder.
    world
        .data
        .four_sepulchers
        .insert_for_test(data::four_sepulchers_data::FsSpawn {
            sepulcher: 1,
            wave: 2,
            npc_id: 18120,
            x: FS_HALL.0,
            y: FS_HALL.1,
            z: -7218,
            heading: 0,
        });
    (world, db, l)
}

pub(super) fn fs_party(world: &mut World, oids: [i32; 4]) -> Vec<UnboundedReceiver<bytes::Bytes>> {
    let mut rxs = Vec::new();
    for (i, oid) in oids.into_iter().enumerate() {
        rxs.push(ingame_player(
            world,
            10 + i as u32,
            oid,
            100 + i as i32 * 30,
            0,
            0,
        ));
        let mut quests = model::components::social::Quests::default();
        quests.0.insert(
            "Q00620_FourGoblets".into(),
            model::quest::QuestState {
                state: model::quest::state::STARTED,
                vars: Default::default(),
            },
        );
        world.objects.add_components(&oid, quests);
        world.objects.add_components(&oid, PartyRef(77));
        give_test_item(
            world,
            oid,
            crate::game_loop::activities::four_sepulchers::ENTRANCE_PASS,
            1,
        );
    }
    let mut party = model::party::Party::new(oids[0], LootRule::FindersKeepers, 1);
    party.members = oids.to_vec();
    world.parties.insert(77, party);
    rxs
}

/// The admission ritual: a 4-player party with passes and the quest gets
/// teleported into the hall at five to the hour, passes collected, used
/// passes issued; the chest on the hour and the 50-minute bell are armed.
#[test]
fn four_sepulchers_admission_and_first_wave() {
    use crate::game_loop::activities::four_sepulchers as fs;
    let (mut world, _db, _l) = fs_world();
    add_test_npc(
        &mut world,
        NPC_OID + 800,
        fs::CONQUEROR_MANAGER,
        "Folk",
        70,
        130,
        0,
        0,
    );
    let _rxs = fs_party(&mut world, [5001, 5002, 5003, 5004]);

    // 12:55 on some day: the entry minute.
    let five_to = 470_000 * 3_600_000 + 55 * 60_000;
    match fs::try_enter(&mut world, NPC_OID + 800, 5001, five_to) {
        fs::EnterOutcome::Ok => {}
        _ => panic!("the ritual should admit them"),
    }
    for oid in [5001, 5002, 5003, 5004] {
        let pos = world.objects.get_component::<Position>(&oid).unwrap();
        assert!(pos.x > 179000, "teleported into the hall");
        assert_eq!(
            item_count(&world, oid, fs::ENTRANCE_PASS),
            0,
            "pass collected"
        );
        assert_eq!(
            item_count(&world, oid, fs::USED_PASS),
            1,
            "used pass issued"
        );
    }
    // Re-entry is barred while the window runs.
    match fs::try_enter(&mut world, NPC_OID + 800, 5001, five_to) {
        fs::EnterOutcome::Full | fs::EnterOutcome::NotTime => {}
        _ => panic!("second entry must be refused"),
    }

    // The chest appears on the hour...
    advance_ticks(&mut world, 5 * 60 * 10 + 5);
    assert_eq!(npc_count(&mut world, fs::MYSTERIOUS_CHEST), 1, "chest up");

    // ...the party opens it: wave 1 has no rows in this fixture, so advance
    // progress manually to wave 2 and pour it.
    world.four_sepulchers.progress[0] = 2;
    fs::spawn_next_wave(&mut world, 1);
    assert_eq!(npc_count(&mut world, 18120), 1, "wave 2 spawned");

    // Clearing the wave pays a key chest at the last corpse.
    let mob = find_npc_object_id(&mut world, 18120).unwrap_or(0);
    world
        .objects
        .get_component_mut::<Vitals>(&mob)
        .unwrap()
        .dead = true;
    // One in two the key chest comes (`getRandomBoolean()`); pin it.
    world.force_rolls([1]);
    fs::handle_wave_check(&mut world, 1);
    assert_eq!(
        npc_count(&mut world, fs::KEY_CHEST),
        1,
        "key chest paid out"
    );
}

/// The boss falls: every partied goblet-quester nearby gets the hall's
/// goblet, and the exit teleporter rises from the corpse.
#[test]
fn four_sepulchers_boss_pays_goblets() {
    use crate::game_loop::activities::four_sepulchers as fs;
    let (mut world, _db, _l) = fs_world();
    let _rxs = fs_party(&mut world, [5001, 5002, 5003, 5004]);
    // Stand the party in the hall.
    for oid in [5001, 5002, 5003, 5004] {
        let p = world.objects.get_component_mut::<Position>(&oid).unwrap();
        p.x = FS_HALL.0;
        p.y = FS_HALL.1;
        p.z = -7218;
    }
    add_test_npc(
        &mut world,
        NPC_OID + 801,
        25346,
        "RaidBoss",
        80,
        FS_HALL.0,
        FS_HALL.1,
        -7218,
    );

    quests::notify_kill(&mut world, 5001, NPC_OID + 801, 25346, false);
    for oid in [5001, 5002, 5003, 5004] {
        assert_eq!(item_count(&world, oid, 7256), 1, "sepulcher 1 goblet");
    }
    assert_eq!(
        npc_count(&mut world, fs::TELEPORTER),
        1,
        "exit teleporter up"
    );
}

/// `FourSepulchers.xml`, as the Java script's own reader takes it: one row per
/// `<spawn>`, each number from its own attribute. A missing file is an empty
/// table.
#[test]
fn four_sepulchers_spawn_rows_are_read_by_attribute() {
    use data::four_sepulchers_data::FourSepulchersData;
    let xml = r#"<list>
        <spawn sepulcherId="1" wave="2" npcId="18120" x="3" y="-4" z="-5" heading="6" />
        <!-- <spawn sepulcherId="9" wave="9" npcId="9" x="9" y="9" z="9" heading="9" /> -->
        <spawn sepulcherId="4" wave="7" npcId="18121" x="30" y="40" z="50"></spawn>
    </list>"#;
    let rows = |files: &[(&str, &str)]| -> Vec<[i32; 7]> {
        super::misc_tests::with_datapack_root("sepulchers", files, FourSepulchersData::load_from)
            .spawns
            .iter()
            .map(|s| [s.sepulcher, s.wave, s.npc_id, s.x, s.y, s.z, s.heading])
            .collect()
    };
    assert_eq!(
        rows(&[(
            "data/scripts/ai/areas/ImperialTomb/FourSepulchers/FourSepulchers.xml",
            xml
        )]),
        [[1, 2, 18120, 3, -4, -5, 6], [4, 7, 18121, 30, 40, 50, 0]]
    );
    assert!(rows(&[]).is_empty(), "no file");
}

#[test]
fn creature_see_spooks_the_ornithomimus_once() {
    let (mut world, _db, _l) = combat_test_world();
    let mut t = data::npc_data::default_template(22742);
    t.type_name = "Monster".into();
    t.level = 75;
    t.aggro_range = 500;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC_OID + 700, 22742, "Monster", 75, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 0, 0, 0);

    quests::handle_creature_see_sweep(&mut world);
    let sv = |world: &World| {
        world
            .objects
            .get_component::<model::npc::Npc>(&(NPC_OID + 700))
            .unwrap()
            .script_value
    };
    assert_eq!(sv(&world), 1, "the Ornit spooked on first sight");
    assert!(
        world
            .objects
            .get_component::<Speeds>(&(NPC_OID + 700))
            .unwrap()
            .running,
        "and it runs"
    );

    // Same player, second sweep: already seen — the flee arm must not re-fire.
    if let Some(n) = world
        .objects
        .get_component_mut::<model::npc::Npc>(&(NPC_OID + 700))
    {
        n.script_value = 0;
    }
    quests::handle_creature_see_sweep(&mut world);
    assert_eq!(sv(&world), 0, "a creature is only ever seen once");
}

/// A Tyrannosaurus sighting a herbivore hunts it — the charge is seeded on
/// the prey, not on any player.
#[test]
fn trex_hunts_a_herbivore_on_sight() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.npc_data.insert_for_test(trex_template());
    register_npc(&mut world, 22202, "Monster", 74);
    add_test_npc(&mut world, NPC_OID + 700, 22215, "Monster", 76, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID + 701, 22202, "Monster", 74, 200, 0, 0);
    // `updateSeenCreatures` runs only in an active region: a player is
    // around, out of the Trex's sight.
    let _rx = ingame_player(&mut world, 1, 3001, 0, 1900, 0);

    quests::handle_creature_see_sweep(&mut world);
    assert!(
        world
            .objects
            .get_component::<AggroList>(&(NPC_OID + 700))
            .is_some_and(|a| a.0.contains_key(&(NPC_OID + 701))),
        "the Trex charges the herbivore"
    );
}

/// The ordinary dinosaurs' parameter block on attack: the HP band writes
/// `SKILL_MULTIPLER`, and dropping under 30% pops the one-shot self range
/// buff (aggro cleared, most hated re-seeded).
#[test]
fn dinosaur_low_hp_pops_the_selfbuff_once() {
    let (mut world, _db, _l) = combat_test_world();
    let mut t = data::npc_data::default_template(22198);
    t.type_name = "Monster".into();
    t.level = 75;
    t.base_hp_max = 1000.0;
    t.ai_params
        .insert("ProbPhysicalSpecial1".into(), "10".into());
    t.ai_params
        .insert("ProbPhysicalSpecial2".into(), "20".into());
    t.ai_skill_params.insert("SelfRangeBuff1".into(), (5079, 1));
    t.ai_skill_params
        .insert("PhysicalSpecial1".into(), (5081, 2));
    t.ai_skill_params
        .insert("PhysicalSpecial2".into(), (5082, 2));
    world.data.npc_data.insert_for_test(t);
    let mut buff = passive_clan_test_skill(5079);
    buff.operate_type = OperateType::Active;
    world.data.skill_data.insert_for_test(buff);
    add_test_npc(&mut world, NPC_OID + 700, 22198, "Monster", 75, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&(NPC_OID + 700)) {
        v.max_hp = 1000;
        v.cur_hp = 250.0; // 25% — under both bands
    }
    // Seed some hate so `getMostHated` resolves to the striker.
    ai::seed_attack(&mut world, NPC_OID + 700, 5001);

    // Both specials miss their rolls (99 > prob × 2).
    world.force_roll(99);
    world.force_roll(99);
    quests::notify_attack(&mut world, 5001, NPC_OID + 700, 22198, None, false, 1.0);

    let var = |world: &World, name: &str| {
        world
            .objects
            .get_component::<model::npc::Npc>(&(NPC_OID + 700))
            .and_then(|n| n.vars.get(name).copied())
            .unwrap_or(0)
    };
    assert_eq!(
        var(&world, "SKILL_MULTIPLER"),
        2,
        "under 50% doubles the odds"
    );
    assert_eq!(var(&world, "SELFBUFF_USED"), 1, "the self buff popped");

    // A second hit must not re-pop the one-shot buff (no specials roll either
    // — Java only rolls them on the hit that popped the buff).
    quests::notify_attack(&mut world, 5001, NPC_OID + 700, 22198, None, false, 1.0);
    assert_eq!(var(&world, "SELFBUFF_USED"), 1);
}

/// Taming gives Bring Up With Love (20) its 5% chance at a Jewel of
/// Innocence, which moves the quest on.
#[test]
fn taming_gives_bring_up_with_love_its_jewel() {
    const Q20: &str = "Q00020_BringUpWithLove";
    const JEWEL: i32 = 15533;
    for (jewel_roll, jewels, cond) in [(5, 0, "1"), (4, 1, "2")] {
        let (mut world, _rx) = beast_farm_world(KOOKABURRA_GOLD_2);
        let mut quests = model::components::social::Quests::default();
        let qs = quests.0.entry(Q20.to_string()).or_default();
        qs.state = model::quest::state::STARTED;
        qs.vars.insert("cond".into(), "1".into());
        world.objects.add_components(&5001, quests);
        add_quest_items(&mut world, &[(JEWEL, "Jewel of Innocence", true)]);
        world.force_rolls([0, 0, jewel_roll]); // tame, name, jewel
        feed(&mut world, 5001, NPC_OID + 900, SKILL_GOLDEN_SPICE);
        assert!(find_npc_object_id(&mut world, TAMED_KOOKABURRA).is_some());
        assert_eq!(item_count(&world, 5001, JEWEL), jewels, "roll {jewel_roll}");
        let quests = world
            .objects
            .get_component::<model::components::social::Quests>(&5001)
            .unwrap();
        assert_eq!(
            quests.0[Q20].vars.get("cond").map(String::as_str),
            Some(cond)
        );
    }
}
