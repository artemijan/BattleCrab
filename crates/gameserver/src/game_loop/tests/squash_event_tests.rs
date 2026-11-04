//! The seed-and-nectar events: Squash Event, Watermelon Ninja and Merry
//! Squashmas.

use super::*;
use crate::game_loop::character::inventory;
use crate::model::components::combat::{CoreAiDisabled, Immobilized};
use crate::model::components::player::AdminFlags;
use crate::model::components::stats::Vitals;

const ME: i32 = 6401;

fn setup() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db_tx, db_rx, _link_rx) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4700_0000..0x4700_1000;
    world.cfg.character.auto_loot = true;
    let rx = ingame_player(&mut world, 1, ME, 83400, 148600, -3400);
    (world, db_rx, rx)
}

fn plant(world: &mut World, npc_id: i32) -> i32 {
    crate::game_loop::npc::spawn_npc_at(world, npc_id, 83450, 148600, -3400, 0).unwrap()
}

fn standing(world: &World, npc_id: i32) -> usize {
    world.npcs_by_id.get(&npc_id).map_or(0, Vec::len)
}

fn invul(world: &World, npc: i32) -> bool {
    world
        .objects
        .get_component::<AdminFlags>(&npc)
        .is_some_and(|f| f.invul)
}

fn hp(world: &World, npc: i32) -> f64 {
    world.objects.get_component::<Vitals>(&npc).unwrap().cur_hp
}

/// A plant stands still, never fights, and only the large ones start
/// invulnerable.
#[test]
fn a_squash_spawns_frozen() {
    let (mut world, _db_rx, _rx) = setup();
    let young = plant(&mut world, 12774);
    let large = plant(&mut world, 12778);
    for npc in [young, large] {
        assert!(world.objects.has_component::<Immobilized>(&npc));
        assert!(world.objects.has_component::<CoreAiDisabled>(&npc));
    }
    assert!(!invul(&world, young));
    assert!(invul(&world, large));
}

/// Nectar under 10 grows the young squash into the high-quality one; Merry
/// Squashmas' roll under 5 brings both the best and the middle squash.
#[test]
fn nectar_grows_the_squash() {
    let (mut world, _db_rx, _rx) = setup();
    let young = plant(&mut world, 12774);
    world.force_rolls([5]);
    crate::game_loop::quests::notify_skill_see(&mut world, ME, young, 12774, 2005);
    assert!(!world.objects.contains_id(&young));
    assert_eq!(standing(&world, 12775), 1);

    let snowy = plant(&mut world, 13399);
    world.force_rolls([3]);
    crate::game_loop::quests::notify_skill_see(&mut world, ME, snowy, 13399, 17110);
    assert_eq!(standing(&world, 13402), 1);
    assert_eq!(standing(&world, 13401), 1);
    // Another skill does nothing.
    let other = plant(&mut world, 12774);
    crate::game_loop::quests::notify_skill_see(&mut world, ME, other, 12774, 1011);
    assert!(world.objects.contains_id(&other));
}

/// A large squash blocks the hit that unlocks it; a chrono weapon clears the
/// invulnerability and takes 10 more, any other weapon sets it back.
#[test]
fn a_large_squash_needs_a_chrono_weapon() {
    let (mut world, _db_rx, _rx) = setup();
    let large = plant(&mut world, 12778);
    let full = hp(&world, large);
    crate::game_loop::combat::npc_receive_damage(
        &mut world,
        large,
        ME,
        50.0,
        crate::game_loop::combat::DamageHit::default(),
    );
    assert_eq!(hp(&world, large), full, "the invulnerable squash blocks it");
    grant_and_equip(&mut world, ME, 1, 4202);
    // No bark (20% roll misses).
    world.force_rolls([99]);
    crate::game_loop::quests::notify_attack(&mut world, ME, large, 12778, None, false);
    assert!(!invul(&world, large));
    assert_eq!(hp(&world, large), full - 10.0);
}

/// A watermelon hit without a weapon drops to 0 HP and stays alive.
#[test]
fn a_bare_handed_watermelon_hit_leaves_it_at_zero() {
    let (mut world, _db_rx, _rx) = setup();
    let melon = plant(&mut world, 13272);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&melon) {
        v.cur_hp = 20.0;
    }
    world.force_rolls([99]);
    crate::game_loop::quests::notify_attack(&mut world, ME, melon, 13272, None, false);
    assert_eq!(hp(&world, melon), 0.0);
    assert!(!crate::game_loop::helpers::is_dead(&world, melon));
}

/// Watermelon nectar needs the seed targeted; under 5 it grows fully.
#[test]
fn watermelon_nectar_needs_the_target() {
    let (mut world, _db_rx, _rx) = setup();
    let seed = plant(&mut world, 13271);
    // No bark; untargeted, so no grow roll either.
    world.force_rolls([99]);
    crate::game_loop::quests::notify_skill_see(&mut world, ME, seed, 13271, 2005);
    assert!(world.objects.contains_id(&seed), "not targeted");
    crate::game_loop::combat::target::set_target(&mut world, 1, ME, Some(seed));
    // No bark, the grow roll picks the low melon, its spawn line is the first.
    world.force_rolls([99, 0, 0]);
    crate::game_loop::quests::notify_skill_see(&mut world, ME, seed, 13271, 2005);
    assert!(!world.objects.contains_id(&seed));
    assert_eq!(standing(&world, 13274), 1);
}

/// A watermelon's kill walks its table from a random start and drops one
/// item.
#[test]
fn a_watermelon_drops_one_item() {
    let (mut world, _db_rx, _rx) = setup();
    let melon = plant(&mut world, 13272);
    // Start at line 2 (Coal, 50%), one drop at most, the roll hits.
    world.force_rolls([2, 0, 10]);
    crate::game_loop::quests::notify_kill(&mut world, ME, melon, 13272, false);
    assert_eq!(inventory::count_of(&world, ME, 1870), 1);
}

/// Buzz the Cat's first talk: both scripts answer and Watermelon's page is
/// the one that lands last.
#[test]
fn buzz_shows_the_watermelon_page_last() {
    let (mut world, _db_rx, mut rx) = setup();
    let buzz = plant(&mut world, 31860);
    drain(&mut rx);
    crate::game_loop::quests::notify_first_talk(&mut world, 1, ME, buzz, 31860);
    let pages: Vec<String> = drain(&mut rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .collect();
    assert_eq!(pages.len(), 2);
    assert!(pages[0].contains("squash seed"));
    assert!(pages[1].contains("WatermelonNinja 31860-1.htm"));
}
