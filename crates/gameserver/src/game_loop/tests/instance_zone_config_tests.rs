use super::*;
use crate::game_loop::space::instances;
use data::instance_data::{ExitType, InstanceTemplate};
use data::zone_data::ZoneKind;

const TEST_TEMPLATE: i32 = 920;

pub(super) fn instance_template(id: i32) -> InstanceTemplate {
    InstanceTemplate {
        name: Some("Config Test".into()),
        empty_destroy_min: 5,
        enter_type: data::instance_data::EnterType::Fixed,
        enter_locations: vec![(5000, 5000, 100, 0)],
        exit: ExitType::Origin,
        ..test_instance(id)
    }
}

fn instance_world() -> (
    World,
    db::CmdTx,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
) {
    let (mut world, tx, db_rx, link) = test_world();
    world
        .data
        .instance_templates
        .insert_for_test(instance_template(TEST_TEMPLATE));
    (world, tx, db_rx, link)
}

/// `PeaceZoneMode` 1 exempts siege participants, meaning any registered clan
/// member for the whole siege wherever they stand; 2 turns peace zones off for
/// all.
#[test]
fn peace_zone_mode_says_whom_a_peace_zone_protects() {
    const CLAN: i32 = 500;
    for (mode, clan, in_progress, expect_peace) in [
        (0, 0, false, true),
        (0, CLAN, true, true),
        (1, 0, true, true),
        (1, CLAN + 1, true, true),
        (1, CLAN, false, true),
        (1, CLAN, true, false),
        (2, 0, false, false),
    ] {
        let (mut world, ..) = test_world();
        world.cfg.general.peace_zone_mode = mode;
        let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
        world.player_mut(100).clan_id = clan;
        let mut siege = siege_with_attacker(1);
        siege.add_clan(CLAN, data::model::siege::SiegeClanType::Defender);
        siege.in_progress = in_progress;
        world.sieges.insert(1, siege);

        let masked = crate::game_loop::space::zones::apply_zone_config(
            &world,
            100,
            (0, 0, 0),
            ZoneKind::Peace.bit(),
        );
        assert_eq!(
            masked & ZoneKind::Peace.bit() != 0,
            expect_peace,
            "PeaceZoneMode = {mode}, clan {clan}, siege in progress: {in_progress}"
        );
    }
}

#[test]
fn jail_is_pvp_adds_the_pvp_flag_only_when_set() {
    let (mut world, ..) = test_world();
    insert_zone(&mut world, ZoneKind::Jail, 1000, 2000, 1000, 2000);
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    let jail = (1500, 1500, 0);

    for key in [false, true] {
        world.cfg.general.jail_is_pvp = key;
        let masked = crate::game_loop::space::zones::apply_zone_config(&world, 100, jail, 0);
        assert_eq!(
            masked & ZoneKind::Pvp.bit() != 0,
            key,
            "JailIsPvp = {key} inside the prison"
        );
    }

    world.cfg.general.jail_is_pvp = true;
    let masked = crate::game_loop::space::zones::apply_zone_config(&world, 100, (0, 0, 0), 0);
    assert_eq!(
        masked & ZoneKind::Pvp.bit(),
        0,
        "somewhere that is not the jail stays unflagged"
    );
}

/// The eject task is never cancelled: it checks that the player is still dead
/// when it fires.
#[test]
fn a_corpse_in_an_instance_is_ejected_unless_it_is_raised_first() {
    let (mut world, ..) = instance_world();
    let iid = instances::create_from_template(&mut world, TEST_TEMPLATE).expect("instance");
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    instances::enter(&mut world, 100, iid);
    assert_eq!(instances::instance_of_for_test(&world, 100), iid);

    mark_dead(&mut world, 100);
    instances::arm_eject_on_death(&mut world, 100);
    assert!(
        !world.scheduler.pending_ticks_for_test().is_empty(),
        "the eject clock is armed"
    );

    instances::handle_eject_dead(&mut world, 100);
    assert_eq!(
        instances::instance_of_for_test(&world, 100),
        0,
        "a corpse is expelled"
    );

    instances::enter(&mut world, 100, iid);
    mark_dead(&mut world, 100);
    instances::arm_eject_on_death(&mut world, 100);
    world.vitals_mut(100).dead = false;
    instances::handle_eject_dead(&mut world, 100);
    assert_eq!(
        instances::instance_of_for_test(&world, 100),
        iid,
        "a resurrected player stays — the task re-reads the death state \
         rather than being cancelled"
    );
}

#[test]
fn a_zero_eject_time_arms_nothing() {
    let (mut world, ..) = instance_world();
    world.cfg.general.eject_dead_player_time_min = 0;
    let iid = instances::create_from_template(&mut world, TEST_TEMPLATE).expect("instance");
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    instances::enter(&mut world, 100, iid);
    mark_dead(&mut world, 100);
    instances::arm_eject_on_death(&mut world, 100);
    commons::assert_empty!(world.scheduler.pending_ticks_for_test());
}

#[test]
fn the_instance_is_remembered_across_a_logout_only_when_the_key_is_set() {
    for key in [true, false] {
        let (mut world, ..) = instance_world();
        world.cfg.general.restore_player_instance = key;
        let iid = instances::create_from_template(&mut world, TEST_TEMPLATE).expect("instance");
        let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
        instances::enter(&mut world, 100, iid);

        instances::on_player_logout(&mut world, 100);
        let remembered = world
            .objects
            .get_component::<data::model::components::player::PlayerVariables>(&100)
            .and_then(|v| v.0.get("INSTANCE_RESTORE").cloned());
        assert_eq!(
            remembered.is_some(),
            key,
            "RestorePlayerInstance = {key}: the variable"
        );
        assert_eq!(
            instances::instance_of_for_test(&world, 100) != 0,
            key,
            "RestorePlayerInstance = {key}: membership is kept only to restore it"
        );

        instances::restore_on_login(&mut world, 100);
        assert_eq!(
            instances::instance_of_for_test(&world, 100) != 0,
            key,
            "RestorePlayerInstance = {key}: after the login restore"
        );
        assert!(
            world
                .objects
                .get_component::<data::model::components::player::PlayerVariables>(&100)
                .is_none_or(|v| !v.0.contains_key("INSTANCE_RESTORE")),
            "the variable is consumed either way, as Java's unconditional \
             `vars.remove` does"
        );
    }
}

#[test]
fn a_stale_instance_id_is_consumed_and_ignored() {
    let (mut world, ..) = instance_world();
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    world.objects.add_components(
        &100,
        data::model::components::player::PlayerVariables(
            [("INSTANCE_RESTORE".to_string(), "999999".to_string())]
                .into_iter()
                .collect(),
        ),
    );
    instances::restore_on_login(&mut world, 100);
    assert_eq!(instances::instance_of_for_test(&world, 100), 0);
    assert!(
        !world
            .comp::<data::model::components::player::PlayerVariables>(100)
            .0
            .contains_key("INSTANCE_RESTORE"),
        "consumed, so it cannot be retried forever"
    );
}
