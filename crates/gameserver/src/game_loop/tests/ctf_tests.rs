//! Capture the Flag: the TvT engine under `CTF`, plus the flags — the take,
//! the capture, a carrier's death, logout and headquarters return — and the
//! inventory block a carrier is under.

use super::*;
use crate::game_loop::space::position::set_position;

use crate::data::instance_data::{ExitType, InstanceTemplate};
use crate::game_loop::events::{ctf, tvt};
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::scheduler::ScheduledTask;

const WEAPON: i32 = 4001;

fn register_templates(world: &mut World) {
    register_npc_vitals(world, ctf::MANAGER, "Npc", 70, 100.0, 50.0);
    for (id, name) in [(ctf::BLUE_FLAG_NPC, "Blue"), (ctf::RED_FLAG_NPC, "Red")] {
        let mut t = crate::data::npc_data::default_template(id);
        t.type_name = "Folk".into();
        t.name = name.into();
        world.data.npc_data.insert_for_test(t);
    }
    world
        .data
        .instance_templates
        .insert_for_test(InstanceTemplate {
            id: 3050,
            name: Some("ctf".into()),
            max_worlds: -1,
            duration_min: -1,
            empty_destroy_min: 0,
            eject_min: None,
            remove_buff: Default::default(),
            enter_type: crate::data::instance_data::EnterType::None,
            enter_locations: Vec::new(),
            conditions: Vec::new(),
            reenter: Default::default(),
            rates: Default::default(),
            allow_player_summon: false,
            is_pvp: false,
            exit: ExitType::Origin,
            doors: vec![],
            groups: vec![],
        });
    insert_adena_template(world);
    for (item_id, body_part) in [
        (WEAPON, crate::data::item_data::SLOT_R_HAND),
        (ctf::BLUE_FLAG_ITEM, crate::data::item_data::SLOT_LR_HAND),
        (ctf::RED_FLAG_ITEM, crate::data::item_data::SLOT_LR_HAND),
    ] {
        world
            .data
            .item_data
            .insert_for_test(crate::data::item_data::template::ItemTemplate {
                item_id,
                name: format!("weapon{item_id}"),
                kind: crate::data::item_data::kinds::ItemKind::Weapon,
                body_part,
                is_stackable: false,
                is_quest_item: false,
                ..crate::data::item_data::template::ItemTemplate::for_test()
            });
    }
}

/// A cuboid zone of `kind` named `name` over `x1..x2` × 46,000..47,000.
fn register_zone(
    world: &mut World,
    name: &str,
    kind: crate::data::zone_data::ZoneKind,
    x1: i32,
    x2: i32,
) {
    use crate::data::spawn_data::{Territory, ZoneForm};
    world.data.zone_data.insert(crate::data::zone_data::Zone {
        id: 0,
        name: name.into(),
        kind,
        territory: Territory {
            name: None,
            form: ZoneForm::Cuboid {
                x1,
                x2,
                y1: 46_000,
                y2: 47_000,
            },
            min_z: -4000,
            max_z: -3000,
        },
        castle_id: 0,
        fort_id: 0,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        gate: crate::data::zone_data::ZoneGate::default(),
        teleport: None,
    });
}

/// The fight under way: four registrants split into teams, flags out, and
/// each player holding an equipped weapon.
fn fighting() -> World {
    let (mut world, _tx, _rx, _link) = test_world();
    world.id_pool = 0x5000_0000..0x5000_1000;
    register_templates(&mut world);
    use crate::data::zone_data::ZoneKind;
    register_zone(
        &mut world,
        "blue_team_spawn",
        ZoneKind::Pvp,
        147_300,
        147_600,
    );
    register_zone(
        &mut world,
        "red_team_spawn",
        ZoneKind::Pvp,
        151_400,
        151_700,
    );
    tvt::event_start(&mut world, &ctf::CTF);
    for i in 0..4 {
        let (cid, oid) = ((i + 1) as u32, 100 + i);
        ingame_player(&mut world, cid, oid, 83425, 148585, -3406);
        set_level(&mut world, oid, 80);
        tvt::on_manager_event(&mut world, &ctf::CTF, cid, oid, "Participate");
        let added =
            crate::game_loop::character::inventory::add_inventory_item(&mut world, oid, WEAPON, 1)
                .unwrap();
        let open = crate::game_loop::items::open_slots(&world, oid);
        let catalog = &world.data.item_data;
        world
            .objects
            .get_component_mut::<Inventory>(&oid)
            .unwrap()
            .equip_item(catalog, added[0], open);
    }
    tvt::teleport_to_arena(&mut world, &ctf::CTF);
    tvt::start_fight(&mut world, &ctf::CTF);
    world
}

fn rhand_item(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .unwrap()
        .paperdoll_item_id(PaperdollSlot::RHand)
}

/// Stand `player` on the flag `npc` and talk to it.
fn talk_at(world: &mut World, player: i32, npc: i32) -> Option<String> {
    let pos = *world
        .objects
        .get_component::<crate::model::components::space::Position>(&npc)
        .unwrap();
    set_position(world, player, (pos.x + 10, pos.y, pos.z));
    tvt::on_first_talk(world, &ctf::CTF, player, npc)
}

/// Blue's first player takes the red flag.
fn blue_takes_the_red_flag(world: &mut World) -> i32 {
    let blue = world.events.ctf.blue_team[0];
    let red_flag = world.events.ctf_flags.red_flag.unwrap();
    assert_eq!(talk_at(world, blue, red_flag), None);
    blue
}

/// **The arena stands up as TvT's, with zone spawns and both flags.** The
/// spawns are random points of `blue_team_spawn` / `red_team_spawn`, and
/// `StartFight` spawns the two flags in the arena.
#[test]
fn the_fight_starts_with_both_flags_at_their_bases() {
    let world = fighting();
    let instance = world.events.ctf.world_id.expect("the arena stands");
    for &p in &world.events.ctf.blue_team {
        let pos = *world
            .objects
            .get_component::<crate::model::components::space::Position>(&p)
            .unwrap();
        assert!(
            (147_300..=147_600).contains(&pos.x),
            "blue arrives in its spawn zone"
        );
    }
    let flags = &world.events.ctf_flags;
    for (oid, id) in [
        (flags.blue_flag, ctf::BLUE_FLAG_NPC),
        (flags.red_flag, ctf::RED_FLAG_NPC),
    ] {
        let oid = oid.expect("flag spawned");
        assert_eq!(
            crate::game_loop::npc::npc_template(&world, oid).map(|t| t.id),
            Some(id)
        );
        assert_eq!(
            crate::game_loop::helpers::instance_of(&world, oid),
            instance
        );
    }
    assert_eq!(world.events.active, Some(ctf::NAME));
}

/// **Taking the enemy flag puts it in the carrier's hands and blocks the bag;
/// bringing it to your own flag scores and gives the weapon back.**
#[test]
fn a_taken_flag_brought_home_scores_a_capture() {
    let mut world = fighting();
    let blue = blue_takes_the_red_flag(&mut world);

    assert_eq!(world.events.ctf_flags.blue_carrier, Some(blue));
    assert_eq!(
        world.events.ctf_flags.red_flag, None,
        "the red flag left its base"
    );
    assert_eq!(rhand_item(&world, blue), ctf::RED_FLAG_ITEM);
    assert_eq!(
        world.events.ctf_flags.blue_hands[0].map(|h| h.1),
        Some(WEAPON)
    );
    let inv = world.objects.get_component::<Inventory>(&blue).unwrap();
    assert!(inv.can_manipulate_with_item_id(57), "adena stays usable");
    assert!(
        !inv.can_manipulate_with_item_id(WEAPON),
        "everything else is blocked"
    );

    let blue_flag = world.events.ctf_flags.blue_flag.unwrap();
    assert_eq!(talk_at(&mut world, blue, blue_flag), None);

    assert_eq!(world.events.ctf.blue_score, 1);
    assert_eq!(world.events.ctf.red_score, 0);
    assert_eq!(world.events.ctf_flags.blue_carrier, None);
    assert!(
        world.events.ctf_flags.red_flag.is_some(),
        "the red flag is back"
    );
    assert_eq!(rhand_item(&world, blue), WEAPON, "the weapon is back on");
    let inv = world.objects.get_component::<Inventory>(&blue).unwrap();
    assert_eq!(inv.count_of(ctf::RED_FLAG_ITEM), 0);
    assert!(inv.inventory_block().is_none(), "the bag is unblocked");
}

/// **Out of reach, a flag only answers with two messages; your own flag
/// without the enemy's shows the friendly page.**
#[test]
fn a_flag_talk_needs_reach_and_otherwise_shows_pages() {
    let mut world = fighting();
    let blue = world.events.ctf.blue_team[0];
    let red_flag = world.events.ctf_flags.red_flag.unwrap();
    set_position(&mut world, blue, (147_000, 46_500, -3414));
    assert_eq!(
        tvt::on_first_talk(&mut world, &ctf::CTF, blue, red_flag),
        None
    );
    assert_eq!(
        world.events.ctf_flags.blue_carrier, None,
        "too far to take it"
    );

    let blue_flag = world.events.ctf_flags.blue_flag.unwrap();
    let page = talk_at(&mut world, blue, blue_flag);
    assert!(page.is_some(), "the friendly page");
}

/// **A kill scores the killer alone; a dead carrier returns the flag.** Team
/// points come from captures only.
#[test]
fn a_dead_carrier_returns_the_flag_and_kills_score_no_team_points() {
    let mut world = fighting();
    let blue = blue_takes_the_red_flag(&mut world);
    let red = world.events.ctf.red_team[0];

    tvt::on_player_death(&mut world, &ctf::CTF, blue, red);

    assert_eq!(world.events.ctf.scores.get(&red), Some(&1));
    assert_eq!(
        (world.events.ctf.blue_score, world.events.ctf.red_score),
        (0, 0)
    );
    assert_eq!(world.events.ctf_flags.blue_carrier, None);
    assert!(
        world.events.ctf_flags.red_flag.is_some(),
        "the red flag respawned"
    );
    assert_eq!(rhand_item(&world, blue), WEAPON);
}

/// **A carrier who logs out is handled as red** (Java drops them from the
/// teams first): the blue carrier slot stays set and no flag comes back.
#[test]
fn a_carrier_logging_out_leaves_the_blue_slot_set() {
    let mut world = fighting();
    let blue = blue_takes_the_red_flag(&mut world);

    tvt::on_player_logout(&mut world, &ctf::CTF, blue);

    assert_eq!(world.events.ctf_flags.blue_carrier, Some(blue));
    assert_eq!(world.events.ctf_flags.red_flag, None, "no flag respawns");
    let inv = world.objects.get_component::<Inventory>(&blue).unwrap();
    assert_eq!(inv.count_of(ctf::RED_FLAG_ITEM), 0, "the flag is destroyed");
    assert!(inv.inventory_block().is_none());
}

/// **A carrier walking into the enemy headquarters returns the flag**, and
/// the enemy team is told at 1 s and 4 s.
#[test]
fn a_carrier_in_the_enemy_headquarters_returns_the_flag() {
    use crate::data::zone_data::ZoneKind;
    let mut world = fighting();
    register_zone(
        &mut world,
        "colosseum_peace1",
        ZoneKind::Peace,
        147_000,
        148_000,
    );
    register_zone(
        &mut world,
        "colosseum_peace2",
        ZoneKind::Peace,
        151_000,
        152_000,
    );
    let blue = blue_takes_the_red_flag(&mut world);

    set_position(&mut world, blue, (151_500, 46_500, -3400));
    crate::game_loop::space::zones::revalidate_zone(&mut world, blue, true);

    assert_eq!(world.events.ctf_flags.blue_carrier, None);
    assert!(world.events.ctf_flags.red_flag.is_some());
    let red = world.events.ctf.red_team.clone();
    let queued: Vec<_> = world
        .scheduler
        .pending_tasks_for_test()
        .iter()
        .filter_map(|t| match t {
            ScheduledTask::EventPlayerTimer {
                event: ctf::NAME,
                timer: "FlagEntered",
                player,
                ..
            } => Some(*player),
            _ => None,
        })
        .collect();
    for p in red {
        assert!(queued.contains(&p), "every red player hears of it");
    }
}

/// **The end returns any flag and takes both flags down.**
#[test]
fn end_fight_resets_carriers_and_removes_the_flags() {
    let mut world = fighting();
    let blue = blue_takes_the_red_flag(&mut world);

    tvt::end_fight(&mut world, &ctf::CTF);

    assert_eq!(world.events.ctf_flags.blue_carrier, None);
    assert_eq!(world.events.ctf_flags.blue_flag, None);
    assert_eq!(world.events.ctf_flags.red_flag, None);
    assert_eq!(rhand_item(&world, blue), WEAPON);
}

/// **The inventory block refuses drops, destroys, trades and shot toggles of
/// anything but adena.** Java's `canManipulateWithItemId`.
#[test]
fn the_inventory_block_whitelists_adena() {
    let mut inv = Inventory::default();
    assert!(
        inv.can_manipulate_with_item_id(WEAPON),
        "no block, no refusal"
    );
    inv.block_all_items();
    assert!(inv.can_manipulate_with_item_id(57));
    assert!(!inv.can_manipulate_with_item_id(WEAPON));
    assert_eq!(inv.inventory_block().map(|b| b.client_id()), Some(1));
    inv.unblock();
    assert!(inv.inventory_block().is_none());
}
