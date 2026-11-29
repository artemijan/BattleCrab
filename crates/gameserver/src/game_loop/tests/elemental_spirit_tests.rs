use super::*;

use crate::data::elemental_spirit_data::{ElementalSpiritData, FIRE, WATER, WIND};
use crate::db::SpiritRow;
use crate::game_loop::character::elemental_spirits as spirits;
use crate::model::components::player::ElementalSpirits;
use crate::model::stats::Stat;

const PLAYER: i32 = 9871;

fn spirit_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = crate::data::dist::items_owned();
    world.data.elemental_spirits = ElementalSpiritData::load_from(crate::data::DIST_GAME);
    world.id_pool = 0x4100_0000..0x4100_0200;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    drain(&mut rx);
    (world, rx)
}

fn state(world: &World) -> ElementalSpirits {
    world
        .objects
        .get_component::<ElementalSpirits>(&PLAYER)
        .cloned()
        .unwrap_or_default()
}

fn set_stored(world: &mut World, stored: Vec<SpiritRow>) {
    world.objects.add_components(
        &PLAYER,
        ElementalSpirits {
            stored,
            ..Default::default()
        },
    );
}

fn ex_bodies(out: &[Vec<u8>], sub: i16) -> Vec<Vec<u8>> {
    out.iter()
        .filter(|p| is_ex(p, sub))
        .map(|p| p[3..].to_vec())
        .collect()
}

/// A character with no stored spirits gets a stage-1 spirit per element,
/// fire active: one attack-type packet per spirit, then `UserInfo`. The
/// save then writes all four.
#[test]
fn a_first_init_makes_four_spirits_with_fire_active() {
    let (mut world, mut rx) = spirit_world();
    assert_eq!(state(&world).rows(), None, "dormant until init");

    spirits::init(&mut world, PLAYER);
    let s = state(&world);
    let rows = s.rows().expect("initialised");
    assert_eq!(rows.len(), 4);
    assert!(
        rows.iter()
            .all(|r| (r.stage, r.level, r.experience) == (1, 1, 0))
    );
    assert_eq!(s.active, FIRE);
    assert_eq!(
        rows.iter().map(|r| r.in_use).collect::<Vec<_>>(),
        [true, false, false, false]
    );
    let out = drain(&mut rx);
    assert_eq!(
        ex_bodies(
            &out,
            server_packets::opcodes::EX_ELEMENTAL_SPIRIT_ATTACK_TYPE
        ),
        vec![vec![1u8]; 4]
    );
    assert!(out.iter().any(|p| p[0] == 0x32), "UserInfo");
    assert!(
        ex_bodies(&out, server_packets::opcodes::EX_ELEMENTAL_SPIRIT_INFO).is_empty(),
        "a fresh set sends no window update"
    );
}

/// Stored rows come back with their exp capped at the level's, the one in
/// use active, and a window update plus the attack type (wind as 4).
#[test]
fn stored_spirits_load_on_init() {
    let (mut world, mut rx) = spirit_world();
    set_stored(
        &mut world,
        vec![
            SpiritRow {
                level: 2,
                experience: 999_999,
                ..SpiritRow::new(FIRE)
            },
            SpiritRow {
                in_use: true,
                ..SpiritRow::new(WIND)
            },
        ],
    );
    spirits::init(&mut world, PLAYER);
    let s = state(&world);
    assert_eq!(s.active, WIND);
    assert_eq!(
        s.get(FIRE).map(|r| r.experience),
        Some(135_313),
        "Ignis level 2's cap"
    );
    assert!(s.get(WATER).is_none(), "no row, no spirit");
    let out = drain(&mut rx);
    let info = ex_bodies(&out, server_packets::opcodes::EX_ELEMENTAL_SPIRIT_INFO);
    assert_eq!(info.len(), 1);
    assert_eq!(&info[0][..2], &[0, 2], "an update of the two spirits held");
    assert_eq!(
        ex_bodies(
            &out,
            server_packets::opcodes::EX_ELEMENTAL_SPIRIT_ATTACK_TYPE
        ),
        vec![vec![4u8]]
    );
}

fn talent_packet(spirit_type: u8, points: [u8; 4]) -> Vec<u8> {
    let mut b = vec![spirit_type, 4];
    for (i, p) in points.iter().enumerate() {
        b.extend([i as u8, *p]);
    }
    b
}

/// A stage-1 spirit at level 3 has 3 points. Each characteristic is spent
/// against what the ones before it left: 2 attack lands, 2 defence does not.
#[test]
fn characteristics_spend_against_what_is_left() {
    let (mut world, mut rx) = spirit_world();
    set_stored(
        &mut world,
        vec![SpiritRow {
            level: 3,
            in_use: true,
            ..SpiritRow::new(FIRE)
        }],
    );
    spirits::init(&mut world, PLAYER);
    drain(&mut rx);

    spirits::handle_set_talent(&mut world, 1, &talent_packet(1, [2, 2, 0, 0]));
    let s = state(&world).get(FIRE).copied().unwrap();
    assert_eq!((s.attack_points, s.defense_points), (2, 0));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::CHARACTERISTICS_WERE_APPLIED_SUCCESSFULLY
    ));
    let reply = &ex_bodies(
        &out,
        server_packets::opcodes::EX_ELEMENTAL_SPIRIT_SET_TALENT,
    )[0];
    assert_eq!(&reply[..3], &[1, 1, 1], "applied, fire, fire");

    // One point left; asking for two applies nothing.
    spirits::handle_set_talent(&mut world, 1, &talent_packet(1, [0, 0, 2, 0]));
    let out = drain(&mut rx);
    assert_eq!(
        ex_bodies(
            &out,
            server_packets::opcodes::EX_ELEMENTAL_SPIRIT_SET_TALENT
        ),
        vec![vec![0u8, 1]]
    );
}

/// The reset costs 50000 adena and is refused in battle; without the adena
/// nothing changes.
#[test]
fn the_characteristics_reset() {
    let (mut world, mut rx) = spirit_world();
    set_stored(
        &mut world,
        vec![SpiritRow {
            level: 3,
            attack_points: 3,
            in_use: true,
            ..SpiritRow::new(FIRE)
        }],
    );
    spirits::init(&mut world, PLAYER);
    drain(&mut rx);
    let points = |world: &World| state(world).get(FIRE).unwrap().attack_points;

    spirits::handle_init_talent(&mut world, 1, &[1]);
    assert_eq!(points(&world), 3, "no adena");
    drain(&mut rx);

    inventory::add_inventory_item(&mut world, PLAYER, crate::data::item_data::ADENA_ID, 60_000)
        .unwrap();
    crate::game_loop::combat::refresh_attack_stance(&mut world, PLAYER);
    drain(&mut rx);
    spirits::handle_init_talent(&mut world, 1, &[1]);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::UNABLE_TO_RESET_THE_SPIRIT_ATTRIBUTES_WHILE_IN_BATTLE
    ));
    assert_eq!(points(&world), 3);

    world.tick += 1000;
    spirits::handle_init_talent(&mut world, 1, &[1]);
    assert_eq!(points(&world), 0);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::RESET_THE_SELECTED_SPIRIT_S_CHARACTERISTICS_SUCCESSFULLY
    ));

    spirits::handle_init_talent(&mut world, 1, &[2]);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::NO_SPIRITS_ARE_AVAILABLE
    ));
}

/// `UserInfo`'s ATT_SPIRITS: each element's stat over its spirit's value.
/// Ignis at level 2 with 1 point is 13 + 5 attack and 15 defence; a +50 fire
/// attack lifts it to 68; the other elements have only their stats.
#[test]
fn user_info_carries_the_spirit_stats() {
    let (mut world, _rx) = spirit_world();
    set_stored(
        &mut world,
        vec![SpiritRow {
            level: 2,
            attack_points: 1,
            in_use: true,
            ..SpiritRow::new(FIRE)
        }],
    );
    spirits::init(&mut world, PLAYER);
    set_add_modifier(&mut world, PLAYER, Stat::ElementalSpiritFireAttack, 50.0);
    set_add_modifier(&mut world, PLAYER, Stat::ElementalSpiritEarthDefense, 7.0);
    let pkt = crate::game_loop::character::player_info::user_info_packet(&world, PLAYER).unwrap();
    let mut block = 34i16.to_le_bytes().to_vec();
    for v in [68i32, 0, 0, 0, 15, 0, 0, 7] {
        block.extend(v.to_le_bytes());
    }
    assert!(pkt.windows(block.len()).any(|w| w == block), "ATT_SPIRITS");
}

/// Svein refuses below level 76 or the third class; past that he grows any
/// seed (stage 0) and opens the window.
#[test]
fn svein_grows_the_seeds() {
    let (mut world, mut rx) = spirit_world();
    assert_eq!(
        spirits::learn_from_svein(&mut world, PLAYER),
        "no-3rdClass.htm"
    );

    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[0]);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .level = 76;
    set_stored(
        &mut world,
        vec![SpiritRow {
            stage: 0,
            in_use: true,
            ..SpiritRow::new(FIRE)
        }],
    );
    drain(&mut rx);
    assert_eq!(spirits::learn_from_svein(&mut world, PLAYER), "learn.htm");
    assert_eq!(state(&world).get(FIRE).map(|s| s.stage), Some(1));
    let out = drain(&mut rx);
    let info = ex_bodies(&out, server_packets::opcodes::EX_ELEMENTAL_SPIRIT_INFO);
    assert_eq!(info.last().map(|i| i[0]), Some(1), "the window opens");
    assert_eq!(spirits::learn_from_svein(&mut world, PLAYER), "already.htm");
}

/// `ElementalSpiritAttack`/`Defense` pump the `<type>` element's stat;
/// `SpiritExpModify` the spirit exp bonus.
#[test]
fn the_spirit_effects_parse_onto_their_stats() {
    use crate::model::skill::effects::SkillEffect;
    use crate::model::stats::StatModifierType;
    let skills = crate::data::dist::skills();
    let has = |id: i32, stat: Stat, amount: f64, mode: StatModifierType| {
        skills.get(id, 1).unwrap().effects.iter().any(|e| {
            matches!(e, SkillEffect::StatModifier(m)
                if m.stat == stat && m.amount == amount && m.mode == mode)
        })
    };
    assert!(has(
        51130,
        Stat::ElementalSpiritFireAttack,
        50.0,
        StatModifierType::Diff
    ));
    assert!(has(
        51131,
        Stat::ElementalSpiritWaterAttack,
        50.0,
        StatModifierType::Diff
    ));
    assert!(has(
        51126,
        Stat::ElementalSpiritBonusExp,
        30.0,
        StatModifierType::Per
    ));
}

fn live_fire(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, fire: SpiritRow) {
    set_stored(
        world,
        vec![SpiritRow {
            in_use: true,
            ..fire
        }],
    );
    spirits::init(world, PLAYER);
    drain(rx);
}

fn fire(world: &World) -> SpiritRow {
    state(world).get(FIRE).copied().unwrap()
}

/// Past the level's cap the spirit levels up with its lines, the window,
/// the attack type and `UserInfo`; a full last level takes no more; a gain
/// past the last cap stops at it.
#[test]
fn spirit_exp_levels_up_and_caps() {
    let (mut world, mut rx) = spirit_world();
    live_fire(
        &mut world,
        &mut rx,
        SpiritRow {
            experience: 50_000,
            ..SpiritRow::new(FIRE)
        },
    );

    spirits::add_experience(&mut world, PLAYER, FIRE, 9300);
    assert_eq!((fire(&world).level, fire(&world).experience), (2, 59_300));
    let out = drain(&mut rx);
    let mut get_exp = vec![1u8];
    get_exp.extend(59_300i64.to_le_bytes());
    assert_eq!(
        ex_bodies(&out, server_packets::opcodes::EX_ELEMENTAL_SPIRIT_GET_EXP),
        vec![get_exp]
    );
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_HAVE_ACQUIRED_S1_S2_ATTRIBUTE_XP
    ));
    assert!(has_sm(
        &out,
        server_packets::sm_ids::S1_ATTRIBUTE_SPIRIT_HAS_REACHED_LV_S2
    ));
    assert_eq!(
        ex_bodies(&out, server_packets::opcodes::EX_ELEMENTAL_SPIRIT_INFO).len(),
        1
    );
    assert!(out.iter().any(|p| p[0] == 0x32), "UserInfo");

    // Level 10's cap is 2260211: the gain stops there, and then none lands.
    let mut spirits_now = state(&world);
    *spirits_now.get_mut(FIRE).unwrap() = SpiritRow {
        level: 10,
        experience: 2_260_000,
        in_use: true,
        ..SpiritRow::new(FIRE)
    };
    world.objects.add_components(&PLAYER, spirits_now);
    spirits::add_experience(&mut world, PLAYER, FIRE, 9300);
    assert_eq!(
        (fire(&world).level, fire(&world).experience),
        (10, 2_260_211)
    );
    drain(&mut rx);
    spirits::add_experience(&mut world, PLAYER, FIRE, 9300);
    assert_eq!(fire(&world).experience, 2_260_211);
    assert!(drain(&mut rx).is_empty());
}

fn absorb_packet(spirit_type: u8, item_id: i32, amount: i32) -> Vec<u8> {
    let mut b = vec![spirit_type];
    b.extend(1i32.to_le_bytes());
    b.extend(item_id.to_le_bytes());
    b.extend(amount.to_le_bytes());
    b
}

/// Absorbing takes the items for their exp; an item the spirit doesn't
/// absorb fails without a line, a short stack with one, and battle and a
/// store refuse. The info window lists the item and the count held.
#[test]
fn absorbing_items() {
    let (mut world, mut rx) = spirit_world();
    live_fire(&mut world, &mut rx, SpiritRow::new(FIRE));
    inventory::add_inventory_item(&mut world, PLAYER, 91036, 3).unwrap();
    drain(&mut rx);

    spirits::handle_absorb_info(&mut world, 1, &[0, 1]);
    let info = &ex_bodies(
        &drain(&mut rx),
        server_packets::opcodes::EX_ELEMENTAL_SPIRIT_ABSORB_INFO,
    )[0];
    assert_eq!(&info[..3], &[1, 1, 1], "found, fire, stage 1");
    let mut tail = 1i32.to_le_bytes().to_vec();
    tail.extend(91036i32.to_le_bytes());
    tail.extend(3i32.to_le_bytes());
    tail.extend(9300i32.to_le_bytes());
    assert!(info.ends_with(&tail));

    spirits::handle_absorb(&mut world, 1, &absorb_packet(1, 91035, 1));
    let out = drain(&mut rx);
    assert_eq!(
        ex_bodies(&out, server_packets::opcodes::EX_ELEMENTAL_SPIRIT_ABSORB),
        vec![vec![0u8, 1]]
    );
    assert!(!out.iter().any(|p| p[0] == 0x62), "no line");

    spirits::handle_absorb(&mut world, 1, &absorb_packet(1, 91036, 5));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::NOT_ENOUGH_INGREDIENTS_TO_ABSORB
    ));

    crate::game_loop::combat::refresh_attack_stance(&mut world, PLAYER);
    drain(&mut rx);
    spirits::handle_absorb(&mut world, 1, &absorb_packet(1, 91036, 2));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::UNABLE_TO_ABSORB_DURING_BATTLE
    ));
    world.tick += 1000;

    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .store_type = 1;
    spirits::handle_absorb(&mut world, 1, &absorb_packet(1, 91036, 2));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::CANNOT_EVOLVE_ABSORB_EXTRACT_WHILE_USING_THE_PRIVATE_STORE_WORKSHOP
    ));
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .store_type = 0;
    assert_eq!(fire(&world).experience, 0);

    spirits::handle_absorb(&mut world, 1, &absorb_packet(1, 91036, 2));
    assert_eq!(fire(&world).experience, 18_600);
    assert_eq!(inventory::count_of(&world, PLAYER, 91036), 1);
    let out = drain(&mut rx);
    assert!(has_sm(&out, server_packets::sm_ids::SUCCESSFUL_ABSORPTION));
    assert_eq!(
        &ex_bodies(&out, server_packets::opcodes::EX_ELEMENTAL_SPIRIT_ABSORB)[0][..3],
        &[1, 1, 1]
    );
}

/// Extracting at level 3 with 200000 exp gives round(4.0) + 135313 / 50000
/// = 6 fragments for 100000 adena; the spirit drops to level 2 at level 1's
/// cap and loses its points. Below level 2 there is nothing to extract.
#[test]
fn extracting_fragments() {
    let (mut world, mut rx) = spirit_world();
    live_fire(
        &mut world,
        &mut rx,
        SpiritRow {
            level: 3,
            experience: 200_000,
            attack_points: 2,
            ..SpiritRow::new(FIRE)
        },
    );

    spirits::handle_extract_info(&mut world, 1, &[1]);
    let mut info = vec![1u8, 1, 1];
    for v in [57, 100_000, 91040, 6] {
        info.extend(i32::to_le_bytes(v));
    }
    assert_eq!(
        ex_bodies(
            &drain(&mut rx),
            server_packets::opcodes::EX_ELEMENTAL_SPIRIT_EXTRACT_INFO
        ),
        vec![info]
    );

    spirits::handle_extract(&mut world, 1, &[1]);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::NOT_ENOUGH_MATERIALS_FOR_EXTRACTION
    ));
    assert_eq!(fire(&world).level, 3);

    inventory::add_inventory_item(
        &mut world,
        PLAYER,
        crate::data::item_data::ADENA_ID,
        150_000,
    )
    .unwrap();
    drain(&mut rx);
    spirits::handle_extract(&mut world, 1, &[1]);
    let s = fire(&world);
    assert_eq!((s.level, s.experience, s.attack_points), (2, 57_713, 0));
    assert_eq!(inventory::count_of(&world, PLAYER, 91040), 6);
    assert_eq!(inventory::adena(&world, PLAYER), 50_000);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::EXTRACTED_S1_S2_SUCCESSFULLY
    ));
    assert_eq!(
        &ex_bodies(&out, server_packets::opcodes::EX_ELEMENTAL_SPIRIT_EXTRACT)[0][..2],
        &[1, 1]
    );

    let mut spirits_now = state(&world);
    spirits_now.get_mut(FIRE).unwrap().level = 1;
    world.objects.add_components(&PLAYER, spirits_now);
    spirits::handle_extract(&mut world, 1, &[1]);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::NOT_ENOUGH_ATTRIBUTE_XP_FOR_EXTRACTION
    ));
}

/// A full level-10 spirit evolves for its items into stage 2 at level 1;
/// short of an item nothing is taken; a spirit not yet full cannot evolve.
#[test]
fn evolving_a_stage() {
    let (mut world, mut rx) = spirit_world();
    live_fire(
        &mut world,
        &mut rx,
        SpiritRow {
            level: 10,
            experience: 2_260_210,
            ..SpiritRow::new(FIRE)
        },
    );

    spirits::handle_evolution_info(&mut world, 1, &[1]);
    let info = &ex_bodies(
        &drain(&mut rx),
        server_packets::opcodes::EX_ELEMENTAL_SPIRIT_EVOLUTION_INFO,
    )[0];
    assert_eq!(info[0], 1);
    assert_eq!(&info[1..5], &13566i32.to_le_bytes(), "Ignis' npc");
    assert_eq!(&info[9..13], &1i32.to_le_bytes(), "stage 1");
    assert_eq!(&info[21..25], &2i32.to_le_bytes(), "two items");

    spirits::handle_evolution(&mut world, 1, &[1]);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::THIS_SPIRIT_CANNOT_EVOLVE
    ));

    let mut spirits_now = state(&world);
    spirits_now.get_mut(FIRE).unwrap().experience = 2_260_211;
    world.objects.add_components(&PLAYER, spirits_now);
    inventory::add_inventory_item(
        &mut world,
        PLAYER,
        crate::data::item_data::ADENA_ID,
        1_000_000,
    )
    .unwrap();
    drain(&mut rx);
    spirits::handle_evolution(&mut world, 1, &[1]);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::NOT_ENOUGH_INGREDIENTS_FOR_EVOLUTION
    ));
    assert_eq!(inventory::adena(&world, PLAYER), 1_000_000);

    inventory::add_inventory_item(&mut world, PLAYER, 91032, 1).unwrap();
    drain(&mut rx);
    spirits::handle_evolution(&mut world, 1, &[1]);
    let s = fire(&world);
    assert_eq!((s.stage, s.level, s.experience), (2, 1, 0));
    assert_eq!(inventory::adena(&world, PLAYER), 0);
    assert_eq!(inventory::count_of(&world, PLAYER, 91032), 0);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::S1_HAS_EVOLVED_TO_LV_S2
    ));
    assert_eq!(
        &ex_bodies(&out, server_packets::opcodes::EX_ELEMENTAL_SPIRIT_EVOLUTION)[0][..3],
        &[1, 1, 1]
    );
}

/// `AddSpiritExp`: 92000 feeds the fire spirit 9300 and is used up.
#[test]
fn the_spirit_exp_item() {
    let (mut world, mut rx) = spirit_world();
    assert_eq!(
        world.data.item_data.get(92000).map(|t| t.handler),
        Some(crate::data::item_data::kinds::ItemHandler::AddSpiritExp)
    );
    live_fire(&mut world, &mut rx, SpiritRow::new(FIRE));
    inventory::add_inventory_item(&mut world, PLAYER, 92000, 2).unwrap();
    let oid = item_oid(&world, PLAYER, 92000);
    spirits::use_add_spirit_exp(&mut world, 1, PLAYER, oid);
    assert_eq!(fire(&world).experience, 9300);
    assert_eq!(inventory::count_of(&world, PLAYER, 92000), 1);
}

/// A kill of a water npc with spirit exp feeds the wind spirit its share
/// times the bonus while a spirit is active; an npc of no element feeds
/// none.
#[test]
fn kills_feed_the_superior_spirit() {
    const MOB: i32 = 0x2200_0001;
    let (mut world, mut rx) = spirit_world();
    spirits::init(&mut world, PLAYER);
    let mut t = crate::data::npc_data::default_template(20500);
    t.type_name = "Monster".into();
    t.level = 1;
    t.attribute_exp = 1000;
    t.element = WATER;
    world.data.npc_data.insert_for_test(t.clone());
    add_test_npc(&mut world, MOB, 20500, "Monster", 1, 60, 0, 0);
    drain(&mut rx);

    set_add_modifier(&mut world, PLAYER, Stat::ElementalSpiritBonusExp, 0.5);
    spirits::reward_attribute_exp(&mut world, PLAYER, MOB, &t, 300.0, 1000.0);
    assert_eq!(state(&world).get(WIND).unwrap().experience, 450);

    add_hate(&mut world, MOB, PLAYER, 100.0, 300.0);
    crate::game_loop::death::calculate_rewards(&mut world, MOB, PLAYER);
    assert_eq!(state(&world).get(WIND).unwrap().experience, 1950);

    t.element = 0;
    spirits::reward_attribute_exp(&mut world, PLAYER, MOB, &t, 300.0, 1000.0);
    assert_eq!(state(&world).get(WIND).unwrap().experience, 1950);
}

const MOB: i32 = 0x2200_0002;

/// A water monster next to a player whose fire spirit is active.
fn water_mob(world: &mut World) {
    let mut t = crate::data::npc_data::default_template(20501);
    t.type_name = "Monster".into();
    t.level = 1;
    t.element = WATER;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(world, MOB, 20501, "Monster", 1, 60, 0, 0);
}

/// `calcSpiritElementalDamage` against an npc: Ignis at level 1 attacks
/// for 10, plus `Rnd.get(-2, 6)`; the npc's element is not its own, so the
/// defence is 0. Fire does not beat water: |10 × 0.8| × 1.1 and a 1.1
/// bonus. Against a fire npc the defence is 100.
#[test]
fn spirit_damage_against_an_npc() {
    use crate::model::formulas::elemental_spirit::spirit_pve_damage;
    let (mut world, mut rx) = spirit_world();
    spirits::init(&mut world, PLAYER);
    water_mob(&mut world);
    drain(&mut rx);

    // No crit (999 against 10), `Rnd.get(-2, 6)` = 0.
    world.force_rolls([999, 2]);
    let hit = spirits::spirit_hit(&world, PLAYER, MOB, 100.0);
    assert!(!hit.crit);
    assert_eq!(
        hit.damage,
        spirit_pve_damage(FIRE, WATER, 10.0, 1.0, None, 100.0)
    );
    assert!((hit.damage - (8.8 + 100.0) * 1.1 / 128.8f64.ln()).abs() < 1e-9);

    // A crit (0 < 10), `Rnd.get(-2, 6)` = 6, `Rnd.get(-10, 30)` = 30.
    world.force_rolls([0, 8, 40]);
    let hit = spirits::spirit_hit(&world, PLAYER, MOB, 100.0);
    assert!(hit.crit);
    assert_eq!(
        hit.damage,
        spirit_pve_damage(FIRE, WATER, 16.0, 1.0, Some(30), 100.0)
    );

    world
        .data
        .npc_data
        .insert_for_test(crate::data::npc_data::NpcTemplate {
            element: FIRE,
            ..world.data.npc_data.get(20501).unwrap().clone()
        });
    world.force_rolls([999, 2]);
    let hit = spirits::spirit_hit(&world, PLAYER, MOB, 100.0);
    assert_eq!(
        hit.damage,
        spirit_pve_damage(FIRE, FIRE, -90.0, 1.0, None, 100.0)
    );

    // Without spirits there is none, and nothing is rolled.
    let (world, _rx) = spirit_world();
    assert_eq!(
        spirits::spirit_hit(&world, PLAYER, MOB, 100.0),
        spirits::SpiritHit::default()
    );
}

/// A hit on a water monster with fire active carries the attribute damage
/// line and switches to wind. With wind active Java compares against water,
/// not wind, so the next hit switches again.
#[test]
fn a_hit_names_the_attribute_damage_and_switches_the_spirit() {
    let (mut world, mut rx) = spirit_world();
    spirits::init(&mut world, PLAYER);
    water_mob(&mut world);
    drain(&mut rx);

    crate::game_loop::combat::apply_physical_damage(
        &mut world,
        PLAYER,
        MOB,
        10.0,
        crate::game_loop::combat::DamageHit::default(),
    );
    assert_eq!(state(&world).active, WIND);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::S1_HAS_DEALT_S3_DAMAGE_TO_S2_S4_ATTRIBUTE_DAMAGE
    ));
    assert!(!has_sm(
        &out,
        server_packets::sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2
    ));
    assert_eq!(
        ex_bodies(
            &out,
            server_packets::opcodes::EX_ELEMENTAL_SPIRIT_ATTACK_TYPE
        ),
        vec![vec![4u8]; 4]
    );

    crate::game_loop::combat::apply_physical_damage(
        &mut world,
        PLAYER,
        MOB,
        10.0,
        crate::game_loop::combat::DamageHit::default(),
    );
    assert_eq!(
        ex_bodies(
            &drain(&mut rx),
            server_packets::opcodes::EX_ELEMENTAL_SPIRIT_ATTACK_TYPE
        ),
        vec![vec![4u8]; 4],
        "switched again"
    );
}

/// The spirit critical line names the active spirit.
#[test]
fn the_spirit_critical_line() {
    let (mut world, mut rx) = spirit_world();
    spirits::init(&mut world, PLAYER);
    water_mob(&mut world);
    drain(&mut rx);
    world.force_rolls([0]);
    crate::game_loop::combat::apply_physical_damage(
        &mut world,
        PLAYER,
        MOB,
        10.0,
        crate::game_loop::combat::DamageHit::default(),
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::S1_ATTACK_CRITICAL_IS_ACTIVATED
    ));
}
