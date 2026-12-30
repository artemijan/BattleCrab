//! `ScriptZone` support — the groundwork every `ai/bosses` script needs.

use super::*;
use data::model::components::space::ZoneFlags;
use data::zone_data::ZoneKind;

/// A `ScriptZone` claims **no membership bit**: Java gives it no `ZoneId`, so
/// standing in one must not alter a player's zone flags. A peace zone on the
/// same ground does.
#[test]
fn a_script_zone_claims_no_membership_bit() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    let mask = |world: &mut World| {
        crate::game_loop::space::zones::revalidate_zone(world, 100, true);
        world.objects.get_component::<ZoneFlags>(&100).unwrap().mask
    };
    let outside = mask(&mut world);

    insert_zone(&mut world, ZoneKind::Script, -500, 500, -500, 500);
    assert_eq!(mask(&mut world), outside, "the script zone adds nothing");

    insert_zone(&mut world, ZoneKind::Peace, -500, 500, -500, 500);
    assert_eq!(mask(&mut world), outside | ZoneKind::Peace.bit());
}
