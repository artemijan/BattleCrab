//! Essence class transfer through the client window (E6):
//! `ExRequestClassChange`, `ExRequestClassChangeVerifying`, the
//! `SecondClassChange` / `ThirdClassChange` alarms and `canUseEquipment`.

use super::*;

use crate::game_loop::character::class_change::can_use_equipment;
use crate::model::Player;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 2101;
const CID: u32 = 1;

const FIGHTER: i32 = 0;
const WARRIOR: i32 = 1;
const WIZARD: i32 = 11;
const GLADIATOR: i32 = 2;

const ADEN_SWORD: i32 = 93028;
const ADEN_SPEAR: i32 = 93034;
const MOON_ARMOR_SET: i32 = 93493;
const GIFT_BOX: i32 = 93496;

/// A spawned Human player on `class_id` at `level`, over the Essence class,
/// category, skill-tree and item tables.
fn transfer_world(class_id: i32, level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (world, rx, _db) = transfer_world_db(class_id, level);
    (world, rx)
}

/// [`transfer_world`] keeping the DB channel, for the flows that end in a
/// save.
fn transfer_world_db(
    class_id: i32,
    level: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, db, _l) = combat_test_world();
    world.data.player_templates = dist::player_templates_owned();
    world.data.skill_trees = dist::skill_trees_owned();
    world.data.item_data = dist::items_owned();
    world.data.categories = crate::data::CategoryData::load_from(crate::data::DIST_GAME);
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let p = world.objects.get_component_mut::<Player>(&PLAYER).unwrap();
    p.class_id = class_id;
    p.base_class_id = class_id;
    p.level = level;
    p.race = crate::enums::Race::Human as i32;
    drain(&mut rx);
    (world, rx, db)
}

fn class_change(world: &mut World, class_id: i32) {
    on_packet(
        world,
        CID,
        ex_packet(
            cp::ex_opcodes::EX_REQUEST_CLASS_CHANGE,
            &class_id.to_le_bytes(),
        ),
    );
}

fn verify(world: &mut World, class_id: i32) {
    on_packet(
        world,
        CID,
        ex_packet(
            cp::ex_opcodes::EX_REQUEST_CLASS_CHANGE_VERIFYING,
            &class_id.to_le_bytes(),
        ),
    );
}

fn class_of(world: &World) -> (i32, i32) {
    let p = world.objects.get_component::<Player>(&PLAYER).unwrap();
    (p.class_id, p.base_class_id)
}

fn alarms(out: &[Vec<u8>]) -> usize {
    out.iter()
        .filter(|p| is_ex(p, server_packets::opcodes::EX_CLASS_CHANGE_SET_ALARM))
        .count()
}

// ---------------------------------------------------------------------------
// ExRequestClassChange

/// The E6 gate: a level-18 Fighter becomes a Warrior through the window and
/// gets the Warrior pack, the transfer line and the fanfare.
#[test]
fn a_level_18_fighter_changes_class_through_the_window() {
    let (mut world, mut rx) = transfer_world(FIGHTER, 18);

    class_change(&mut world, WARRIOR);

    assert_eq!(class_of(&world), (WARRIOR, WARRIOR), "base class follows");
    for item in [ADEN_SWORD, ADEN_SPEAR, MOON_ARMOR_SET, GIFT_BOX] {
        assert_eq!(count_of_item(&world, PLAYER, item), 1, "reward {item}");
    }
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::CONGRATULATIONS_YOU_VE_COMPLETED_THE_CLASS_CHANGE
    ));
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::PLAY_SOUND),
        "the fanfare plays"
    );
    assert_eq!(alarms(&out), 0, "the tutorial is on: no follow-up alarm");
}

#[test]
fn level_17_is_one_short_of_the_first_transfer() {
    let (mut world, _rx) = transfer_world(FIGHTER, 17);

    class_change(&mut world, WARRIOR);

    assert_eq!(class_of(&world), (FIGHTER, FIGHTER));
    assert_eq!(count_of_item(&world, PLAYER, ADEN_SWORD), 0);
}

#[test]
fn a_class_that_does_not_advance_from_the_current_one_is_refused() {
    let (mut world, _rx) = transfer_world(FIGHTER, 40);

    class_change(&mut world, WIZARD);
    assert_eq!(class_of(&world), (FIGHTER, FIGHTER), "a mage line");

    class_change(&mut world, GLADIATOR);
    assert_eq!(class_of(&world), (FIGHTER, FIGHTER), "two tiers up");
}

#[test]
fn the_second_transfer_gates_at_38() {
    let (mut world, _rx) = transfer_world(WARRIOR, 37);
    class_change(&mut world, GLADIATOR);
    assert_eq!(class_of(&world).0, WARRIOR);

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .level = 38;
    class_change(&mut world, GLADIATOR);
    assert_eq!(class_of(&world), (GLADIATOR, GLADIATOR));
    assert_eq!(
        count_of_item(&world, PLAYER, ADEN_SWORD),
        0,
        "Gladiator has no pack"
    );
}

/// With the tutorial off there is no pack, and a character already past the
/// next gate is told so straight away.
#[test]
fn with_the_tutorial_off_there_is_no_pack_but_the_next_alarm_fires() {
    let (mut world, mut rx) = transfer_world(FIGHTER, 40);
    world.cfg.character.disable_tutorial = true;

    class_change(&mut world, WARRIOR);

    assert_eq!(class_of(&world).0, WARRIOR);
    assert_eq!(count_of_item(&world, PLAYER, ADEN_SWORD), 0);
    assert_eq!(alarms(&drain(&mut rx)), 1, "a Warrior at 40 may move on");
}

// ---------------------------------------------------------------------------
// ExRequestClassChangeVerifying and the alarm listeners

#[test]
fn verifying_lights_the_button_for_a_first_transfer_class_at_40() {
    let (mut world, mut rx) = transfer_world(WARRIOR, 39);
    verify(&mut world, WARRIOR);
    assert_eq!(alarms(&drain(&mut rx)), 0);

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .level = 40;
    verify(&mut world, GLADIATOR);
    assert_eq!(alarms(&drain(&mut rx)), 0, "not the current class");
    verify(&mut world, WARRIOR);
    assert_eq!(alarms(&drain(&mut rx)), 1);
}

/// A base class needs its race's tutorial quest completed, and the Essence
/// quests are not registered yet.
#[test]
fn verifying_a_base_class_needs_its_tutorial_quest() {
    let (mut world, mut rx) = transfer_world(FIGHTER, 20);
    verify(&mut world, FIGHTER);
    assert_eq!(alarms(&drain(&mut rx)), 0);
}

#[test]
fn reaching_40_on_a_first_transfer_class_sounds_the_alarm() {
    let (mut world, mut rx) = transfer_world(WARRIOR, 39);

    crate::game_loop::death::add_level(&mut world, PLAYER, 39, 40);

    assert_eq!(alarms(&drain(&mut rx)), 1);
}

#[test]
fn a_base_class_gets_no_level_alarm() {
    let (mut world, mut rx) = transfer_world(FIGHTER, 39);

    crate::game_loop::death::add_level(&mut world, PLAYER, 39, 40);

    assert_eq!(alarms(&drain(&mut rx)), 0);
}

// ---------------------------------------------------------------------------
// canUseEquipment

/// Any dist item of the given weapon type.
fn weapon_of(world: &World, kind: crate::data::item_data::kinds::WeaponType) -> i32 {
    (1..200_000)
        .find(|&id| {
            world
                .data
                .item_data
                .get(id)
                .is_some_and(|t| t.is_equipable())
                && world.data.item_data.weapon_type(id) == kind
        })
        .expect("a weapon of that type")
}

#[test]
fn race_weapon_rules() {
    use crate::data::item_data::kinds::WeaponType;
    let (mut world, _rx) = transfer_world(WARRIOR, 40);
    let rapier = weapon_of(&world, WeaponType::Rapier);
    let ancient = weapon_of(&world, WeaponType::AncientSword);
    let pistols = weapon_of(&world, WeaponType::Pistols);
    let sword = weapon_of(&world, WeaponType::Sword);

    assert!(can_use_equipment(&world, PLAYER, sword));
    assert!(can_use_equipment(&world, PLAYER, rapier), "a human may");
    assert!(!can_use_equipment(&world, PLAYER, ancient), "Kamael only");
    assert!(!can_use_equipment(&world, PLAYER, pistols), "Sylph only");

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .race = crate::enums::Race::Dwarf as i32;
    assert!(!can_use_equipment(&world, PLAYER, rapier));

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .race = crate::enums::Race::Sylph as i32;
    assert!(can_use_equipment(&world, PLAYER, pistols));
    assert!(!can_use_equipment(&world, PLAYER, sword), "pistols only");
}

/// The refusal reaches the client as the equip-condition line, and the item
/// stays in the bag.
#[test]
fn use_item_refuses_an_unusable_weapon() {
    use crate::data::item_data::kinds::WeaponType;
    let (mut world, mut rx) = transfer_world(WARRIOR, 40);
    let ancient = weapon_of(&world, WeaponType::AncientSword);
    give_item(&mut world, PLAYER, 777_001, ancient, 1);

    let mut w = PacketWriter::new();
    w.write_i32(777_001);
    w.write_i32(0);
    let mut pkt = vec![cop::USE_ITEM];
    pkt.extend(w.into_bytes());
    on_packet(&mut world, CID, pkt);

    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM
    ));
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    assert!(inv.paperdoll_slot_of(777_001).is_none());
}

// ---------------------------------------------------------------------------
// Class point pools

use crate::game_loop::character::class_points;
use crate::network::server_packets::status_update_type as sut;

const DEATH_KNIGHT_HUMAN: i32 = 199;
const ASSASSIN_MALE_2: i32 = 223;
const ASSASSIN_MALE_3: i32 = 224;
const WARG_0: i32 = 247;

/// The pool entries of every `StatusUpdate` in `out`: `(visible, [(type,
/// value)])` per packet. Pool gauges are all ints.
fn gauges(out: &[Vec<u8>]) -> Vec<(bool, Vec<(u8, i32)>)> {
    out.iter()
        .filter(|p| p[0] == server_packets::opcodes::STATUS_UPDATE)
        .map(|p| {
            let visible = p[9] != 0;
            let n = p[10] as usize;
            let entries = (0..n)
                .map(|i| {
                    let at = 11 + i * 5;
                    (
                        p[at],
                        i32::from_le_bytes(p[at + 1..at + 5].try_into().unwrap()),
                    )
                })
                .collect();
            (visible, entries)
        })
        .collect()
}

#[test]
fn a_male_assassin_reaching_the_third_transfer_gets_one_point() {
    let (mut world, mut rx) = transfer_world(ASSASSIN_MALE_2, 76);

    class_change(&mut world, ASSASSIN_MALE_3);

    assert_eq!(class_of(&world).0, ASSASSIN_MALE_3);
    assert_eq!(class_points::points(&world, PLAYER).assassination, 1);
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_MAX)),
        "ExMax rides with the first AP maximum"
    );
    assert!(gauges(&out).contains(&(false, vec![(sut::MAX_AP, 100_000), (sut::CUR_AP, 1)])));
}

/// `computeStatusUpdate` only writes a gauge that moved, so a repeat set
/// sends an empty packet.
#[test]
fn a_gauge_goes_out_only_when_it_moved() {
    let (mut world, mut rx) = transfer_world(WARG_0, 20);

    class_points::set_wolf_points(&mut world, PLAYER, 300);
    class_points::set_wolf_points(&mut world, PLAYER, 300);
    class_points::set_wolf_points(&mut world, PLAYER, 5000);

    let g = gauges(&drain(&mut rx));
    assert_eq!(g[0].1, vec![(sut::MAX_WP, 1000), (sut::CUR_WP, 300)]);
    assert!(g[1].1.is_empty());
    assert_eq!(g[2].1, vec![(sut::CUR_WP, 1000)], "clamped to the cap");
}

#[test]
fn the_pool_survives_a_logout_through_the_variables() {
    let (mut world, mut rx) = transfer_world(WARG_0, 20);
    class_points::set_wolf_points(&mut world, PLAYER, 321);

    class_points::on_leave_world(&mut world, PLAYER);
    world
        .objects
        .remove_component::<crate::model::components::player::ClassPoints>(&PLAYER);
    drain(&mut rx);
    class_points::on_enter_world(&mut world, PLAYER);

    assert_eq!(class_points::points(&world, PLAYER).wolf, 321);
    let g = gauges(&drain(&mut rx));
    assert_eq!(g.len(), 2, "seeded, then restored");
    assert_eq!(g[1].1, vec![(sut::CUR_WP, 321)]);
}

/// Death Points (45352) sets the cap, and Devastating Mind (45300) tracks
/// every 100 points. The DP gauge is a visible update.
#[test]
fn death_points_follow_the_passive_and_drive_devastating_mind() {
    let (mut world, mut rx) = transfer_world(DEATH_KNIGHT_HUMAN, 80);
    world.data.skill_data = dist::skills_owned();
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(45352, 2);

    class_points::set_death_points(&mut world, PLAYER, 850);

    assert_eq!(
        class_points::points(&world, PLAYER).death,
        700,
        "level 2 caps at 700"
    );
    assert_eq!(
        crate::game_loop::skills::effects::maybe_buff_level(&world, PLAYER, 45300),
        Some(7)
    );
    assert!(
        gauges(&drain(&mut rx)).contains(&(true, vec![(sut::MAX_DP, 700), (sut::CUR_DP, 700)]))
    );

    class_points::set_death_points(&mut world, PLAYER, 40);
    assert_eq!(
        crate::game_loop::skills::effects::maybe_buff_level(&world, PLAYER, 45300),
        None,
        "below 100 the buff comes off"
    );
}

#[test]
fn a_death_knight_hit_on_a_monster_gains_two_points() {
    let (mut world, mut rx) = transfer_world(DEATH_KNIGHT_HUMAN, 80);
    spawn_targeted_monster(&mut world, &mut rx, 9101, 30);
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(45352, 1);
    class_points::set_death_points(&mut world, PLAYER, 10);

    class_points::on_hit_target(&mut world, PLAYER, 9101);

    assert_eq!(class_points::points(&world, PLAYER).death, 12);
}

// ---------------------------------------------------------------------------
// The class-change coupon

use crate::model::components::player::{
    CLASS_CHANGE_COUPON_ACTIVE, CLASS_CHANGE_COUPON_ITEM_ID, CLASS_CHANGE_HISTORY, PlayerVariables,
};

const COUPON: i32 = 103209;
const HUMAN_MAGE: i32 = 10;
const CARDINAL: i32 = 97;
const TRANQUILITY: i32 = 45530;
const EVENTIDE_MASTER: i32 = 88317;
const TRANQUILITY_MASTER: i32 = 88318;
const HEROIC_COUPON: i32 = 103051;
const LEGENDARY_COUPON: i32 = 103052;
/// Any stackable dist item serves as the extraction fee.
const COMMISSION: i32 = 57;

fn coupon_world(class_id: i32, level: i32) -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, rx, db) = transfer_world_db(class_id, level);
    world.data.class_change =
        crate::data::class_change_data::ClassChangeData::load_from(crate::data::DIST_GAME);
    world
        .objects
        .get_component_mut::<crate::model::components::space::ZoneFlags>(&PLAYER)
        .unwrap()
        .mask |= crate::data::zone_data::ZoneKind::Peace.bit();
    give_item(&mut world, PLAYER, 777_100, COUPON, 1);
    (world, rx, db)
}

fn var(world: &World, key: &str) -> Option<String> {
    world
        .objects
        .get_component::<PlayerVariables>(&PLAYER)
        .and_then(|v| v.get_str(key).map(str::to_string))
}

fn exchange(world: &mut World, class_id: i32, sex: i32, extract: bool, commission: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(class_id);
    w.write_i32(0); // race
    w.write_i32(sex);
    w.write_i32(0); // job group
    w.write_u8(extract as u8);
    w.write_i32(commission);
    on_packet(
        world,
        CID,
        ex_packet(cp::ex_opcodes::EX_CLASS_CHANGE, &w.into_bytes()),
    );
}

/// The last character save the DB thread was sent.
fn last_save(db: &mut db::CmdRx) -> Box<db::PlayerSaveData> {
    let mut last = None;
    while let Ok(cmd) = db.try_recv() {
        if let db::DbCommand::StorePlayer { save } = cmd {
            last = Some(save);
        }
    }
    last.expect("a StorePlayer")
}

fn use_coupon(world: &mut World) {
    let mut w = PacketWriter::new();
    w.write_i32(777_100);
    w.write_i32(0);
    let mut pkt = vec![cop::USE_ITEM];
    pkt.extend(w.into_bytes());
    on_packet(world, CID, pkt);
}

#[test]
fn the_coupon_opens_the_window_in_a_peace_zone_only() {
    let (mut world, mut rx, _db) = coupon_world(FIGHTER, 20);
    world
        .objects
        .get_component_mut::<crate::model::components::space::ZoneFlags>(&PLAYER)
        .unwrap()
        .mask = 0;

    use_coupon(&mut world);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_CAN_CHANGE_THE_CLASS_ONLY_IN_A_PEACEFUL_ZONE
    ));
    assert!(
        out.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_CLASS_CHANGE_FAIL))
    );
    assert_eq!(var(&world, CLASS_CHANGE_COUPON_ACTIVE), None);

    world
        .objects
        .get_component_mut::<crate::model::components::space::ZoneFlags>(&PLAYER)
        .unwrap()
        .mask |= crate::data::zone_data::ZoneKind::Peace.bit();
    // Past the UseItem flood window.
    world.tick += 10;
    use_coupon(&mut world);
    let ui = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_CLASS_CHANGE_UI_OPEN))
        .expect("the window opens");
    // One previous class (the current one), type 1, one empty history entry,
    // no extraction.
    let mut expect = PacketWriter::new();
    for v in [1, FIGHTER, 1, 1, FIGHTER, 0] {
        expect.write_i32(v);
    }
    expect.write_u8(0);
    assert_eq!(&ui[3..], &expect.into_bytes()[..]);
    assert_eq!(
        var(&world, CLASS_CHANGE_COUPON_ACTIVE).as_deref(),
        Some("true")
    );
    assert_eq!(
        var(&world, CLASS_CHANGE_COUPON_ITEM_ID).as_deref(),
        Some("103209")
    );
    assert_eq!(count_of_item(&world, PLAYER, COUPON), 1, "not spent yet");
}

#[test]
fn an_unarmed_class_change_is_refused() {
    let (mut world, mut rx, _db) = coupon_world(FIGHTER, 20);

    exchange(&mut world, HUMAN_MAGE, 1, false, 0);

    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_CLASS_CHANGE_FAIL))
    );
    assert_eq!(class_of(&world), (FIGHTER, FIGHTER));
}

/// The coupon rebuilds the character as the picked class and sex, with the
/// new class's skills only, spends the coupon and sends the client back to
/// character select.
#[test]
fn the_coupon_rebuilds_the_character_and_restarts_the_client() {
    let (mut world, mut rx, mut db) = coupon_world(FIGHTER, 20);
    use_coupon(&mut world);
    drain(&mut rx);

    exchange(&mut world, HUMAN_MAGE, 1, false, 0);

    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_ACQUIRE_SKILL_RESULT))
    );
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::RESTART_RESPONSE)
    );
    assert!(matches!(
        world.clients.get(&CID),
        Some(crate::session::ClientSession::Authenticated(_))
    ));

    let save = last_save(&mut db);
    assert_eq!(
        (save.base.class_id, save.base.base_class_id),
        (HUMAN_MAGE, HUMAN_MAGE)
    );
    assert_eq!(save.base.sex, 1);
    assert!(
        save.items.iter().all(|i| i.item_id != COUPON),
        "the coupon is spent"
    );
    assert!(
        save.variables
            .iter()
            .all(|(k, _)| k != CLASS_CHANGE_COUPON_ACTIVE && k != CLASS_CHANGE_COUPON_ITEM_ID)
    );
    let expected: std::collections::HashSet<i32> = world
        .data
        .skill_trees
        .all_available_skills(HUMAN_MAGE, 20, &Default::default(), true, false)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let saved: std::collections::HashSet<i32> = save.skills.iter().map(|s| s.0).collect();
    assert_eq!(saved, expected, "the old skills are gone");
}

/// A Cardinal leaving without extracting keeps its Tranquility in history.
#[test]
fn a_cardinal_leaving_without_extraction_keeps_its_history() {
    let (mut world, mut rx, mut db) = coupon_world(CARDINAL, 80);
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(TRANQUILITY, 1);
    use_coupon(&mut world);
    drain(&mut rx);

    exchange(&mut world, HUMAN_MAGE, 0, false, 0);

    let save = last_save(&mut db);
    let history = save
        .variables
        .iter()
        .find(|(k, _)| k == &format!("{CLASS_CHANGE_HISTORY}{CARDINAL}"))
        .map(|(_, v)| v.clone());
    assert_eq!(history.as_deref(), Some("45530,1,0"));
}

/// Extracting a Cardinal's Eventide line pays the legendary coupon for
/// Eventide and the heroic one for Tranquility Master, for one commission.
#[test]
fn a_cardinal_extracting_gets_a_coupon_per_skill() {
    let (mut world, mut rx, mut db) = coupon_world(CARDINAL, 80);
    {
        let book = &mut world
            .objects
            .get_component_mut::<SkillBook>(&PLAYER)
            .unwrap()
            .0;
        book.insert(TRANQUILITY_MASTER, 1);
        book.insert(EVENTIDE_MASTER, 1);
    }
    give_item(&mut world, PLAYER, 777_101, COMMISSION, 3);
    use_coupon(&mut world);
    drain(&mut rx);

    exchange(&mut world, HUMAN_MAGE, 0, true, COMMISSION);

    let save = last_save(&mut db);
    let count = |id: i32| -> i64 {
        save.items
            .iter()
            .filter(|i| i.item_id == id)
            .map(|i| i.count)
            .sum()
    };
    assert_eq!(count(LEGENDARY_COUPON), 1);
    assert_eq!(count(HEROIC_COUPON), 1);
    assert_eq!(count(COMMISSION), 2, "one commission");
    assert!(
        save.variables
            .iter()
            .all(|(k, _)| !k.starts_with(CLASS_CHANGE_HISTORY)),
        "extracted, so no history"
    );
}

/// Any other class's high-grade skill is its highest tree skill taught by a
/// 4-star book (an enchant item worth 300000 exp at star 4); leaving keeps
/// levels 1 and 2 of it in history.
#[test]
fn a_four_star_book_skill_is_kept_in_history() {
    const BOOK_SKILL: i32 = 9600;
    const BOOK: i32 = 93387;
    let (mut world, mut rx, mut db) = coupon_world(WARRIOR, 80);
    for level in 1..=2 {
        world
            .data
            .skill_data
            .insert_for_test(crate::model::skill::Skill {
                id: BOOK_SKILL,
                level,
                ..Default::default()
            });
        world.data.skill_trees.insert_for_test(
            WARRIOR,
            crate::data::skill_tree::SkillLearn {
                skill_id: BOOK_SKILL,
                skill_level: level,
                get_level: 76,
                required_items: vec![(BOOK, 1)],
                ..Default::default()
            },
        );
    }
    world.data.skill_enchant.insert_item_for_test(
        4,
        crate::data::skill_enchant_data::EnchantItemExp {
            id: BOOK,
            exp: 300_000,
            star_level: 4,
        },
    );
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(BOOK_SKILL, 2);
    use_coupon(&mut world);
    drain(&mut rx);

    exchange(&mut world, HUMAN_MAGE, 0, false, 0);

    let save = last_save(&mut db);
    let history = save
        .variables
        .iter()
        .find(|(k, _)| k == &format!("{CLASS_CHANGE_HISTORY}{WARRIOR}"))
        .map(|(_, v)| v.clone());
    assert_eq!(history.as_deref(), Some("9600,1,0|9600,2,0"));
}

#[test]
fn disarm_unusable_equipment_takes_off_what_the_class_cannot_hold() {
    use crate::data::item_data::kinds::WeaponType;
    let (mut world, mut rx) = transfer_world(WARRIOR, 40);
    let ancient = weapon_of(&world, WeaponType::AncientSword);
    give_item(&mut world, PLAYER, 777_002, ancient, 1);
    let open = crate::model::inventory::OpenSlots::of_player(true, &Default::default());
    {
        let World { objects, data, .. } = &mut world;
        objects
            .get_component_mut::<Inventory>(&PLAYER)
            .unwrap()
            .equip_item(&data.item_data, 777_002, open);
    }
    drain(&mut rx);

    crate::game_loop::character::class_change::disarm_unusable_equipment(&mut world, PLAYER);

    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    assert!(inv.paperdoll_slot_of(777_002).is_none());
    assert!(has_sm(&drain(&mut rx), sm_ids::S1_HAS_BEEN_UNEQUIPPED));
}
