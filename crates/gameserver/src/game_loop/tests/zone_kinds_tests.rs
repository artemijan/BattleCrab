use super::*;

use data::model::Player;
use data::zone_data::{MotherTreeParams, Zone, ZoneKind};

const PLAYER: i32 = 9701;
const CID: u32 = 1;

fn zone_at_origin(world: &mut World, kind: ZoneKind) {
    insert_zone(world, kind, -1000, 1000, -1000, 1000);
}

/// The mother tree bonus is added before the movement, level and CON factors:
/// with the CON bonus 1 and the player still, the step is `2 * 1.1 * (level +
/// 89) / 100`.
#[test]
fn the_mother_tree_bonus_is_scaled_like_the_rest_of_the_regen() {
    use crate::game_loop::stats::regen::{hp_regen_rate, move_type_of, movement_regen_multiplier};
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let outside = hp_regen_rate(&world, PLAYER);
    world.data.zone_data.insert(Zone {
        mother_tree: Some(MotherTreeParams {
            hp_regen_bonus: 2,
            mp_regen_bonus: 1,
            enter_msg_id: 114,
            leave_msg_id: 115,
        }),
        ..test_zone(ZoneKind::MotherTree, test_territory())
    });
    let inside = hp_regen_rate(&world, PLAYER);
    let level = world.player(PLAYER).level;
    let expected =
        2.0 * movement_regen_multiplier(move_type_of(&world, PLAYER)) * (f64::from(level) + 89.0)
            / 100.0;
    assert!(
        (inside - outside - expected).abs() < 1e-9,
        "{outside} -> {inside}, expected a step of {expected}"
    );
}

#[test]
fn a_no_store_zone_refuses_a_private_store() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    drain(&mut rx);
    assert!(
        crate::game_loop::commerce::private_store::can_open_private_store(&world, CID, PLAYER),
        "a shop opens fine on open ground"
    );

    zone_at_origin(&mut world, ZoneKind::NoStore);

    assert!(
        !crate::game_loop::commerce::private_store::can_open_private_store(&world, CID, PLAYER),
        "and is refused inside a NoStoreZone"
    );
    crate::game_loop::commerce::private_store::handle_store_action(&mut world, CID, 1);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_CANNOT_OPEN_A_PRIVATE_STORE_HERE
    ));
    assert!(out.contains(&server_packets::action_failed()));
    assert_eq!(world.player(PLAYER).store_type, 0);
}

#[test]
fn a_no_summon_friend_zone_blocks_summon_friend() {
    use data::model::skill::condition::SkillCondition;
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let ok = |w: &World| conditions::check_for_test(w, PLAYER, PLAYER, &[SkillCondition::CallPc]);
    assert!(ok(&world), "castable on open ground");

    zone_at_origin(&mut world, ZoneKind::NoSummonFriend);

    assert!(!ok(&world), "refused inside the zone");
}

#[test]
fn a_flying_form_may_only_untransform_over_a_landing_zone() {
    use data::model::skill::condition::SkillCondition;
    const MOUNT_WYVERN: u8 = 2;

    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let ok = |w: &World| {
        conditions::check_for_test(w, PLAYER, PLAYER, &[SkillCondition::CanUntransform])
    };
    assert!(ok(&world), "on foot, anywhere");

    world.player_mut(PLAYER).mount_type = MOUNT_WYVERN;
    assert!(ok(&world), "a wyvern is a mount, not a flying form");
    {
        let p = world.player_mut(PLAYER);
        p.mount_type = 0;
        p.transform_flying = true;
    }
    assert!(!ok(&world), "in the air, outside a landing zone");

    zone_at_origin(&mut world, ZoneKind::Landing);
    assert!(ok(&world), "and permitted once over one");

    world.position_mut(PLAYER).x = 5000;
    assert!(!ok(&world), "and refused again beside it");
}

fn wyvern_rider_in_no_landing(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    const MOUNT_WYVERN: u8 = 2;
    let rx = ingame_player(world, CID, PLAYER, 0, 0, 0);
    if let Some(p) = world.objects.get_component_mut::<Player>(&PLAYER) {
        p.mount_type = MOUNT_WYVERN;
        p.mount_npc_id = 12621;
    }
    zone_at_origin(world, ZoneKind::NoLanding);
    refresh_zone_masks(world);
    rx
}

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

#[test]
fn leaving_a_no_landing_zone_cancels_the_dismount() {
    let (mut world, ..) = test_world();
    let _rx = wyvern_rider_in_no_landing(&mut world);
    world.position_mut(PLAYER).x = 5000;
    zones::revalidate_zone(&mut world, PLAYER, true);
    advance_ticks(&mut world, 60);
    assert_eq!(world.player(PLAYER).mount_type, 2, "still on the wyvern");
}
