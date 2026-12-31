use super::*;
use data::CursedWeaponData;

fn cursed_weapon_world(weapons: CursedWeaponData) -> (World, db::CmdRx) {
    let (mut world, _db_tx, db_rx, _link) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    world.data.cursed_weapons = weapons.into();
    world.cursed_weapons = game_loop::items::cursed_weapon::from_config(&world.data);
    world.id_pool = 0x3000_0000..0x3000_0100;
    (world, db_rx)
}

#[track_caller]
fn assert_cw_info_says(
    world: &mut World,
    gm_rx: &mut UnboundedReceiver<bytes::Bytes>,
    lines: &[&str],
) {
    gm(world, 1, "cw_info");
    let info = texts(&drain(gm_rx));
    for line in lines {
        assert!(
            info.iter().any(|t| t.contains(line)),
            "{line:?} in {info:?}"
        );
    }
}

#[test]
fn admin_cursed_weapons_info_add_remove() {
    const BLADE: i32 = 48190;
    let (mut world, mut db_rx) = cursed_weapon_world(CursedWeaponData {
        weapons: vec![model::cursed_weapon::CursedWeapon {
            item_id: BLADE,
            skill_id: 48191,
            name: "Made-up Blade".into(),
            disappear_chance: 0,
            drop_rate: 0,
            duration: 300,
            duration_lost: 0,
            stage_kills: 10,
            skill_max_level: 1,
            is_activated: false,
            is_dropped: false,
            player_id: 0,
            player_reputation: 0,
            player_pk_kills: 0,
            nb_kills: 0,
            end_time: 0,
            dropped_item_oid: 0,
        }],
    });
    let mut rx = ingame_player_access(&mut world, 1, 7001, 100);
    drain(&mut rx);
    let original_rep = -120;
    world.player_mut(7001).reputation = original_rep;

    let nowhere = ["Made-up Blade (48190)", "Don't exist in the world."];
    assert_cw_info_says(&mut world, &mut rx, &nowhere);

    drain_db(&mut db_rx);
    gm(&mut world, 1, "cw_add 48190");
    let prompt = drain(&mut rx);
    assert_eq!(
        prompt
            .iter()
            .filter(|p| p[0] == server_packets::opcodes::CONFIRM_DLG)
            .count(),
        1,
        "confirm prompt"
    );
    send(
        &mut world,
        1,
        cop::DLG_ANSWER,
        dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
    );
    let add_pkts = drain(&mut rx);
    let p = world.player(7001);
    assert_eq!(p.cursed_weapon_equipped_id, BLADE, "cursed-weapon flag set");
    assert_eq!(
        p.reputation, -9_999_999,
        "karma slammed to the cursed value"
    );
    let cw = world
        .cursed_weapons
        .iter()
        .find(|c| c.item_id == BLADE)
        .unwrap();
    assert!(
        cw.is_activated && cw.player_id == 7001,
        "weapon activated on the wielder"
    );
    assert_eq!(
        cw.player_reputation, original_rep,
        "saved the wielder's real karma"
    );
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter().any(|c| matches!(
            c,
            db::DbCommand::StoreCursedWeapon {
                item_id: BLADE,
                char_id: 7001,
                ..
            }
        )),
        "persisted"
    );
    assert!(
        ids_after_opcode(&add_pkts, server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::THE_OWNER_OF_S2_HAS_APPEARED_IN_THE_S1_REGION),
        "appearance announced"
    );

    assert_cw_info_says(&mut world, &mut rx, &["Player holding: P7001"]);

    drain_db(&mut db_rx);
    gm(&mut world, 1, "cw_remove 48190");
    let rm_pkts = drain(&mut rx);
    let p = world.player(7001);
    assert_eq!(p.cursed_weapon_equipped_id, 0, "flag cleared");
    assert_eq!(p.reputation, original_rep, "karma restored");
    let cw = world
        .cursed_weapons
        .iter()
        .find(|c| c.item_id == BLADE)
        .unwrap();
    assert!(!cw.is_active(), "weapon reset to not-in-world");
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::RemoveCursedWeapon { item_id: BLADE })),
        "db row dropped"
    );
    assert!(
        ids_after_opcode(&rm_pkts, server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::S1_HAS_DISAPPEARED),
        "disappearance announced"
    );
}

#[test]
fn cursed_weapon_panel_redraws_after_give_and_remove() {
    let (mut world, _db_rx) = cursed_weapon_world(CursedWeaponData::load_from(data::DIST_GAME));
    let mut rx = ingame_player_access(&mut world, 1, 7003, 100);
    drain(&mut rx);

    gm_cmd_confirmed(&mut world, "cw_add 8190");
    let html = last_admin_html(&drain(&mut rx)).expect("the panel is redrawn");
    assert!(html.contains("Remove"), "the live weapon offers Remove");
    let idx = admin::cursed_weapons::idx_by_item(&world, 8190).unwrap();
    assert!(
        world.cursed_weapons[idx].is_activated,
        "the weapon was given"
    );

    gm(&mut world, 1, "cw_remove 8190");
    assert!(
        last_admin_html(&drain(&mut rx)).is_some(),
        "and after the removal"
    );
    assert!(
        !world.cursed_weapons[idx].is_activated,
        "the weapon is gone"
    );
}

#[test]
fn cursed_weapon_skill_not_persisted_after_removal() {
    let (mut world, mut db_rx) = cursed_weapon_world(CursedWeaponData::load_from(data::DIST_GAME));
    world.data.skill_data = dist::skills_owned();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world.cursed_weapons = game_loop::items::cursed_weapon::from_config(&world.data);
    let mut rx = ingame_player_access(&mut world, 1, 7009, 100);
    drain(&mut rx);
    drain_db(&mut db_rx);

    let max_cp_before = world.comp::<PlayerVitals>(7009).max_cp;

    gm_cmd_confirmed(&mut world, "cw_add 8689");
    drain(&mut rx);

    let book_has = |w: &World| w.comp::<SkillBook>(7009).0.contains_key(&3629);
    assert!(book_has(&world), "cursed passive granted");
    let max_cp_cursed = world.comp::<PlayerVitals>(7009).max_cp;
    assert!(
        max_cp_cursed > max_cp_before,
        "curse pumps MaxCp ({max_cp_before} -> {max_cp_cursed})"
    );

    let cursed_save = build_save_data(&world, 7009).expect("snapshot");
    assert!(
        cursed_save.skills.iter().any(|(id, _, _)| *id == 3629),
        "while cursed, the flush carries 3629"
    );

    // A relog while cursed loads 3629 into the banked skills of the active
    // class index; seed exactly that.
    {
        let live: Vec<(i32, i32, i32)> = world
            .comp::<SkillBook>(7009)
            .0
            .iter()
            .map(|(id, lvl)| (*id, *lvl, 0))
            .collect();
        let p = world.player_mut(7009);
        let ci = p.class_index;
        p.skills_by_index.insert(ci, live);
    }

    gm(&mut world, 1, "cw_remove 8689");
    drain(&mut rx);

    assert!(!book_has(&world), "cursed passive dropped from the book");
    let max_cp_after = world.comp::<PlayerVitals>(7009).max_cp;
    assert_eq!(max_cp_after, max_cp_before, "MaxCp back to normal live");

    let clean_save = build_save_data(&world, 7009).expect("snapshot");
    let ids: Vec<i32> = clean_save.skills.iter().map(|(id, _, _)| *id).collect();
    let by_index: Vec<(i32, Vec<i32>)> = clean_save
        .skills_by_index
        .iter()
        .map(|(i, v)| (*i, v.iter().map(|(id, _, _)| *id).collect()))
        .collect();
    assert!(
        !ids.contains(&3629),
        "3629 still in the active flush list: {ids:?}"
    );
    assert!(
        !by_index.iter().any(|(_, v)| v.contains(&3629)),
        "3629 still in a banked per-index flush list: {by_index:?}"
    );
}

#[test]
fn cw_goto_falls_through_from_the_holder_to_the_dropped_item() {
    use model::components::space::Position;
    const HOLDER: i32 = 9102;
    const GROUND_ITEM: i32 = 9103;
    let (mut world, _db_rx) = cursed_weapon_world(CursedWeaponData::load_from(data::DIST_GAME));
    let item_id = world.cursed_weapons[0].item_id;

    let mut gm_rx = ingame_player_access(&mut world, 1, 9101, 100);
    // Both anchors must be registered objects: components on an unknown object
    // id are silently dropped.
    let _holder_rx = ingame_player_access(&mut world, 2, HOLDER, 0);
    let _item_rx = ingame_player_access(&mut world, 3, GROUND_ITEM, 0);
    world.objects.remove_component::<Position>(&HOLDER);
    set_position(&mut world, GROUND_ITEM, (84_000, 148_000, -3400));
    world.cursed_weapons[0].is_activated = true;
    world.cursed_weapons[0].player_id = HOLDER;
    world.cursed_weapons[0].is_dropped = true;
    world.cursed_weapons[0].dropped_item_oid = GROUND_ITEM;
    drain(&mut gm_rx);

    gm(&mut world, 1, &format!("cw_goto {item_id}"));

    let landed = pos(&world, 9101);
    assert_eq!(
        landed,
        (84_000, 148_000),
        "the GM landed on the dropped item after the position-less holder"
    );

    world.cursed_weapons[0].is_dropped = false;
    world.cursed_weapons[0].dropped_item_oid = 0;
    drain(&mut gm_rx);
    gm(&mut world, 1, &format!("cw_goto {item_id}"));
    assert_eq!(pos(&world, 9101), landed, "no anchor, no teleport");
    assert!(
        count_system_messages(&drain(&mut gm_rx)) >= 1,
        "the \"isn't in the World\" line is sent"
    );
}
