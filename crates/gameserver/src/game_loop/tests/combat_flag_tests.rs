//! The Orc Fortress's Combat Flag: the Greg drop, the pickup, the skills,
//! losing it and the end of the battle.

use super::*;
use crate::game_loop::siege::combat_flag::{self, ORC_FORTRESS_FLAG};
use crate::game_loop::siege::orc_fortress::{self, ORC_FORTRESS};
use crate::model::Player;
use crate::model::components::commerce::GroundItem;
use crate::model::fort::Fort;
use crate::model::inventory::PaperdollSlot;
use crate::model::npc::Npc;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 4701;
const CLAN: i32 = 78;
/// Inside the battlefield.
const FIELD: (i32, i32, i32) = (111000, -15500, -1000);
const NOW: i64 = 20_000 * 86_400_000 + 10 * 3_600_000 + 54 * 60_000;
const UPPER_LEFT: &str = "orc_fortress_greg_upper_left";

fn flag_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x5000_0000..0x5000_4000;
    world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        Arc::new(crate::scripts::orc_fortress::GregSentry),
    ]));
    world.orc_fortress = Some(Fort {
        id: ORC_FORTRESS,
        name: "OrcFortess".into(),
        ..Default::default()
    });
    let (x, y, z) = FIELD;
    let rx = ingame_player(&mut world, 1, PLAYER, x, y, z);
    // Duelist: the warrior's flag power.
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .class_id = 88;
    (world, rx)
}

fn join_clan(world: &mut World, level: i32) {
    let mut clan = test_clan(CLAN, PLAYER);
    clan.level = level;
    clan.members.push(clan_member(PLAYER, "P"));
    world.clans.insert(CLAN, clan);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .clan_id = CLAN;
}

fn fort(world: &World) -> &Fort {
    world.orc_fortress.as_ref().unwrap()
}

/// The live NPCs of every group named `name`.
fn in_group(world: &mut World, name: &str) -> Vec<i32> {
    let World { objects, data, .. } = world;
    let mut out = Vec::new();
    objects.for_each_mut::<&Npc>(|npc| {
        let (s, g, _) = npc.spawn_ref;
        if data.spawn_data.spawns[s].groups[g].name.as_deref() == Some(name) {
            out.push(npc.object_id);
        }
    });
    out.retain(|&oid| !crate::game_loop::helpers::is_dead(world, oid));
    out
}

fn ground_flags(world: &World) -> Vec<i32> {
    world
        .ground_item_regions
        .values()
        .flatten()
        .copied()
        .filter(|oid| {
            world
                .objects
                .get_component::<GroundItem>(oid)
                .is_some_and(|g| g.item_id == ORC_FORTRESS_FLAG)
        })
        .collect()
}

/// The battle running with the Gregs out.
fn battle(world: &mut World) {
    orc_fortress::start_siege(world, NOW);
    let seq = fort(world).seq;
    orc_fortress::handle_greg_spawn(world, seq);
}

/// A Greg of `group` killed by the player: the flag it drops.
fn kill_greg(world: &mut World, group: &str) -> Option<i32> {
    let greg = in_group(world, group)[0];
    let before = ground_flags(world);
    crate::game_loop::npc::npc_do_die(world, greg, PLAYER);
    ground_flags(world)
        .into_iter()
        .find(|oid| !before.contains(oid))
}

fn skill_ids(world: &World) -> Vec<i32> {
    let mut ids: Vec<i32> = world
        .objects
        .get_component::<crate::model::components::skills::SkillBook>(&PLAYER)
        .unwrap()
        .0
        .keys()
        .copied()
        .filter(|id| (52001..=52017).contains(id))
        .collect();
    ids.sort();
    ids
}

fn wielded(world: &World) -> i32 {
    world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .paperdoll_item_id(PaperdollSlot::RHand)
}

fn holds(world: &World) -> i64 {
    crate::game_loop::character::inventory::count_of(world, PLAYER, ORC_FORTRESS_FLAG)
}

fn pick_up(world: &mut World, flag: i32) {
    crate::game_loop::items::ground_items::pickup_ground_item(world, 1, PLAYER, flag);
}

fn move_to(world: &mut World, (x, y, z): (i32, i32, i32)) {
    let p = world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&PLAYER)
        .unwrap();
    (p.x, p.y, p.z) = (x, y, z);
}

#[test]
fn a_greg_drops_a_flag_while_fewer_than_three_are_out() {
    let (mut world, _rx) = flag_world();
    battle(&mut world);
    let flag = kill_greg(&mut world, UPPER_LEFT).expect("a flag");
    let g = world.objects.get_component::<GroundItem>(&flag).unwrap();
    assert_eq!(g.owner_id, PLAYER);
    assert_eq!(fort(&world).flag_count, 1);
    assert_eq!(fort(&world).flag_groups[&flag], UPPER_LEFT);
    // Three out: the next Greg drops nothing.
    world.orc_fortress.as_mut().unwrap().flag_count = 3;
    assert_eq!(kill_greg(&mut world, "orc_fortress_greg_upper_right"), None);
    assert_eq!(fort(&world).flag_count, 3);
}

#[test]
fn picking_a_flag_up_wears_it_with_the_flag_skills() {
    let (mut world, mut rx) = flag_world();
    join_clan(&mut world, 5);
    world.orc_fortress.as_mut().unwrap().owner_clan_id = CLAN;
    battle(&mut world);
    let flag = kill_greg(&mut world, UPPER_LEFT).unwrap();
    drain(&mut rx);
    pick_up(&mut world, flag);
    let out = drain(&mut rx);
    assert!(ground_flags(&world).is_empty());
    assert_eq!(wielded(&world), ORC_FORTRESS_FLAG);
    assert!(combat_flag::is_equipped(&world, PLAYER));
    assert_eq!(skill_ids(&world), [52001, 52002, 52012, 52013, 52017]);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_EQUIPPED_YOUR_S1));
    assert!(has_sm(&out, sm_ids::C1_HAS_ACQUIRED_THE_FLAG));
    // The Greg group travelled with the flag into the bag.
    assert_eq!(
        fort(&world).flag_groups.values().collect::<Vec<_>>(),
        [UPPER_LEFT]
    );

    // A second flag stays on the ground.
    let second = kill_greg(&mut world, "orc_fortress_greg_upper_right").unwrap();
    pick_up(&mut world, second);
    assert_eq!(ground_flags(&world), [second]);
    assert_eq!(holds(&world), 1);
}

#[test]
fn a_clanless_or_low_clan_holder_gets_no_skills() {
    let (mut world, _rx) = flag_world();
    battle(&mut world);
    let flag = kill_greg(&mut world, UPPER_LEFT).unwrap();
    pick_up(&mut world, flag);
    assert!(combat_flag::is_equipped(&world, PLAYER));
    assert!(skill_ids(&world).is_empty());

    let (mut world, _rx) = flag_world();
    join_clan(&mut world, 3);
    battle(&mut world);
    let flag = kill_greg(&mut world, UPPER_LEFT).unwrap();
    pick_up(&mut world, flag);
    assert!(combat_flag::is_equipped(&world, PLAYER));
    assert!(skill_ids(&world).is_empty());
}

#[test]
fn no_flag_is_taken_once_the_battle_is_over() {
    let (mut world, mut rx) = flag_world();
    battle(&mut world);
    let flag = kill_greg(&mut world, UPPER_LEFT).unwrap();
    world.orc_fortress.as_mut().unwrap().in_progress = false;
    drain(&mut rx);
    pick_up(&mut world, flag);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_FORTRESS_BATTLE_OF_S1_HAS_FINISHED
    ));
    assert_eq!(ground_flags(&world), [flag]);
    assert_eq!(holds(&world), 0);
}

#[test]
fn dying_on_the_battlefield_brings_the_greg_back() {
    let (mut world, _rx) = flag_world();
    join_clan(&mut world, 5);
    battle(&mut world);
    let flag = kill_greg(&mut world, UPPER_LEFT).unwrap();
    pick_up(&mut world, flag);
    assert!(in_group(&mut world, UPPER_LEFT).is_empty());
    crate::game_loop::combat::death::player_do_die(&mut world, PLAYER, PLAYER);
    assert_eq!(holds(&world), 0);
    assert!(!combat_flag::is_equipped(&world, PLAYER));
    assert!(skill_ids(&world).is_empty());
    assert_eq!(fort(&world).flag_count, 0);
    assert!(fort(&world).flag_groups.is_empty());
    let gregs = in_group(&mut world, UPPER_LEFT);
    assert_eq!(gregs.len(), 1);
    assert_eq!(
        world
            .objects
            .get_component::<Npc>(&gregs[0])
            .unwrap()
            .respawn_secs,
        0
    );
}

#[test]
fn dying_off_the_battlefield_only_destroys_the_flag() {
    let (mut world, _rx) = flag_world();
    join_clan(&mut world, 5);
    battle(&mut world);
    let flag = kill_greg(&mut world, UPPER_LEFT).unwrap();
    pick_up(&mut world, flag);
    move_to(&mut world, (78000, 148000, -3500));
    crate::game_loop::combat::death::player_do_die(&mut world, PLAYER, PLAYER);
    assert_eq!(holds(&world), 0);
    // Java's quirk: the state and the skills stay, and so does the count.
    assert!(combat_flag::is_equipped(&world, PLAYER));
    assert!(!skill_ids(&world).is_empty());
    assert_eq!(fort(&world).flag_count, 1);
    assert!(in_group(&mut world, UPPER_LEFT).is_empty());
}

#[test]
fn the_holder_cannot_change_gear_or_be_disarmed() {
    let (mut world, mut rx) = flag_world();
    battle(&mut world);
    let flag = kill_greg(&mut world, UPPER_LEFT).unwrap();
    pick_up(&mut world, flag);
    // Another weapon stays in the bag.
    give_item(&mut world, PLAYER, 0x5100_0001, 1, 1);
    crate::game_loop::items::handle_use_item(&mut world, 1, &use_item_body(0x5100_0001));
    assert_eq!(wielded(&world), ORC_FORTRESS_FLAG);
    // Nor is the flag taken off by a use.
    let flag_oid = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .first_of_item(ORC_FORTRESS_FLAG)
        .unwrap()
        .object_id;
    crate::game_loop::items::handle_use_item(&mut world, 1, &use_item_body(flag_oid));
    assert_eq!(wielded(&world), ORC_FORTRESS_FLAG);
    assert!(!crate::game_loop::items::disarm_hands(&mut world, PLAYER));
    drain(&mut rx);
}

#[test]
fn the_end_takes_the_flags_and_buffs_the_holders_clan() {
    let (mut world, _rx) = flag_world();
    join_clan(&mut world, 5);
    battle(&mut world);
    let flag = kill_greg(&mut world, UPPER_LEFT).unwrap();
    pick_up(&mut world, flag);
    let lying = kill_greg(&mut world, "orc_fortress_greg_upper_right").unwrap();
    orc_fortress::end_siege(&mut world, NOW + 30 * 60_000);
    assert!(!fort(&world).in_progress);
    assert_eq!(holds(&world), 0);
    assert!(!combat_flag::is_equipped(&world, PLAYER));
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 52016
    ));
    assert!(!world.objects.has_component::<GroundItem>(&lying));
    assert!(ground_flags(&world).is_empty());
}

#[test]
fn a_clanless_holder_stops_the_end() {
    let (mut world, _rx) = flag_world();
    battle(&mut world);
    let flag = kill_greg(&mut world, UPPER_LEFT).unwrap();
    pick_up(&mut world, flag);
    orc_fortress::end_siege(&mut world, NOW + 30 * 60_000);
    assert_eq!(holds(&world), 0);
    assert!(fort(&world).in_progress);
    assert!(!in_group(&mut world, "orc_fortress").is_empty());
}

#[test]
fn a_login_destroys_a_flag_and_scrubs_its_skills() {
    let (mut world, _rx) = flag_world();
    move_to(&mut world, (78000, 148000, -3500));
    give_item(&mut world, PLAYER, 0x5100_0002, ORC_FORTRESS_FLAG, 1);
    world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(52013, 1);
    combat_flag::on_leave_or_enter(&mut world, PLAYER, true);
    assert_eq!(holds(&world), 0);
    assert!(skill_ids(&world).is_empty());
}
