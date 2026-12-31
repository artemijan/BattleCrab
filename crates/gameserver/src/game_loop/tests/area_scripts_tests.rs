use super::*;
use crate::game_loop;
use commons::number::ToNumber;

use crate::game_loop::npc::area;
use crate::game_loop::quests;
use crate::game_loop::testutils::story::give_quest;

#[test]
fn elroki_teleporter_refuses_combat_then_ferries() {
    const ORAHOCHIN: i32 = 32111;
    let (mut world, _db, _l) = combat_test_world();
    add_test_npc(&mut world, NPC_OID, ORAHOCHIN, "Folk", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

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
    event(&mut world, NPC_OID, "ElrokiTeleporters", "TELEPORT");
    let pos = world.position(5001);
    assert_eq!((pos.x, pos.y), (60, 0), "still standing at the chasm");

    world
        .comp_mut::<model::components::combat::AttackState>(5001)
        .stance_until_tick = 0;
    event(&mut world, NPC_OID, "ElrokiTeleporters", "TELEPORT");
    let pos = world.position(5001);
    assert_eq!(
        (pos.x, pos.y, pos.z),
        (5361, -2638, -3171),
        "Orahochin's island drop-off"
    );
}

#[test]
fn pagan_gatekeeper_opens_the_door_and_it_closes_itself() {
    const GATEKEEPER_OUT: i32 = 32035;
    const OUTER_DOOR: i32 = 19_160_001;
    let (mut world, _db, _l) = combat_test_world();
    crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(OUTER_DOOR, data::door_data::DoorOpenMethod::None),
    );
    assert!(!world.geo.doors.is_open(OUTER_DOOR));

    // The door took `next_npc_object_id` (== `NPC_OID`), so a fixture NPC on
    // that id would clobber it.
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
    talk(&mut world, gatekeeper_oid, "PaganTeleporters");
    assert!(
        world.geo.doors.is_open(OUTER_DOOR),
        "the gatekeeper opened the way out"
    );

    advance_ticks(&mut world, 101);
    assert!(
        !world.geo.doors.is_open(OUTER_DOOR),
        "the door shuts itself"
    );
}

#[test]
fn pagan_outer_gatekeeper_demands_a_mark() {
    const GATEKEEPER_IN: i32 = 32034;
    const OUTER_DOOR: i32 = 19_160_001;
    const VISITORS_MARK: i32 = 8064;
    let (mut world, _db, _l) = combat_test_world();
    add_quest_items(&mut world, &[(VISITORS_MARK, "Visitor's Mark", false)]);
    crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(OUTER_DOOR, data::door_data::DoorOpenMethod::None),
    );
    let gatekeeper = NPC_OID + 7;
    add_test_npc(&mut world, gatekeeper, GATEKEEPER_IN, "Folk", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    talk(&mut world, gatekeeper, "PaganTeleporters");
    assert!(!world.geo.doors.is_open(OUTER_DOOR), "no mark, no door");

    give_item(&mut world, 5001, 0x3000_0001, VISITORS_MARK, 1);
    talk(&mut world, gatekeeper, "PaganTeleporters");
    assert!(world.geo.doors.is_open(OUTER_DOOR), "the mark opens it");
}

#[test]
fn tunatun_hands_out_one_whip_at_level_82() {
    const TUNATUN: i32 = 31537;
    const WHIP: i32 = 15473;
    let (mut world, _db, _l) = combat_test_world();
    add_quest_items(&mut world, &[(WHIP, "Kitchen Whip", false)]);
    add_test_npc(&mut world, NPC_OID, TUNATUN, "Folk", 70, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    event(&mut world, NPC_OID, "Tunatun", "whip");
    assert_eq!(item_count(&world, 5001, WHIP), 0, "level 5 gets nothing");

    set_level(&mut world, 5001, 82);
    event(&mut world, NPC_OID, "Tunatun", "whip");
    assert_eq!(item_count(&world, 5001, WHIP), 1, "whip granted");
    event(&mut world, NPC_OID, "Tunatun", "whip");
    assert_eq!(item_count(&world, 5001, WHIP), 1, "never a second whip");
}

#[test]
fn frozen_labyrinth_shatters_on_physical_skill_only() {
    const PRONGHORN: i32 = 22088;
    const SPIRIT: i32 = 22087;
    let (mut world, _db, _l) = combat_test_world();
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

    quests::notify_attack(&mut world, 5001, NPC_OID, PRONGHORN, Some(9002), false, 1.0);
    assert_eq!(npc_count(&mut world, SPIRIT), 0, "magic does not shatter");

    quests::notify_attack(&mut world, 5001, NPC_OID, PRONGHORN, Some(9001), false, 1.0);
    assert_eq!(npc_count(&mut world, SPIRIT), 6, "six spirits");
    assert_eq!(npc_count(&mut world, PRONGHORN), 0, "pronghorn gone");
}

#[test]
fn pagan_keys_honor_auto_loot() {
    const ZOMBIE_WORKER: i32 = 22140;
    const ANTEROOM_KEY: i32 = 8273;
    let (mut world, _db, _l) = combat_test_world();
    add_quest_items(&mut world, &[(ANTEROOM_KEY, "Anteroom Key", true)]);
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(ZOMBIE_WORKER));
    add_test_npc(&mut world, NPC_OID, ZOMBIE_WORKER, "Monster", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    world.cfg.character.auto_loot = false;
    world.force_roll(5);
    quests::notify_kill(&mut world, 5001, NPC_OID, ZOMBIE_WORKER, false);
    let keys = ground_items_of(&world, ANTEROOM_KEY);
    let ground: Vec<_> = keys.iter().map(|g| (g.owner_id, g.count)).collect();
    assert_eq!(ground, [(5001, 1)], "killer-protected ground key");
    assert_eq!(item_count(&world, 5001, ANTEROOM_KEY), 0);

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

#[test]
fn plains_of_dion_calls_the_clan() {
    const SUPPLIER: i32 = 21104;
    let (mut world, _db, _l) = combat_test_world();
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

    world.comp_mut::<AggroList>(NPC_OID + 1).0.clear();
    quests::notify_attack(&mut world, 5001, NPC_OID, SUPPLIER, None, false, 1.0);
    assert_eq!(hate_on(&world, NPC_OID + 1, 5001), 0.0, "called only once");
}

#[test]
fn eilhalder_walks_at_night_and_vanishes_by_day() {
    use crate::game_loop::npc::area::{self, EILHALDER};
    let (mut world, _db, _l) = combat_test_world();
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(EILHALDER));

    area::eilhalder_on_day_night_change(&mut world, true);
    assert_eq!(npc_count(&mut world, EILHALDER), 1, "night: he walks");

    area::eilhalder_on_day_night_change(&mut world, false);
    assert_eq!(npc_count(&mut world, EILHALDER), 0, "day: gone");

    area::eilhalder_on_day_night_change(&mut world, true);
    let oid = find_npc_object_id(&mut world, EILHALDER).unwrap();
    world.objects.add_components(
        &oid,
        data::model::components::combat::AttackState {
            auto_attacking: true,
            ..Default::default()
        },
    );
    area::eilhalder_on_day_night_change(&mut world, false);
    assert_eq!(npc_count(&mut world, EILHALDER), 1, "fighting: he stays");

    world
        .comp_mut::<model::components::combat::AttackState>(oid)
        .auto_attacking = false;
    area::handle_eilhalder_despawn_retry(&mut world);
    assert_eq!(
        npc_count(&mut world, EILHALDER),
        0,
        "retry finishes the job"
    );
}

#[test]
fn hot_springs_disease_escalates_with_the_victims_level() {
    const ATROX: i32 = 21321;
    const MALARIA: i32 = 4554;
    let (mut world, _db, _l) = combat_test_world();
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

    let proc = |world: &mut World| {
        world.force_roll(5);
        world.force_roll(50);
        quests::notify_attack(world, 5001, NPC_OID, ATROX, None, false, 1.0);
        let cast = world.objects.get_component::<Casting>(&NPC_OID);
        cast.map(|c| (c.0.skill_id, c.0.skill_level))
    };
    let cast = proc(&mut world);
    assert_eq!(cast, Some((MALARIA, 1)), "fresh victim gets level 1");

    world.objects.remove_component::<Casting>(&NPC_OID);
    let mut buffs = Buffs::default();
    buffs.0.push(model::skill::active_buff::ActiveBuff {
        skill_id: MALARIA,
        skill_level: 3,
        slot: model::skill::BuffSlot::Uncapped,
        ..test_buff()
    });
    world.objects.add_components(&5001, buffs);
    let cast = proc(&mut world);
    assert_eq!(cast, Some((MALARIA, 4)), "level 3 victim gets level 4");
}

#[test]
fn ragna_commander_picks_named_escort_groups() {
    const COMMANDER: i32 = 22694;
    let (mut world, _db, _l) = combat_test_world();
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

#[test]
fn frightened_orc_bribe_pays_out_and_he_vanishes() {
    const ORC: i32 = 18807;
    let (mut world, _db, _l) = combat_test_world();
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(ORC));
    add_test_npc(&mut world, NPC_OID, ORC, "Monster", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    quests::notify_attack(&mut world, 5001, NPC_OID, ORC, None, false, 1.0);
    world.vitals_mut(NPC_OID).cur_hp = 1.0;
    quests::notify_attack(&mut world, 5001, NPC_OID, ORC, None, false, 1.0);

    world.force_roll(5);
    world.force_roll(0);
    advance_ticks(&mut world, 101);
    let mut stacks = 0;
    let mut total = 0i64;
    world
        .objects
        .for_each_mut::<&model::components::commerce::GroundItem>(|g| {
            if g.item_id == 57 && g.protect_owner == 5001 {
                stacks += 1;
                total += g.count;
            }
        });
    assert_eq!(stacks, 10, "ten separate adena stacks");
    assert_eq!(total, 10_000_000, "the promised ten million");

    advance_ticks(&mut world, 15);
    assert_eq!(npc_count(&mut world, ORC), 0, "gone as promised");
}

const FORGE_WORKER: i32 = 22634;
const NEWBORN: i32 = 18799;

fn forge_world<const N: usize>() -> (World, UnboundedReceiver<bytes::Bytes>, [i32; N]) {
    let (mut world, _db, _l) = combat_test_world();
    for id in [FORGE_WORKER, NEWBORN] {
        let template = data::npc_data::default_template(id);
        world.data.npc_data.insert_for_test(template);
    }
    let rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);
    // Place all fixtures before any eruption: a fixture added after a runtime
    // spawn can land on its object id and clobber it.
    let workers: [i32; N] = std::array::from_fn(|i| NPC_OID + 500 + i.to_i32());
    for oid in workers {
        add_test_npc(&mut world, oid, FORGE_WORKER, "Monster", 40, 100, 0, 0);
    }
    (world, rx, workers)
}

fn lucky_forge_kill(world: &mut World, worker: i32) {
    world.force_roll(5);
    quests::notify_kill(world, 5001, worker, FORGE_WORKER, false);
}

#[test]
fn forge_kill_streak_erupts_a_lavasaurus_and_refresh_cools_it() {
    let (mut world, _rx, [first, second, third, fourth]) = forge_world();
    for worker in [first, second] {
        lucky_forge_kill(&mut world, worker);
    }
    assert_eq!(npc_count(&mut world, NEWBORN), 0, "streak too short");

    lucky_forge_kill(&mut world, third);
    assert_eq!(npc_count(&mut world, NEWBORN), 1, "the forge answers");

    area::handle_fog_refresh(&mut world);
    lucky_forge_kill(&mut world, fourth);
    assert_eq!(
        npc_count(&mut world, NEWBORN),
        1,
        "cooled: no second eruption"
    );
}

#[test]
fn an_expiring_lavasaurus_dies_rather_than_vanishing() {
    use data::model::components::stats::Vitals;

    let (mut world, _rx, workers) = forge_world::<3>();
    for worker in workers {
        lucky_forge_kill(&mut world, worker);
    }
    let beast = find_npc_object_id(&mut world, NEWBORN).unwrap_or(0);
    assert_ne!(beast, 0, "the forge erupted");

    advance_world(&mut world, 300);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&beast)
            .is_some_and(|v| !v.dead),
        "not yet"
    );

    // Assert dead, not absent, since a despawn would also be absent; wait much
    // longer and the corpse decays.
    advance_world(&mut world, 305);
    assert!(
        world
            .objects
            .get_component::<Vitals>(&beast)
            .is_some_and(|v| v.dead),
        "the lavasaurus dies on expiry, and the corpse is still there to see"
    );
}

const BABY_KOOKABURRA: i32 = 18873;
const KOOKABURRA_GOLD_1: i32 = 18874;
const KOOKABURRA_GOLD_2: i32 = 18876;
const KOOKABURRA_TOP: i32 = 18878;
const TAMED_KOOKABURRA: i32 = 18869;
const SKILL_GOLDEN_SPICE: i32 = 9049;
const SKILL_CRYSTAL_SPICE: i32 = 9050;
const GOLDEN_SPICE: i32 = 15474;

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

    world.force_roll(0);
    feed(&mut world, 5001, NPC_OID + 900, SKILL_GOLDEN_SPICE);
    assert_eq!(
        npc_count(&mut world, BABY_KOOKABURRA),
        0,
        "the baby grew up"
    );
    let grown = find_npc_object_id(&mut world, KOOKABURRA_GOLD_1).expect("stage one");
    assert_eq!(npc_var(&world, grown, "feeder"), 5001, "raised by 5001");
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

#[test]
fn a_raised_animal_grows_only_for_its_feeder() {
    let (mut world, _rx) = beast_farm_world(KOOKABURRA_GOLD_1);
    let _rx2 = ingame_player(&mut world, 2, 5002, 60, 10, 0);
    world
        .comp_mut::<model::npc::Npc>(NPC_OID + 900)
        .vars
        .insert("feeder".into(), 5001);

    world.force_roll(0);
    feed(&mut world, 5002, NPC_OID + 900, SKILL_GOLDEN_SPICE);
    assert_eq!(npc_count(&mut world, KOOKABURRA_GOLD_1), 1, "not for 5002");

    world.clear_forced_rolls();
    world.force_roll(0);
    feed(&mut world, 5001, NPC_OID + 900, SKILL_GOLDEN_SPICE);
    assert_eq!(npc_count(&mut world, KOOKABURRA_GOLD_2), 1, "but for 5001");
}

#[test]
fn the_second_stage_tames_a_beast_that_eats_from_the_owners_bag() {
    let (mut world, _rx) = beast_farm_world(KOOKABURRA_GOLD_2);
    world.force_rolls([0, 0]);
    feed(&mut world, 5001, NPC_OID + 900, SKILL_GOLDEN_SPICE);
    assert_eq!(
        npc_count(&mut world, KOOKABURRA_GOLD_2),
        0,
        "the wild one is gone"
    );
    let beast = find_npc_object_id(&mut world, TAMED_KOOKABURRA).expect("tamed");
    let t = *world.comp::<model::components::summons::TamedBeastOf>(beast);
    assert_eq!((t.owner, t.food_item), (5001, GOLDEN_SPICE));
    let npc = world.comp::<model::npc::Npc>(beast);
    assert!(npc.show_summon_animation);
    assert_eq!(
        npc.title_override.as_deref(),
        world
            .objects
            .get_component::<Player>(&5001)
            .map(|p| p.name.as_str())
    );

    give_item(&mut world, 5001, 8_100_000, GOLDEN_SPICE, 1);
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

fn insert_active_skill(world: &mut World, id: i32) {
    let mut skill = passive_clan_test_skill(id);
    skill.operate_type = OperateType::Active;
    world.data.skill_data.insert_for_test(skill);
}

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

#[test]
fn trex_sizes_you_up_before_charging() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.npc_data.insert_for_test(trex_template());
    insert_active_skill(&mut world, 5120);
    add_test_npc(&mut world, NPC_OID + 700, 22215, "Monster", 76, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 200, 0, 0);

    advance_world(&mut world, 130);
    let sv = world.comp::<model::npc::Npc>(NPC_OID + 700).script_value;
    assert_eq!(sv, 1, "noticed — and paused, not charging");

    advance_world(&mut world, 100);
    let sv = world.comp::<model::npc::Npc>(NPC_OID + 700).script_value;
    assert_eq!(sv, 0, "the pause is over");
    assert!(
        hate_on(&world, NPC_OID + 700, 5001) > 0.0,
        "and the charge is on"
    );
}

#[test]
fn trex_berserk_locks_the_ladder() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.npc_data.insert_for_test(trex_template());
    add_test_npc(&mut world, NPC_OID + 700, 22215, "Monster", 76, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 200, 0, 0);
    {
        let v = world.vitals_mut(NPC_OID + 700);
        v.cur_hp = f64::from(v.max_hp) * 0.4;
    }
    add_hate(&mut world, NPC_OID + 700, 5001, 100.0, 0.0);

    quests::notify_spell_finished(&mut world, NPC_OID + 700, 22215, 5087, NPC_OID + 700);
    let n = world.comp::<model::npc::Npc>(NPC_OID + 700);
    assert_eq!(n.script_value, 3, "ladder locked");
    let hate = hate_on(&world, NPC_OID + 700, 5001);
    assert!(hate >= 655.0, "hate slammed on the most hated ({hate})");
}

#[test]
fn ancient_egg_wakes_the_jungle() {
    const EGG: i32 = 18344;
    let (mut world, _db, _l) = combat_test_world();
    for id in [EGG, 22198] {
        let mut t = data::npc_data::default_template(id);
        t.type_name = "Monster".into();
        world.data.npc_data.insert_for_test(t);
    }
    add_test_npc(&mut world, NPC_OID + 700, EGG, "Monster", 40, 100, 0, 0);
    add_test_npc(&mut world, NPC_OID + 701, 22198, "Monster", 40, 300, 0, 0);
    add_test_npc(&mut world, NPC_OID + 702, 22198, "Monster", 40, 5000, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    world.force_roll(10);
    world.force_roll(0);
    quests::notify_attack(&mut world, 5001, NPC_OID + 700, EGG, None, false, 1.0);
    let hates = |world: &World, oid: i32| hate_entry(world, oid, 5001).is_some();
    assert!(hates(&world, NPC_OID + 701), "the jungle answers");
    assert!(!hates(&world, NPC_OID + 702), "but not from a screen away");
}

#[test]
fn sprigant_casts_its_trap() {
    const SPRIGANT: i32 = 18345;
    let (mut world, _db, _l) = combat_test_world();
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
    let casting = |world: &World| casting_skill(world, sprigant);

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

pub(super) const FS_HALL: (i32, i32) = (182_000, -85500);

pub(super) fn fs_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world.data.zone_data.insert(data::zone_data::Zone {
        id: 200_221,
        name: "royal_rush_script_1".into(),
        sayune_map_id: -1,
        ..test_zone(
            data::zone_data::ZoneKind::Script,
            Territory {
                form: data::spawn_data::ZoneForm::Cuboid {
                    x1: 179_000,
                    x2: 192_000,
                    y1: -87000,
                    y2: -84000,
                },
                min_z: -8000,
                max_z: -6000,
            },
        )
    });
    for id in [
        crate::game_loop::activities::four_sepulchers::CONQUEROR_MANAGER,
        crate::game_loop::activities::four_sepulchers::MYSTERIOUS_CHEST,
        crate::game_loop::activities::four_sepulchers::KEY_CHEST,
        crate::game_loop::activities::four_sepulchers::TELEPORTER,
        18120,
        25346,
    ] {
        world
            .data
            .npc_data
            .insert_for_test(data::npc_data::default_template(id));
    }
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
            10 + i.to_u32(),
            oid,
            100 + i.to_i32() * 30,
            0,
            0,
        ));
        give_quest(world, oid, "Q00620_FourGoblets", "1");
        give_item(
            world,
            oid,
            8_100_000 + i.to_i32(),
            crate::game_loop::activities::four_sepulchers::ENTRANCE_PASS,
            1,
        );
    }
    make_party(world, &oids, LootRule::FindersKeepers);
    rxs
}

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

    let five_to = 470_000 * 3_600_000 + 55 * 60_000;
    match fs::try_enter(&mut world, NPC_OID + 800, 5001, five_to) {
        fs::EnterOutcome::Ok => {}
        _ => panic!("the ritual should admit them"),
    }
    for oid in [5001, 5002, 5003, 5004] {
        let pos = world.position(oid);
        assert!(pos.x > 179_000, "teleported into the hall");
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
    match fs::try_enter(&mut world, NPC_OID + 800, 5001, five_to) {
        fs::EnterOutcome::Full | fs::EnterOutcome::NotTime => {}
        _ => panic!("second entry must be refused"),
    }

    advance_ticks(&mut world, 5 * 60 * 10 + 5);
    assert_eq!(npc_count(&mut world, fs::MYSTERIOUS_CHEST), 1, "chest up");

    world.four_sepulchers.progress[0] = 2;
    fs::spawn_next_wave(&mut world, 1);
    assert_eq!(npc_count(&mut world, 18120), 1, "wave 2 spawned");

    let mob = find_npc_object_id(&mut world, 18120).unwrap_or(0);
    world.vitals_mut(mob).dead = true;
    world.force_rolls([1]);
    fs::handle_wave_check(&mut world, 1);
    assert_eq!(
        npc_count(&mut world, fs::KEY_CHEST),
        1,
        "key chest paid out"
    );
}

#[test]
fn four_sepulchers_boss_pays_goblets() {
    use crate::game_loop::activities::four_sepulchers as fs;
    let (mut world, _db, _l) = fs_world();
    let _rxs = fs_party(&mut world, [5001, 5002, 5003, 5004]);
    for oid in [5001, 5002, 5003, 5004] {
        set_position(&mut world, oid, (FS_HALL.0, FS_HALL.1, -7218));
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

#[test]
fn four_sepulchers_spawn_rows_are_read_by_attribute() {
    use data::four_sepulchers_data::FourSepulchersData;
    let xml = r#"<list>
        <spawn sepulcherId="1" wave="2" npcId="18120" x="3" y="-4" z="-5" heading="6" />
        <!-- <spawn sepulcherId="9" wave="9" npcId="9" x="9" y="9" z="9" heading="9" /> -->
        <spawn sepulcherId="4" wave="7" npcId="18121" x="30" y="40" z="50"></spawn>
    </list>"#;
    let rows = |files: &[(&str, &str)]| -> Vec<[i32; 7]> {
        data::dist::with_datapack_files(files, FourSepulchersData::load_from)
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
    let sv = |world: &World| world.comp::<model::npc::Npc>(NPC_OID + 700).script_value;
    assert_eq!(sv(&world), 1, "the Ornit spooked on first sight");
    assert!(world.comp::<Speeds>(NPC_OID + 700).running, "and it runs");

    world
        .comp_mut::<model::npc::Npc>(NPC_OID + 700)
        .script_value = 0;
    quests::handle_creature_see_sweep(&mut world);
    assert_eq!(sv(&world), 0, "a creature is only ever seen once");
}

#[test]
fn trex_hunts_a_herbivore_on_sight() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.npc_data.insert_for_test(trex_template());
    register_npc(&mut world, 22202, "Monster", 74);
    add_test_npc(&mut world, NPC_OID + 700, 22215, "Monster", 76, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID + 701, 22202, "Monster", 74, 200, 0, 0);
    // Seen creatures are updated only in an active region, so a player must be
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

#[test]
fn dinosaur_low_hp_pops_the_selfbuff_once() {
    let (mut world, _db, _l) = combat_test_world();
    register_npc_with(&mut world, 22198, "Monster", 75, 1000.0, |t| {
        t.ai_params
            .insert("ProbPhysicalSpecial1".into(), "10".into());
        t.ai_params
            .insert("ProbPhysicalSpecial2".into(), "20".into());
        t.ai_skill_params.insert("SelfRangeBuff1".into(), (5079, 1));
        t.ai_skill_params
            .insert("PhysicalSpecial1".into(), (5081, 2));
        t.ai_skill_params
            .insert("PhysicalSpecial2".into(), (5082, 2));
    });
    insert_active_skill(&mut world, 5079);
    add_test_npc(&mut world, NPC_OID + 700, 22198, "Monster", 75, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 0, 0, 0);
    let v = world.vitals_mut(NPC_OID + 700);
    v.max_hp = 1000;
    v.cur_hp = 250.0;
    ai::seed_attack(&mut world, NPC_OID + 700, 5001);

    world.force_roll(99);
    world.force_roll(99);
    quests::notify_attack(&mut world, 5001, NPC_OID + 700, 22198, None, false, 1.0);

    assert_eq!(
        npc_var(&world, NPC_OID + 700, "SKILL_MULTIPLER"),
        2,
        "under 50% doubles the odds"
    );
    assert_eq!(
        npc_var(&world, NPC_OID + 700, "SELFBUFF_USED"),
        1,
        "the self buff popped"
    );

    quests::notify_attack(&mut world, 5001, NPC_OID + 700, 22198, None, false, 1.0);
    assert_eq!(npc_var(&world, NPC_OID + 700, "SELFBUFF_USED"), 1);
}

#[test]
fn taming_gives_bring_up_with_love_its_jewel() {
    const Q20: &str = "Q00020_BringUpWithLove";
    const JEWEL: i32 = 15533;
    for (jewel_roll, jewels, cond) in [(5, 0, 1), (4, 1, 2)] {
        let (mut world, _rx) = beast_farm_world(KOOKABURRA_GOLD_2);
        give_quest(&mut world, 5001, Q20, "1");
        add_quest_items(&mut world, &[(JEWEL, "Jewel of Innocence", true)]);
        world.force_rolls([0, 0, jewel_roll]);
        feed(&mut world, 5001, NPC_OID + 900, SKILL_GOLDEN_SPICE);
        assert!(find_npc_object_id(&mut world, TAMED_KOOKABURRA).is_some());
        assert_eq!(item_count(&world, 5001, JEWEL), jewels, "roll {jewel_roll}");
        assert_eq!(quest_cond(&world, 5001, Q20), Some(cond));
    }
}
