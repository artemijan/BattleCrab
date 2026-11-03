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
