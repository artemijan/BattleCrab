//! The four zone kinds row 10 of the measured-gaps audit restored.
//!
//! `kind_from_type` returned `None` for each, and the loader's comment said
//! plainly what that meant — "`None` for kinds not ported yet, so mixed files
//! can be read without pulling in unported behaviour". The zones were dropped
//! at load, so every rule keyed on them was unenforced with nothing to show
//! for it: no log line, no marker, no failing test.

use super::*;

use crate::data::zone_data::{MotherTreeParams, Zone, ZoneKind};
use crate::model::Player;
use crate::model::components::space::Position;

const PLAYER: i32 = 9701;
const CID: u32 = 1;

/// A cuboid of `kind` covering the origin, ±1000 on each axis.
fn zone_at_origin(kind: ZoneKind, mother_tree: Option<MotherTreeParams>) -> Zone {
    Zone {
        id: 0,
        name: format!("test_{kind:?}"),
        kind,
        territory: Territory {
            form: crate::data::spawn_data::ZoneForm::Cuboid {
                x1: -1000,
                x2: 1000,
                y1: -1000,
                y2: 1000,
            },
            min_z: -1000,
            max_z: 1000,
        },
        castle_id: 0,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree,
        sayune_map_id: -1,
        sayune_shut: false,
        rules: Default::default(),
        teleport: None,
    }
}

// ---------------------------------------------------------------------------
// MotherTreeZone — the regen bonus
// ---------------------------------------------------------------------------

/// The Elven nursery and the Devil's Isle pool add a **flat** bonus to the
/// regen base, which Java folds in "at last" — after every residence
/// multiplier and before the sitting term.
#[test]
fn a_mother_tree_adds_its_flat_regen_bonus() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);

    let outside = crate::game_loop::stats::regen::mother_tree_regen_bonus(&world, PLAYER);
    assert_eq!(outside, (0.0, 0.0), "no bonus off the zone");

    world.data.zone_data.insert(zone_at_origin(
        ZoneKind::MotherTree,
        Some(MotherTreeParams {
            hp_regen_bonus: 2,
            mp_regen_bonus: 1,
            enter_msg_id: 114,
            leave_msg_id: 115,
        }),
    ));

    assert_eq!(
        crate::game_loop::stats::regen::mother_tree_regen_bonus(&world, PLAYER),
        (2.0, 1.0),
        "the shipped Elven/Devil's Isle pair is 2 HP / 1 MP"
    );
}

/// Round 8: `RegenHPFinalizer` adds the mother tree's bonus *before* the
/// movement, `levelMod` and CON factors (`baseValue += motherTreeBonus` comes
/// ahead of `baseValue *= getLevelMod() × CON bonus`), so its +2 reaches the
/// rate as `2 × moveFactor × (level + 89) / 100 × CON bonus` — the port added a
/// bare 2 after them. The test world's stat bonus is 1, so with the player
/// standing still the step is `2 × 1.1 × (level + 89) / 100`.
#[test]
fn the_mother_tree_bonus_is_scaled_like_the_rest_of_the_regen() {
    use crate::game_loop::stats::regen::{hp_regen_rate, move_type_of, movement_regen_multiplier};
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let outside = hp_regen_rate(&world, PLAYER);
    world.data.zone_data.insert(zone_at_origin(
        ZoneKind::MotherTree,
        Some(MotherTreeParams {
            hp_regen_bonus: 2,
            mp_regen_bonus: 1,
            enter_msg_id: 114,
            leave_msg_id: 115,
        }),
    ));
    let inside = hp_regen_rate(&world, PLAYER);
    let level = world
        .objects
        .get_component::<Player>(&PLAYER)
        .unwrap()
        .level;
    let expected =
        2.0 * movement_regen_multiplier(move_type_of(&world, PLAYER)) * (f64::from(level) + 89.0)
            / 100.0;
    assert!(
        (inside - outside - expected).abs() < 1e-9,
        "{outside} -> {inside}, expected a step of {expected}"
    );
}

/// The real files, so a parse slip in the `<stat>` names is caught: sixteen
/// mother trees ship. The five Elven Village trees and the Devil's Isle pool
/// give 2 HP / 1 MP; the ten Seven Signs ones (`ssq.xml`, loaded as Java
/// does) carry their own MP bonus.
#[test]
fn the_real_mother_trees_carry_their_bonuses() {
    let data = crate::data::zone_data::ZoneData::load_from(crate::data::DIST_GAME);
    let trees: Vec<_> = data
        .zones
        .iter()
        .filter(|z| z.kind == ZoneKind::MotherTree)
        .collect();
    assert_eq!(trees.len(), 16, "5 Elven Village + 1 Devil's Isle + 10 ssq");
    for z in &trees {
        let p = z.mother_tree.expect("params parsed");
        if z.name.starts_with("ssq_") {
            assert!(p.mp_regen_bonus > 0, "{}", z.name);
        } else {
            assert_eq!((p.hp_regen_bonus, p.mp_regen_bonus), (2, 1), "{}", z.name);
        }
        assert!(p.enter_msg_id != 0, "{} has an enter message", z.name);
    }
}

// ---------------------------------------------------------------------------
// NoStoreZone
// ---------------------------------------------------------------------------

/// 18 zones forbid a shop. Before this the player simply opened one.
#[test]
fn a_no_store_zone_refuses_a_private_store() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    drain(&mut rx);
    assert!(
        crate::game_loop::commerce::private_store::can_open_private_store(&world, CID, PLAYER),
        "a shop opens fine on open ground"
    );

    world
        .data
        .zone_data
        .insert(zone_at_origin(ZoneKind::NoStore, None));

    assert!(
        !crate::game_loop::commerce::private_store::can_open_private_store(&world, CID, PLAYER),
        "and is refused inside a NoStoreZone"
    );
    // The store action answers with Java's own message and an ActionFailed.
    crate::game_loop::commerce::private_store::handle_store_action(&mut world, CID, 1);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_CANNOT_OPEN_A_PRIVATE_STORE_HERE
    ));
    assert!(out.contains(&server_packets::action_failed()));
    assert_eq!(
        world
            .objects
            .get_component::<crate::model::Player>(&PLAYER)
            .unwrap()
            .store_type,
        0
    );
}

// ---------------------------------------------------------------------------
// NoSummonFriendZone
// ---------------------------------------------------------------------------

/// `OpCallPcSkillCondition` — Summon Friend refuses to reach out of one of the
/// 27 no-summon zones. The port had the jail *state* leg only, with a comment
/// saying the zone kinds did not exist.
#[test]
fn a_no_summon_friend_zone_blocks_summon_friend() {
    use crate::model::skill::condition::SkillCondition;
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let ok = |w: &World| conditions::check_for_test(w, PLAYER, PLAYER, &[SkillCondition::CallPc]);
    assert!(ok(&world), "castable on open ground");

    world
        .data
        .zone_data
        .insert(zone_at_origin(ZoneKind::NoSummonFriend, None));

    assert!(!ok(&world), "refused inside the zone");
}

// ---------------------------------------------------------------------------
// LandingZone
// ---------------------------------------------------------------------------

/// `CanUntransformSkillCondition`'s altitude leg — the only reason
/// `LandingZone` exists. A player in a flying form (Java's
/// `isFlyingMounted()`, a flying *transformation*) may drop it over one of the
/// 69 landing zones and nowhere else; anyone on foot is unaffected, and so is
/// a wyvern rider, which is a mount and not a flying form.
#[test]
fn a_flying_form_may_only_untransform_over_a_landing_zone() {
    use crate::model::skill::condition::SkillCondition;
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let ok = |w: &World| {
        conditions::check_for_test(w, PLAYER, PLAYER, &[SkillCondition::CanUntransform])
    };
    assert!(ok(&world), "on foot, anywhere");

    const MOUNT_WYVERN: u8 = 2;
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .mount_type = MOUNT_WYVERN;
    assert!(ok(&world), "a wyvern is a mount, not a flying form");
    {
        let p = world.objects.get_component_mut::<Player>(&PLAYER).unwrap();
        p.mount_type = 0;
        p.transform_flying = true;
    }
    assert!(!ok(&world), "in the air, outside a landing zone");

    world
        .data
        .zone_data
        .insert(zone_at_origin(ZoneKind::Landing, None));
    assert!(ok(&world), "and permitted once over one");
}

/// The zone is a *place*, not a flag on the player: stepping out of its cuboid
/// is what changes the answer.
#[test]
fn the_landing_zone_is_geometric() {
    use crate::model::skill::condition::SkillCondition;
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .transform_flying = true;
    world
        .data
        .zone_data
        .insert(zone_at_origin(ZoneKind::Landing, None));
    let ok = |w: &World| {
        conditions::check_for_test(w, PLAYER, PLAYER, &[SkillCondition::CanUntransform])
    };
    assert!(ok(&world), "inside");

    world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap()
        .x = 5000;
    assert!(!ok(&world), "outside");
}

// ---------------------------------------------------------------------------
// NoLandingZone + DismountTask
// ---------------------------------------------------------------------------

/// A wyvern rider over a no-landing zone, with its zone already revalidated
/// once so the entry edge has fired; returns the rider's packet receiver.
fn wyvern_rider_in_no_landing(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    const MOUNT_WYVERN: u8 = 2;
    let rx = ingame_player(world, CID, PLAYER, 0, 0, 0);
    if let Some(p) = world.objects.get_component_mut::<Player>(&PLAYER) {
        p.mount_type = MOUNT_WYVERN;
        p.mount_npc_id = 12621;
    }
    world
        .data
        .zone_data
        .insert(zone_at_origin(ZoneKind::NoLanding, None));
    refresh_zone_masks(world);
    rx
}

/// `NoLandingZone.onEnter`: the rider is warned at once, and the
/// `DismountTask` brings the wyvern down after the zone's 5 s delay.
#[test]
fn a_wyvern_rider_in_a_no_landing_zone_is_warned_then_dismounted() {
    let (mut world, ..) = test_world();
    let mut rx = wyvern_rider_in_no_landing(&mut world);
    assert!(
        has_sm(
            &drain(&mut rx),
            server_packets::sm_ids::THIS_AREA_CANNOT_BE_ENTERED_WHILE_MOUNTED_ATOP_OF_A_WYVERN_YOU_WILL_BE_DISMOUNTED_FROM_YOUR_WYVERN_IF_YOU_DO_NOT_LEAVE
        ),
        "the warning on entry"
    );
    let mounted = |w: &World| {
        w.objects
            .get_component::<Player>(&PLAYER)
            .is_some_and(|p| p.mount_type != 0)
    };
    advance_ticks(&mut world, 49);
    assert!(mounted(&world), "still riding before the delay is up");
    advance_ticks(&mut world, 1);
    assert!(!mounted(&world), "dismounted after 5 s");
}

/// `NoLandingZone.onExit` → `exitedNoLanding`: leaving in time cancels the
/// dismount.
#[test]
fn leaving_a_no_landing_zone_cancels_the_dismount() {
    let (mut world, ..) = test_world();
    let _rx = wyvern_rider_in_no_landing(&mut world);
    world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap()
        .x = 5000;
    zones::revalidate_zone(&mut world, PLAYER, true);
    advance_ticks(&mut world, 60);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&PLAYER)
            .unwrap()
            .mount_type,
        2,
        "still on the wyvern"
    );
}
