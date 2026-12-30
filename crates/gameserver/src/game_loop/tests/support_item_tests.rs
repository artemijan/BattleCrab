//! R14: the item handlers with no name match in the port — the support
//! boxes, Charm of Courage, Harvester and the client-window items.

use super::*;
use network::server_packets::sm_ids;

const PLAYER: i32 = 7701;
const BOX_OID: i32 = 990_001;

fn item_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, 43000, -47700, -792);
    (world, rx)
}

fn use_box(world: &mut World, item_id: i32) {
    give_item(world, PLAYER, BOX_OID, item_id, 1);
    items::handle_use_item(world, 1, &use_item_body(BOX_OID));
}

/// Paulina's boxes open into the class's armor box and weapon, one of each.
#[test]
fn paulinas_box_fits_the_class() {
    const D_BOX: i32 = 46849;
    const C_BOX: i32 = 46850;
    let rows: [(&str, i32, i32, i32, i32, &[i32]); 3] = [
        // The heavy armor box and the sword.
        ("a Warrior's D box", D_BOX, 20, 0, 1, &[46837, 46791]),
        // F156: the robe box and the staff, as from D, A and S; Java's C box
        // gave the light armor box, 46841.
        ("an Orc Mystic's C box", C_BOX, 40, 3, 51, &[46842, 46808]),
        // F155: a base class no branch names keeps the box (Java ate it).
        ("a Fighter's D box", D_BOX, 20, 0, 0, &[]),
    ];
    for (label, box_id, level, race, class_id, inside) in rows {
        let (mut world, mut rx) = item_world();
        set_level_race_class(&mut world, PLAYER, level, race, class_id);
        use_box(&mut world, box_id);

        let refused = inside.is_empty();
        let mut expected: Vec<(i32, i64)> = inside.iter().map(|&id| (id, 1)).collect();
        if refused {
            expected.push((box_id, 1));
        }
        expected.sort_unstable();
        let held = world.bag(PLAYER).items().iter();
        let mut held: Vec<_> = held.map(|i| (i.item_id, i.count)).collect();
        held.sort_unstable();
        assert_eq!(held, expected, "{label}");
        assert_eq!(
            has_sm(
                &drain(&mut rx),
                sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS
            ),
            refused,
            "{label}: told"
        );
    }
}

/// The Fated box: closed below level 40 and to first-transfer classes, a
/// class box from 40 to 84, and simply removed past 84.
#[test]
fn fated_box_level_window() {
    let (mut world, _rx) = item_world();
    set_level_race_class(&mut world, PLAYER, 39, 0, 2);
    use_box(&mut world, 37314);
    assert_eq!(item_count(&world, PLAYER, 37314), 1, "too low");

    set_level_race_class(&mut world, PLAYER, 50, 0, 1);
    items::handle_use_item(&mut world, 1, &use_item_body(BOX_OID));
    assert_eq!(item_count(&world, PLAYER, 37314), 1, "first transfer only");

    set_level_race_class(&mut world, PLAYER, 50, 0, 2);
    items::handle_use_item(&mut world, 1, &use_item_body(BOX_OID));
    assert_eq!(item_count(&world, PLAYER, 37314), 0, "opened");
    assert_eq!(
        item_count(&world, PLAYER, 37317),
        1,
        "a Gladiator gets the Warrior box"
    );

    set_level_race_class(&mut world, PLAYER, 85, 0, 2);
    use_box(&mut world, 37314);
    assert_eq!(item_count(&world, PLAYER, 37314), 0, "removed");
    assert_eq!(item_count(&world, PLAYER, 37317), 1, "nothing more");
}

fn charmed(world: &World) -> bool {
    world
        .objects
        .has_component::<data::model::components::player::CharmOfCourage>(&PLAYER)
}

/// The no-grade charm serves levels 1-19 only; once used it lights the
/// status bit, and any death spends it.
#[test]
fn charm_of_courage_grade_band_and_death() {
    let (mut world, mut rx) = item_world();
    set_level_class(&mut world, PLAYER, 30, 1);
    use_box(&mut world, 8515);
    assert!(!charmed(&world));
    assert_eq!(item_count(&world, PLAYER, 8515), 1, "kept");

    set_level_class(&mut world, PLAYER, 15, 0);
    drain(&mut rx);
    items::handle_use_item(&mut world, 1, &use_item_body(BOX_OID));
    assert!(charmed(&world));
    assert_eq!(item_count(&world, PLAYER, 8515), 0, "spent");
    let etc = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == 0xF9)
        .expect("EtcStatusUpdate");
    assert_eq!(*etc.last().unwrap() & 0x04, 0x04, "charm bit");

    crate::game_loop::combat::death::player_do_die(&mut world, PLAYER, 0);
    assert!(!charmed(&world), "death spends it");
    assert!(
        world.player(PLAYER).revive_request.is_none(),
        "no offer outside a siege"
    );
}

/// The window items send their opener keyed by the item id.
#[test]
fn window_items_open_their_window() {
    let (mut world, mut rx) = item_world();
    use_box(&mut world, 4393);
    let out = drain(&mut rx);
    assert!(
        out.iter().any(|p| p[..] == [0xE2, 0x29, 0x11, 0, 0]),
        "calculator"
    );
    give_item(&mut world, PLAYER, BOX_OID + 1, 1665, 1);
    items::handle_use_item(&mut world, 1, &use_item_body(BOX_OID + 1));
    let out = drain(&mut rx);
    assert!(
        out.iter().any(|p| p[..] == [0xA3, 0x81, 0x06, 0, 0, 0]),
        "map"
    );
}

/// The Harvester does nothing with the manor off, and wants a dead monster
/// as its target with it on: only then is its Harvesting skill cast, which
/// finds this corpse was never sown by the player.
#[test]
fn harvester_needs_a_dead_monster() {
    let (mut world, mut rx) = item_world();
    use_box(&mut world, 5125);
    assert!(
        !has_sm(&drain(&mut rx), sm_ids::INVALID_TARGET),
        "manor off"
    );
    world.cfg.general.allow_manor = true;
    items::handle_use_item(&mut world, 1, &use_item_body(BOX_OID));
    assert!(has_sm(&drain(&mut rx), sm_ids::INVALID_TARGET), "no target");

    add_test_npc(
        &mut world, NPC_OID, 990_100, "Monster", 1, 43000, -47700, -792,
    );
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    drain(&mut rx);
    items::handle_use_item(&mut world, 1, &use_item_body(BOX_OID));
    assert!(
        has_sm(&drain(&mut rx), sm_ids::INVALID_TARGET),
        "a live monster"
    );
    assert!(!world.objects.has_component::<Casting>(&PLAYER));

    mark_dead(&mut world, NPC_OID);
    items::handle_use_item(&mut world, 1, &use_item_body(BOX_OID));
    assert!(
        world.objects.has_component::<Casting>(&PLAYER),
        "a corpse: the skill is cast"
    );
    advance_ticks(&mut world, 20);
    let out = drain(&mut rx);
    assert!(!has_sm(&out, sm_ids::INVALID_TARGET));
    assert!(has_sm(&out, sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_HARVEST));
    assert_eq!(item_count(&world, PLAYER, 5125), 1, "the tool is kept");
}

const CARDINAL: i32 = 97;
const CARDINAL_POMANDER: i32 = 15307;

/// SkillTransfer: becoming a Cardinal gives the seven pomanders once.
#[test]
fn a_new_cardinal_gets_seven_pomanders_once() {
    let (mut world, _rx) = item_world();
    set_level_class(&mut world, PLAYER, 78, 16);
    crate::game_loop::character::subclass::set_class_id(&mut world, PLAYER, CARDINAL);
    assert_eq!(item_count(&world, PLAYER, CARDINAL_POMANDER), 7);
    crate::game_loop::character::subclass::set_class_id(&mut world, PLAYER, CARDINAL);
    assert_eq!(
        item_count(&world, PLAYER, CARDINAL_POMANDER),
        7,
        "only once"
    );

    // F157: cancelling the class takes its own pomanders and flag.
    crate::game_loop::character::skill_transfer::on_profession_cancel(&mut world, PLAYER, CARDINAL);
    assert_eq!(item_count(&world, PLAYER, CARDINAL_POMANDER), 0);
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "HOLY_POMANDER_97"),
        None
    );
}

/// The login check: pomanders plus learned transfer skills make seven.
#[test]
fn the_login_check_tops_the_pomanders_up() {
    let (mut world, _rx) = item_world();
    world.data.skill_check.enable = true;
    set_level_class(&mut world, PLAYER, 78, CARDINAL);
    give_item(&mut world, PLAYER, BOX_OID, CARDINAL_POMANDER, 3);
    let learned: Vec<i32> = world
        .data
        .skill_trees
        .transfer_tree(CARDINAL)
        .iter()
        .map(|s| s.skill_id)
        .take(2)
        .collect();
    assert_eq!(learned.len(), 2);
    for id in &learned {
        world
            .comp_mut::<data::model::components::skills::SkillBook>(PLAYER)
            .0
            .insert(*id, 1);
    }
    crate::game_loop::character::skill_transfer::on_enter_world(&mut world, PLAYER);
    assert_eq!(item_count(&world, PLAYER, CARDINAL_POMANDER), 5);
}

/// `.expoff` stops exp (SP still comes, with the SP-only line) until
/// `.expon`.
#[test]
fn expoff_stops_exp_until_expon() {
    let (mut world, mut rx) = item_world();
    let exp_of = |w: &World| {
        w.objects
            .get_component::<data::model::Player>(&PLAYER)
            .map(|p| (p.exp, p.sp))
            .unwrap()
    };
    say(&mut world, ".expoff");
    assert!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| sysmsg_text(p))
            .any(|t| t.contains("Experience gain is disabled"))
    );
    let (exp0, sp0) = exp_of(&world);
    crate::game_loop::death::add_exp_and_sp(&mut world, PLAYER, 100.0, 10.0, false);
    let (exp1, sp1) = exp_of(&world);
    assert_eq!(exp1, exp0, "no exp");
    assert_eq!(sp1, sp0 + 10, "sp still");
    assert!(has_sm(&drain(&mut rx), sm_ids::YOU_HAVE_ACQUIRED_S1_SP));

    say(&mut world, ".expon");
    crate::game_loop::death::add_exp_and_sp(&mut world, PLAYER, 100.0, 10.0, false);
    assert_eq!(exp_of(&world).0, exp0 + 100, "exp again");
}
