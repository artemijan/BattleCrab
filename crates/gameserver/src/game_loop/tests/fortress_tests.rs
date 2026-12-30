//! Fortresses and their sieges (R20), on the real NPCs, zones and seed rows.

use super::*;
use crate::game_loop::fort::{self, FortTimer, Registration};
use crate::game_loop::items::ground_items;
use crate::game_loop::npc::death::npc_do_die;
use data::model::castle::CastleFunc;
use data::model::fort::{COMBAT_FLAG, Fort, FortGuard, FortRole};
use data::model::siege::SiegeSpawn;
use db::DbCommand;
use network::server_packets::sm_ids;

const ADENA: i32 = 57;
/// Shanty: three barracks, sworn to Gludio alone.
const SHANTY: i32 = 101;
/// Southern: four commanders and five barracks.
const SOUTHERN: i32 = 102;
const LEADER: i32 = 7401;
const OWNER: i32 = 7402;
const ATTACKERS: i32 = 500;
const OWNERS: i32 = 501;
/// Shanty's flagpole.
const POLE: (i32, i32, i32) = (-52761, 156493, -1071);
const FAR_AWAY: (i32, i32, i32) = (83_400, 148_000, -3_400);

/// The `fort_spawnlist` and `fort_siege_guards` rows the migration seeds.
fn seeded_fort(id: i32, name: &str, fort_type: i32) -> Fort {
    let rows = |csv: &'static str| {
        csv.lines()
            .skip(1)
            .map(|l| l.split(',').map(|v| v.parse().unwrap()).collect())
            .filter(move |r: &Vec<i32>| r[0] == id)
    };
    let spawn = |r: &[i32]| SiegeSpawn {
        npc_id: r[1],
        x: r[2],
        y: r[3],
        z: r[4],
        heading: r[5],
    };
    let mut fort = Fort {
        id,
        name: name.into(),
        fort_type,
        ..Default::default()
    };
    for r in rows(include_str!(
        "../../../../migration/src/seed/fort_spawnlist.csv"
    )) {
        match r[6] {
            0 => fort.spawns.residents.push(spawn(&r)),
            1 => fort.spawns.commanders.push(spawn(&r)),
            2 => fort.spawns.merchants.push(spawn(&r)),
            _ => fort.spawns.envoys.push((spawn(&r), r[7])),
        }
    }
    for r in rows(include_str!(
        "../../../../migration/src/seed/fort_siege_guards.csv"
    )) {
        fort.spawns.guards.push(FortGuard {
            spawn: spawn(&r),
            respawn_delay: r[6],
        });
    }
    fort
}

struct Scene {
    world: World,
    db: db::CmdRx,
    leader: UnboundedReceiver<bytes::Bytes>,
    owner: UnboundedReceiver<bytes::Bytes>,
}

fn join(world: &mut World, oid: i32, clan: i32) {
    let mut row = test_clan(clan, oid);
    row.members.push(clan_leader(oid));
    world.clans.insert(clan, row);
    let p = world.objects.get_component_mut::<Player>(&oid).unwrap();
    p.clan_id = clan;
}

/// Two clan leaders far from the two fortresses, which nobody holds.
fn scene() -> Scene {
    let (mut world, db, _) = quest_test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x3000_0000..0x3000_1000;
    crate::game_loop::npc::doors::spawn_doors(&mut world);
    crate::game_loop::space::static_objects::spawn_static_objects(&mut world);
    let leader = ingame_player(&mut world, 1, LEADER, FAR_AWAY.0, FAR_AWAY.1, FAR_AWAY.2);
    let owner = ingame_player(&mut world, 2, OWNER, FAR_AWAY.0, FAR_AWAY.1, FAR_AWAY.2);
    join(&mut world, LEADER, ATTACKERS);
    join(&mut world, OWNER, OWNERS);
    world.castles = vec![castle_row(1, "Gludio")];
    fort::load(
        &mut world,
        vec![
            seeded_fort(SHANTY, "Shanty", 0),
            seeded_fort(SOUTHERN, "Southern", 1),
        ],
        Vec::new(),
    );
    Scene {
        world,
        db,
        leader,
        owner,
    }
}

fn standing(world: &World, role: FortRole) -> Vec<i32> {
    world.forts[&SHANTY].standing(|r| r == role)
}

fn commanders(world: &World) -> Vec<i32> {
    world.forts[&SHANTY].standing(|r| matches!(r, FortRole::Commander(_)))
}

fn attack(world: &mut World) {
    assert_eq!(
        fort::register(world, LEADER, SHANTY, false),
        Registration::Done
    );
    fort::start_siege(world, SHANTY);
    assert!(crate::game_loop::fort::is_under_siege(world, SHANTY));
}

fn take_the_barracks(world: &mut World) {
    for oid in commanders(world) {
        npc_do_die(world, oid, LEADER);
    }
}

fn stand(world: &mut World, oid: i32, at: (i32, i32, i32)) {
    let p = world.objects.get_component_mut::<Position>(&oid).unwrap();
    (p.x, p.y, p.z) = at;
    zones::revalidate_zone(world, oid, true);
}

fn fee(world: &mut World, adena: i64) {
    give_item(world, LEADER, 0x2000_0001, ADENA, adena);
}

fn own(world: &mut World, clan: i32) {
    assert!(fort::set_owner(world, SHANTY, clan, false));
}

/// `Fort.load`: whoever lives in a fortress is there from the boot, the
/// garrison waits for a battle. Only a fortress a living clan holds flies its
/// flag, and only while that clan is undecided do the lords' envoys wait.
#[test]
fn a_fortress_stands_with_its_people_and_its_pole() {
    use data::model::fort::{STATE_INDEPENDENT, STATE_UNDECIDED};
    use data::model::static_object::StaticObj;
    use data::static_object_data::StaticObjectTemplate;
    const NPC: i32 = 81_001;
    /// Castles: one with a lord, one without.
    const HELD: i32 = 1;
    const LORDLESS: i32 = 2;

    // The fortress after a boot with this owner and state: how many of each
    // role stand, and whether the flag is up.
    let boot = |owner_id: i32, state: i32| {
        let (mut world, _db, _l) = quest_test_world();
        for n in 0..7 {
            register_npc_kind(&mut world, NPC + n, "Folk");
        }
        let object = |id: i32, kind: i32, name: &str| StaticObjectTemplate {
            id,
            name: name.into(),
            kind,
            texture: "none".into(),
            map: (0, 0),
            x: id * 10,
            y: 0,
            z: 0,
        };
        // A flagpole is known by its kind and the fortress's name.
        world.data.static_object_data.objects = vec![
            object(1, 1, "Test Keep Chair"),
            object(2, 3, "Another Keep Flagpole"),
            object(3, 3, "Test Keep Flagpole"),
        ];
        crate::game_loop::space::static_objects::spawn_static_objects(&mut world);
        world.clans.insert(OWNERS, test_clan(OWNERS, OWNER));
        let mut lord = test_clan(ATTACKERS, LEADER);
        lord.castle_id = HELD;
        world.clans.insert(ATTACKERS, lord);

        let spawn = |n: i32| SiegeSpawn {
            npc_id: NPC + n,
            x: 100 * n,
            y: 0,
            z: 0,
            heading: 0,
        };
        let mut keep = Fort {
            id: SHANTY,
            name: "Test Keep".into(),
            owner_id,
            state,
            ..Default::default()
        };
        keep.spawns.residents = vec![spawn(0), spawn(1)];
        keep.spawns.commanders = vec![spawn(2)];
        keep.spawns.merchants = vec![spawn(3)];
        keep.spawns.envoys = vec![(spawn(4), HELD), (spawn(5), LORDLESS)];
        keep.spawns.guards = vec![FortGuard {
            spawn: spawn(6),
            respawn_delay: 60,
        }];
        fort::load(&mut world, vec![keep], Vec::new());

        let pole = fort::flagpole(&world, SHANTY).expect("the pole is found");
        let pole = world.objects.get_component::<StaticObj>(&pole).unwrap();
        assert_eq!(pole.static_id, 3);
        let people = [
            FortRole::Resident,
            FortRole::NpcCommander,
            FortRole::Merchant,
            FortRole::Envoy,
            FortRole::Guard,
        ]
        .map(|role| standing(&world, role).len());
        (people, pole.mesh == 1)
    };

    assert_eq!(
        boot(0, STATE_UNDECIDED),
        ([2, 1, 1, 0, 0], false),
        "nobody holds it, so nobody is courted"
    );
    assert_eq!(
        boot(OWNERS, STATE_UNDECIDED),
        ([2, 1, 1, 1, 0], true),
        "the envoy of the castle that has a lord"
    );
    assert_eq!(boot(OWNERS, STATE_INDEPENDENT), ([2, 1, 1, 0, 0], true));
    assert_eq!(
        boot(999, STATE_UNDECIDED),
        ([2, 1, 1, 0, 0], false),
        "the clan is gone"
    );
}

/// `Fort.isBorderFortress`: envoys of more than one castle come here.
#[test]
fn a_border_fortress_is_courted_by_more_than_one_castle() {
    let envoy = |castle: i32| {
        let spawn = SiegeSpawn {
            npc_id: 1,
            x: 0,
            y: 0,
            z: 0,
            heading: 0,
        };
        (spawn, castle)
    };
    let border = |castles: &[i32]| {
        let mut fort = Fort::default();
        fort.spawns.envoys = castles.iter().map(|&c| envoy(c)).collect();
        fort.is_border()
    };
    assert!(!border(&[]));
    assert!(!border(&[4, 4]), "two envoys of one castle");
    assert!(border(&[4, 4, 5]));
}

/// The first clan pays 250,000 and the battle begins an hour later; the
/// merchant is gone for the last ten minutes.
#[test]
fn an_hour_after_the_first_registration_the_battle_begins() {
    let mut s = scene();
    assert_eq!(
        fort::register(&mut s.world, LEADER, SHANTY, true),
        Registration::NotEnoughAdena
    );
    fee(&mut s.world, 300_000);
    assert_eq!(
        fort::register(&mut s.world, LEADER, SHANTY, true),
        Registration::Done
    );
    assert_eq!(
        crate::game_loop::character::inventory::adena(&s.world, LEADER),
        50_000
    );
    assert_eq!(
        fort::register(&mut s.world, LEADER, SHANTY, true),
        Registration::Already
    );
    assert!(s.world.forts[&SHANTY].siege_date > 0);

    advance_ticks(&mut s.world, 49 * 600);
    assert_eq!(standing(&s.world, FortRole::Merchant).len(), 1);
    advance_ticks(&mut s.world, 2 * 600);
    assert!(standing(&s.world, FortRole::Merchant).is_empty());
    assert!(!crate::game_loop::fort::is_under_siege(&s.world, SHANTY));
    advance_ticks(&mut s.world, 10 * 600);
    assert!(crate::game_loop::fort::is_under_siege(&s.world, SHANTY));
    assert_eq!(commanders(&s.world).len(), 3);
    assert_eq!(
        standing(&s.world, FortRole::Guard).len(),
        s.world.forts[&SHANTY].spawns.guards.len()
    );
    assert!(standing(&s.world, FortRole::NpcCommander).is_empty());
    let out = drain(&mut s.leader);
    assert!(has_sm(&out, sm_ids::THE_FORTRESS_BATTLE_S1_HAS_BEGUN));
}

/// F260: a battle called off in its last ten minutes brings the merchant back.
#[test]
fn a_battle_called_off_brings_the_merchant_back() {
    let mut s = scene();
    fee(&mut s.world, 300_000);
    fort::register(&mut s.world, LEADER, SHANTY, true);
    advance_ticks(&mut s.world, 55 * 600);
    assert!(standing(&s.world, FortRole::Merchant).is_empty());
    fort::remove_attacker(&mut s.world, SHANTY, ATTACKERS);
    assert_eq!(standing(&s.world, FortRole::Merchant).len(), 1);
    assert_eq!(s.world.forts[&SHANTY].siege_date, 0);
    advance_ticks(&mut s.world, 10 * 600);
    assert!(!crate::game_loop::fort::is_under_siege(&s.world, SHANTY));
}

/// One barracks taken starts ten minutes; not all taken, and they are back.
#[test]
fn the_barracks_come_back_unless_all_of_them_fall() {
    let mut s = scene();
    attack(&mut s.world);
    let first = commanders(&s.world)[0];
    npc_do_die(&mut s.world, first, LEADER);
    assert_eq!(s.world.forts[&SHANTY].commanders().len(), 2);
    assert!(
        s.world.forts[&SHANTY]
            .flags
            .iter()
            .all(|f| f.ground_oid == 0)
    );
    assert!(has_sm(
        &drain(&mut s.leader),
        sm_ids::THE_BARRACKS_HAVE_BEEN_SEIZED
    ));
    advance_ticks(&mut s.world, 10 * 600 + 5);
    assert_eq!(s.world.forts[&SHANTY].commanders().len(), 3);
    assert!(has_sm(
        &drain(&mut s.leader),
        sm_ids::THE_BARRACKS_FUNCTION_HAS_BEEN_RESTORED
    ));
}

/// The whole way: the barracks, the flag, the pole, the fortress.
#[test]
fn the_flag_on_the_pole_takes_the_fortress() {
    let mut s = scene();
    own(&mut s.world, OWNERS);
    attack(&mut s.world);
    assert!(s.world.sieges[&SHANTY].is_defender(OWNERS));
    take_the_barracks(&mut s.world);
    let flag = s.world.forts[&SHANTY].flags[0];
    assert_ne!(flag.ground_oid, 0, "the flags lie there");
    assert!(has_sm(
        &drain(&mut s.leader),
        sm_ids::ALL_BARRACKS_ARE_OCCUPIED
    ));

    // The owner's leader is no attacker.
    stand(&mut s.world, OWNER, (flag.x, flag.y, flag.z));
    ground_items::pickup_ground_item(&mut s.world, 2, OWNER, flag.ground_oid);
    assert_eq!(s.world.forts[&SHANTY].flags[0].carrier, 0);

    stand(&mut s.world, LEADER, (flag.x, flag.y, flag.z));
    ground_items::pickup_ground_item(&mut s.world, 1, LEADER, flag.ground_oid);
    assert_eq!(s.world.forts[&SHANTY].flags[0].carrier, LEADER);
    let worn = |world: &World| {
        let bag = world.objects.get_component::<Inventory>(&LEADER).unwrap();
        bag.first_of_item(COMBAT_FLAG)
            .map(|i| (i.object_id, bag.paperdoll_slot_of(i.object_id).is_some()))
    };
    let (item, equipped) = worn(&s.world).unwrap();
    assert!(equipped);

    // It stays in the hands, whatever is clicked.
    crate::game_loop::items::handle_use_item(&mut s.world, 1, &use_item_body(item));
    assert_eq!(worn(&s.world), Some((item, true)));

    // The skill goes to the pole of this fortress, from close by.
    let pole = fort::flagpole(&s.world, SHANTY).unwrap();
    let skill = s.world.data.skill_data.get(3318, 1).unwrap().clone();
    let allowed = |world: &World, target| {
        crate::game_loop::skills::conditions::check_cast(world, LEADER, &skill, target)
    };
    assert!(allowed(&s.world, pole).is_err(), "too far");
    stand(&mut s.world, LEADER, (POLE.0 + 40, POLE.1, POLE.2 + 10));
    assert_eq!(
        refusal_sms(&allowed(&s.world, LEADER)),
        [sm_ids::INVALID_TARGET]
    );
    assert!(allowed(&s.world, pole).is_ok());

    display_the_flag(&mut s.world, pole);
    assert_eq!(s.world.forts[&SHANTY].owner_id, ATTACKERS);
    assert_eq!(fort::fort_of(&s.world, OWNERS), 0);
    assert!(!crate::game_loop::fort::is_under_siege(&s.world, SHANTY));
    assert_eq!(worn(&s.world), None, "the flag is gone");
    assert!(s.world.sieges[&SHANTY].clans.is_empty());
    let guards = standing(&s.world, FortRole::Guard);
    assert!(guards.iter().all(|&g| nvit(&s.world, g).dead));
    assert_eq!(
        s.world.clans[&ATTACKERS].reputation_score,
        s.world.cfg.feature.take_fort_points
    );
    let mesh = s
        .world
        .objects
        .get_component::<model::static_object::StaticObj>(&pole);
    assert_eq!(mesh.unwrap().mesh, 1, "their flag flies");
    let saved = std::iter::from_fn(|| s.db.try_recv().ok())
        .filter_map(|c| match c {
            DbCommand::SaveFort(row) if row.id == SHANTY => Some(row.owner_id),
            _ => None,
        })
        .last();
    assert_eq!(saved, Some(ATTACKERS));
}

/// The three minutes at the pole, from the carrier's own click.
fn display_the_flag(world: &mut World, pole: i32) {
    world.objects.add_components(&LEADER, TargetRef(Some(pole)));
    handle_request_magic_skill_use(world, 1, &magic_skill_use_body(3318, false));
    advance_ticks(world, 1790);
    assert!(
        crate::game_loop::fort::is_under_siege(world, SHANTY),
        "not a second too early"
    );
    advance_ticks(world, 60);
}

/// Dropped by death or by leaving the field, the flag lies at its place again.
#[test]
fn a_fallen_carrier_gives_the_flag_back() {
    let mut s = scene();
    attack(&mut s.world);
    take_the_barracks(&mut s.world);
    for leave in [true, false] {
        let flag = s.world.forts[&SHANTY].flags[0];
        stand(&mut s.world, LEADER, (flag.x, flag.y, flag.z));
        ground_items::pickup_ground_item(&mut s.world, 1, LEADER, flag.ground_oid);
        assert_eq!(s.world.forts[&SHANTY].flags[0].carrier, LEADER);
        if leave {
            stand(&mut s.world, LEADER, FAR_AWAY);
        } else {
            crate::game_loop::death::player_do_die(&mut s.world, LEADER, OWNER);
        }
        let flag = s.world.forts[&SHANTY].flags[0];
        assert_eq!(flag.carrier, 0);
        assert_ne!(flag.ground_oid, 0);
        assert!(!crate::game_loop::npc::teleporter::has_combat_flag(
            &s.world, LEADER
        ));
    }
}

/// An hour without a winner: the owner keeps the fortress.
#[test]
fn after_an_hour_the_battle_is_over() {
    let mut s = scene();
    own(&mut s.world, OWNERS);
    attack(&mut s.world);
    advance_ticks(&mut s.world, 60 * 600 + 5);
    assert!(!crate::game_loop::fort::is_under_siege(&s.world, SHANTY));
    assert_eq!(s.world.forts[&SHANTY].owner_id, OWNERS);
    assert!(commanders(&s.world).is_empty());
    assert!(!standing(&s.world, FortRole::NpcCommander).is_empty());
    let side = s.world.objects.get_component::<Player>(&LEADER).unwrap();
    assert_eq!(side.siege_state, 0);
}

/// A lord's envoy waits for the owner's answer and the contract costs a fee
/// every six hours, which fills the supplies.
#[test]
fn a_contract_pays_the_castle_and_fills_the_supplies() {
    let mut s = scene();
    own_castle(&mut s.world, 1);
    let lord = *s
        .world
        .clans
        .iter()
        .find(|(_, c)| c.castle_id == 1)
        .unwrap()
        .0;
    assert_ne!(lord, OWNERS);
    own(&mut s.world, OWNERS);
    assert_eq!(standing(&s.world, FortRole::Envoy).len(), 1);
    fort::decide_contract(&mut s.world, SHANTY, 2, 1);
    advance_ticks(&mut s.world, 35);
    assert!(standing(&s.world, FortRole::Envoy).is_empty());

    let fee = s.world.cfg.feature.fortress_fee_for_castle;
    s.world
        .clans
        .get_mut(&OWNERS)
        .unwrap()
        .warehouse
        .0
        .add_item(&s.world.data.item_data, 0x2000_0002, ADENA, fee);
    let period = s.world.cfg.feature.fortress_update_minutes as u64 * 600;
    advance_ticks(&mut s.world, period);
    let shanty = &s.world.forts[&SHANTY];
    assert_eq!((shanty.supply_level, shanty.state), (1, 2));
    assert_eq!(s.world.clans[&OWNERS].blood_oath_count, 1);
    assert_eq!(s.world.castles[0].treasury, fee);
    // Nothing left to pay with.
    advance_ticks(&mut s.world, period);
    let shanty = &s.world.forts[&SHANTY];
    assert_eq!((shanty.supply_level, shanty.state), (1, 1));
    assert_eq!(s.world.clans[&OWNERS].blood_oath_count, 2);
}

/// A clan with a castle takes nothing, and taking a castle gives a fortress up.
#[test]
fn a_clan_holds_a_castle_or_a_fortress() {
    let mut s = scene();
    own(&mut s.world, OWNERS);
    s.world.clans.get_mut(&ATTACKERS).unwrap().castle_id = 1;
    assert!(!fort::set_owner(&mut s.world, SHANTY, ATTACKERS, true));
    assert_eq!(s.world.forts[&SHANTY].owner_id, 0, "back to the rebels");

    s.world.clans.get_mut(&ATTACKERS).unwrap().castle_id = 0;
    own(&mut s.world, OWNERS);
    s.world.sieges.insert(1, model::siege::Siege::new(1));
    s.world.sieges.get_mut(&1).unwrap().in_progress = true;
    crate::game_loop::siege::capture(&mut s.world, 1, OWNERS);
    assert_eq!(s.world.clans[&OWNERS].castle_id, 1);
    assert_eq!(fort::fort_of(&s.world, OWNERS), 0);
}

/// A clan that is gone attacks nothing and holds nothing.
#[test]
fn a_dissolved_clan_leaves_the_fortresses() {
    let mut s = scene();
    own(&mut s.world, OWNERS);
    fort::register(&mut s.world, OWNER, SOUTHERN, false);
    fort::remove_clan_everywhere(&mut s.world, OWNERS);
    assert_eq!(s.world.forts[&SHANTY].owner_id, 0);
    assert!(!s.world.sieges[&SOUTHERN].has_attackers());
    assert!(s.world.forts[&SOUTHERN].start_task.is_none());
}

/// A rented function ends with its period unless the warehouse pays again,
/// and a stale timer takes nothing away (F260).
#[test]
fn a_function_lasts_as_long_as_it_is_paid() {
    let mut s = scene();
    own(&mut s.world, OWNERS);
    let func = CastleFunc {
        level: 50,
        lease: 100,
        rate_ms: 60_000,
        end_time: 42,
    };
    let shanty = s.world.forts.get_mut(&SHANTY).unwrap();
    shanty.functions.insert(4, func);
    let ended = |world: &mut World, due| {
        fort::handle_timer(world, SHANTY, FortTimer::Function { func_type: 4, due });
        world.forts[&SHANTY].functions.contains_key(&4)
    };
    assert!(ended(&mut s.world, 41));
    assert!(!ended(&mut s.world, 42));
}

/// `FunctionTask`: at the end of each period the clan warehouse pays the lease
/// and a new period starts, until it holds less than the lease.
#[test]
fn a_function_renews_itself_from_the_clan_warehouse() {
    let mut s = scene();
    own(&mut s.world, OWNERS);
    let shanty = s.world.forts.get_mut(&SHANTY).unwrap();
    shanty.functions.insert(
        4,
        CastleFunc {
            level: 50,
            lease: 100,
            rate_ms: 60_000,
            end_time: 42,
        },
    );
    s.world
        .clans
        .get_mut(&OWNERS)
        .unwrap()
        .warehouse
        .0
        .add_item(&s.world.data.item_data, 0x2000_0002, ADENA, 250);
    let held = |world: &World| world.clans[&OWNERS].warehouse.0.count_of(ADENA);
    drain_db(&mut s.db);

    let before = commons::util::now_millis();
    let due = FortTimer::Function {
        func_type: 4,
        due: 42,
    };
    fort::handle_timer(&mut s.world, SHANTY, due);
    let after = commons::util::now_millis();
    let renewed = s.world.forts[&SHANTY].functions[&4];
    assert_eq!((renewed.level, renewed.lease), (50, 100));
    assert!((before + 60_000..=after + 60_000).contains(&renewed.end_time));
    assert_eq!(held(&s.world), 150, "one lease paid");
    let stored = drain_db(&mut s.db);
    assert!(stored.iter().any(|c| matches!(
        c,
        DbCommand::SaveFortFunction { fort_id: SHANTY, func_type: 4, func }
            if func.end_time == renewed.end_time
    )));
    assert!(stored.iter().any(|c| matches!(
        c,
        DbCommand::StoreClanWarehouse {
            clan_id: OWNERS,
            ..
        }
    )));

    // The new period armed its own timer: it pays once more, and the 50
    // adena left do not cover a third.
    advance_ticks(&mut s.world, 601);
    assert!(s.world.forts[&SHANTY].functions.contains_key(&4));
    assert_eq!(held(&s.world), 50, "the second period paid");
    advance_ticks(&mut s.world, 601);
    assert!(!s.world.forts[&SHANTY].functions.contains_key(&4));
    assert_eq!(held(&s.world), 50, "nothing taken for a lost function");
}

/// The owner restarts in their fortress, and the death window offers it.
#[test]
fn the_owner_rises_in_the_fortress() {
    let mut s = scene();
    let options = |world: &World| crate::game_loop::death::die_options(world, OWNER);
    assert!(!options(&s.world).to_fortress);
    own(&mut s.world, OWNERS);
    assert!(options(&s.world).to_fortress);
    let spot = crate::game_loop::death::fort_restart(&mut s.world, OWNER).unwrap();
    assert_eq!(
        s.world.data.zone_data.fort_zone_at(spot.0, spot.1, spot.2),
        Some(SHANTY)
    );
    assert_eq!(
        crate::game_loop::death::fort_restart(&mut s.world, LEADER),
        None
    );
    assert_eq!(
        crate::game_loop::death::castle_restart(&mut s.world, OWNER),
        None
    );
}

/// The fortress windows of the world map.
#[test]
fn the_map_shows_the_owner_and_the_barracks() {
    let mut s = scene();
    own(&mut s.world, OWNERS);
    attack(&mut s.world);
    let first = commanders(&s.world)[0];
    npc_do_die(&mut s.world, first, LEADER);

    let ints = |pkt: Vec<u8>| -> Vec<i32> {
        pkt[3..]
            .chunks(4)
            .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
            .collect()
    };
    let shanty = &s.world.forts[&SHANTY];
    let info =
        crate::game_loop::siege::residence_info::ex_show_fortress_siege_info(&s.world, shanty);
    assert_eq!(ints(info), [SHANTY, 3, 1]);
    let map = crate::game_loop::siege::residence_info::ex_show_fortress_map_info(&s.world, shanty);
    assert_eq!(ints(map), [SHANTY, 1, 3, 1, 0, 0]);
    let quiet = &s.world.forts[&SOUTHERN];
    let map = crate::game_loop::siege::residence_info::ex_show_fortress_map_info(&s.world, quiet);
    assert_eq!(ints(map), [SOUTHERN, 0, 5, 0, 0, 0, 0, 0]);

    let list = crate::game_loop::siege::residence_info::ex_show_fortress_info(&s.world);
    let name: Vec<u8> = format!("Clan{OWNERS}\0")
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert!(list.windows(name.len()).any(|w| w == name));
}

/// A click on a fortress's flagpole targets it, for the flag to be displayed
/// on. [`a_town_map_from_afar_is_walked_to_and_read`] has the second click.
#[test]
fn a_flagpole_can_be_selected() {
    let mut s = scene();
    let pole = fort::flagpole(&s.world, SHANTY).unwrap();
    stand(&mut s.world, LEADER, (POLE.0 + 40, POLE.1, POLE.2 + 10));
    handle_action(&mut s.world, 1, &action_body(pole, 0));
    let selected = s.world.objects.get_component::<TargetRef>(&LEADER).unwrap();
    assert_eq!(selected.0, Some(pole));
}

/// Whoever logs in during the battle is on their clan's side.
#[test]
fn a_late_attacker_is_on_the_attackers_side() {
    let mut s = scene();
    attack(&mut s.world);
    let side = |world: &mut World, oid| {
        let p = world.objects.get_component_mut::<Player>(&oid).unwrap();
        (p.siege_state, p.siege_side) = (0, 0);
        crate::game_loop::siege::set_side_on_login(world, oid);
        let p = world.objects.get_component::<Player>(&oid).unwrap();
        (p.siege_state, p.siege_side)
    };
    assert_eq!(side(&mut s.world, LEADER), (1, SHANTY));
    assert_eq!(side(&mut s.world, OWNER), (0, 0));
    drain(&mut s.owner);
}

/// `StaticObjectClick`: the second click on a town map from afar walks the
/// player there (`AI_INTENTION_INTERACT`), and the map opens on arrival.
#[test]
fn a_town_map_from_afar_is_walked_to_and_read() {
    let mut s = scene();
    let map = s
        .world
        .data
        .static_object_data
        .objects
        .iter()
        .find(|o| o.kind == 0)
        .map(|o| o.id)
        .unwrap();
    let mut maps = Vec::new();
    s.world
        .objects
        .for_each_mut::<&model::static_object::StaticObj>(|o| {
            if o.static_id == map {
                maps.push(o.object_id);
            }
        });
    let oid = maps[0];
    let at = pos_of(&s.world, oid).unwrap();
    stand(&mut s.world, LEADER, (at.0 + 600, at.1, at.2));
    crate::game_loop::space::visibility::update_region(&mut s.world, LEADER);
    let opened = |out: &[Vec<u8>]| {
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::SHOW_TOWN_MAP)
    };
    handle_action(&mut s.world, 1, &action_body(oid, 0));
    handle_action(&mut s.world, 1, &action_body(oid, 0));
    assert!(!opened(&drain(&mut s.leader)), "too far yet");
    let mut seen = false;
    for _ in 0..300 {
        advance_world(&mut s.world, 1);
        if opened(&drain(&mut s.leader)) {
            seen = true;
            break;
        }
    }
    assert!(seen, "the map opens on arrival");
}

/// Third parity audit 1.10, the fortress half: the owners still on the field
/// when the battle ends leave a closed combat zone — told so, not flagged.
#[test]
fn the_fortress_owners_are_not_flagged_when_the_battle_ends() {
    use data::model::components::combat::PvpState;
    let mut s = scene();
    own(&mut s.world, OWNERS);
    attack(&mut s.world);
    stand(&mut s.world, OWNER, POLE);
    assert!(
        crate::game_loop::combat::pvp::active_siege_residence(&s.world, OWNER) == Some(SHANTY),
        "the owner stands on the battlefield"
    );
    drain(&mut s.owner);

    advance_ticks(&mut s.world, 60 * 600 + 5);

    assert!(!crate::game_loop::fort::is_under_siege(&s.world, SHANTY));
    assert!(has_system_message(
        &drain(&mut s.owner),
        sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE
    ));
    assert_eq!(
        s.world
            .objects
            .get_component::<PvpState>(&OWNER)
            .map_or(0, |p| p.flag),
        0,
        "the owner is not flagged"
    );
}
