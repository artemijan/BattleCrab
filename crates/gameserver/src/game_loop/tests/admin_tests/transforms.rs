use super::*;

#[test]
fn admin_ride_and_unride() {
    let (mut world, [mut gm_rx]) = admin_world_with([(8920, 100)]);

    gm(&mut world, 1, "ride_strider");
    let p = world.player(8920);
    assert_eq!(p.mount_type, 1, "strider = MountType 1");
    assert_eq!(p.mount_npc_id, 12526, "strider npc id");
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|pk| pk[0] == server_packets::opcodes::RIDE),
        "Ride broadcast sent"
    );

    gm(&mut world, 1, "ride_wolf");
    assert_eq!(world.player(8920).mount_type, 1, "still on the strider");

    gm(&mut world, 1, "unride");
    assert_eq!(world.player(8920).mount_type, 0, "dismounted");
}

#[test]
fn a_rider_and_a_swimmer_cannot_transform() {
    use server_packets::sm_ids::{
        YOU_CANNOT_POLYMORPH_INTO_THE_DESIRED_FORM_IN_WATER,
        YOU_CANNOT_TRANSFORM_WHILE_RIDING_A_PET,
    };
    const GM: i32 = 8925;
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    let mut rx = ingame_player_access(&mut world, 1, GM, 100);
    world.objects.add_components(&GM, TargetRef(Some(GM)));
    let mut refused_with = |world: &mut World, command: &str, why: Option<i16>| {
        drain(&mut rx);
        gm(world, 1, command);
        assert_eq!(world.player(GM).transform_id, 0, "{command} refused");
        if let Some(why) = why {
            assert!(has_sm(&drain(&mut rx), why), "{command}: says why");
        }
    };

    gm(&mut world, 1, "ride_strider");
    assert_eq!(world.player(GM).mount_type, 1, "on the strider");
    refused_with(&mut world, "ride_horse", None);
    refused_with(
        &mut world,
        "transform 106",
        Some(YOU_CANNOT_TRANSFORM_WHILE_RIDING_A_PET),
    );
    assert_eq!(world.player(GM).mount_type, 1, "mount untouched");
    gm(&mut world, 1, "unride");

    world.cfg.general.allow_water = true;
    let water = data::zone_data::ZoneKind::Water;
    insert_zone(&mut world, water, -1000, 1000, -1000, 1000);
    zones::revalidate_zone(&mut world, GM, true);
    assert!(
        crate::game_loop::space::water::is_drowning_task_active(&world, GM),
        "fixture must actually be drowning for this to mean anything"
    );
    refused_with(
        &mut world,
        "transform 106",
        Some(YOU_CANNOT_POLYMORPH_INTO_THE_DESIRED_FORM_IN_WATER),
    );
}

#[track_caller]
fn assert_reverted(world: &World, oid: i32, base_run: f64) {
    let p = world.player(oid);
    assert_eq!(p.transform_id, 0, "transform reverted");
    assert_eq!(p.transform_display_id, 0, "display cleared");
    let run = world.comp::<Speeds>(oid).run_spd;
    assert_eq!(run, base_run, "run speed restored");
}

fn book_after_login(world: &mut World, oid: i32, rows: Vec<(i32, i32, i32)>) -> &SkillBook {
    let mut chr = dummy_char(oid, "Stored");
    chr.skills = rows;
    let bundle = Player::from_char(&world.data, &chr);
    crate::game_loop::client::lobby::enter_world::spawn_into(bundle, world);
    world.comp::<SkillBook>(oid)
}

#[test]
fn admin_ride_bike_transforms_and_reverts() {
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world.data.skill_data = dist::skills_owned();
    let bike = world
        .data
        .transforms
        .get(20001)
        .expect("jet bike transform loaded");
    let bike_run = bike.template(false).run_spd.expect("bike has a run speed");
    let bike_skill = bike
        .template(false)
        .skills
        .first()
        .map(|(id, _)| *id)
        .expect("bike grants a skill");

    let _gm_rx = gm_enters(&mut world, 8930);
    let base_run = world.comp::<Speeds>(8930).run_spd;

    gm(&mut world, 1, "ride_bike");
    {
        let p = world.player(8930);
        assert_eq!(p.transform_id, 20001, "transformed into the bike");
        assert_eq!(
            p.transform_display_id, 20001,
            "display id == id on this dist"
        );
    }
    assert_eq!(
        world.comp::<Speeds>(8930).run_spd,
        bike_run + world.data.combat_caps.run_spd_boost,
        "the transform's run speed replaces the class base; RunSpeedBoost still adds"
    );
    assert!(
        world.comp::<SkillBook>(8930).0.contains_key(&bike_skill),
        "transform skill granted"
    );

    gm(&mut world, 1, "ride_horse");
    assert_eq!(world.player(8930).transform_id, 20001, "still the bike");

    gm(&mut world, 1, "unride");
    assert_reverted(&world, 8930, base_run);
    assert!(
        !world.comp::<SkillBook>(8930).0.contains_key(&bike_skill),
        "transform skill removed"
    );
}

#[test]
fn dismount_skill_reverts_gm_ride_transform() {
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world.data.skill_data = dist::skills_owned();

    let _gm_rx = gm_enters(&mut world, 8935);
    let base_run = world.comp::<Speeds>(8935).run_spd;

    gm(&mut world, 1, "ride_bike");
    assert_eq!(
        world.player(8935).transform_id,
        20001,
        "transformed into the bike"
    );

    let dismount = world
        .data
        .skill_data
        .get(839, 1)
        .expect("Dismount 839 parsed from dist")
        .clone();
    assert!(
        dismount.effects.iter().any(|e| matches!(
            e,
            model::skill::effects::SkillEffect::DispelBySlot { dispel }
                if dispel.iter().any(|(ty, lvl)| ty == "TRANSFORM" && *lvl < 0)
        )),
        "Dismount carries DispelBySlot TRANSFORM,-1, got {:?}",
        dismount.effects
    );

    crate::game_loop::skills::effects::apply_skill_effects(&mut world, 8935, 8935, &dismount);
    assert_reverted(&world, 8935, base_run);
}

#[test]
fn transform_skills_never_persist() {
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world.data.skill_data = dist::skills_owned();
    let bike_skills: Vec<i32> = world
        .data
        .transforms
        .get(20001)
        .expect("jet bike transform loaded")
        .template(false)
        .skills
        .iter()
        .map(|&(id, _)| id)
        .collect();
    assert!(!bike_skills.is_empty(), "bike grants skills");

    let mut gm_rx = ingame_player_access(&mut world, 1, 8945, 100);
    drain(&mut gm_rx);
    gm(&mut world, 1, "ride_bike");
    let book = world.comp::<SkillBook>(8945);
    for id in &bike_skills {
        assert!(
            book.0.contains_key(id),
            "skill {id} granted while transformed"
        );
    }

    let save = build_save_data(&world, 8945).expect("save data");
    for id in &bike_skills {
        assert!(
            !save.skills.iter().any(|&(sid, _, _)| sid == *id),
            "transform skill {id} must not reach character_skills"
        );
    }

    let leaked = vec![(839, 1, 0), (5437, 2, 0), (1177, 1, 0)];
    let book = book_after_login(&mut world, 8946, leaked);
    assert!(
        !book.0.contains_key(&839),
        "stale Dismount dropped on restore"
    );
    assert!(
        !book.0.contains_key(&5437),
        "stale Dissonance dropped on restore"
    );
    assert!(book.0.contains_key(&1177), "learned skill survives restore");
}

const STANCE: i32 = 9010;
const SHARED: i32 = 9301;
const STANCE_ONLY: i32 = 9302;

fn stance_data(_name: &str) -> data::TransformData {
    let body = format!(
        r#"<skills><skill id="{SHARED}" level="3" /><skill id="{STANCE_ONLY}" level="2" /></skills>
        <additionalSkills>
            <skill id="{SHARED}" level="19" minLevel="44" />
            <skill id="{SHARED}" level="25" minLevel="60" />
        </additionalSkills>"#
    );
    let xml = format!(
        r#"<list><transform id="{STANCE}" type="MODE_CHANGE">
            <Male>{body}</Male><Female>{body}</Female>
        </transform></list>"#
    );
    let mut transforms = crate::game_loop::testutils::with_datapack_file(
        data::transform_data::TRANSFORM_DIR,
        &xml,
        data::TransformData::load_from,
    );
    assert!(transforms.is_transform_skill(SHARED));
    transforms.forget_learnable(&std::collections::BTreeSet::from([SHARED]));
    transforms
}

#[test]
fn a_learned_skill_shared_with_a_transform_survives_it() {
    use data::model::components::skills::TransformGrantedSkills;
    let (mut world, ..) = admin_world();
    world.data.transforms = stance_data("stance_shared_skill").into();
    let mut rx = ingame_player_access(&mut world, 1, 8947, 0);
    drain(&mut rx);
    world.player_mut(8947).level = 50;
    world.comp_mut::<SkillBook>(8947).0.insert(SHARED, 30);

    crate::game_loop::admin::transforms::apply_transform_state(&mut world, 8947, STANCE, true);
    let book = world.comp::<SkillBook>(8947);
    assert_eq!(
        book.0.get(&SHARED),
        Some(&19),
        "the stance's level for a level 50 player"
    );
    assert_eq!(book.0.get(&STANCE_ONLY), Some(&2), "granted");

    let save = build_save_data(&world, 8947).expect("save data");
    let mut saved = save.skills;
    saved.retain(|&(id, ..)| id == SHARED || id == STANCE_ONLY);
    let saved: Vec<_> = saved.iter().map(|&(id, level, _)| (id, level)).collect();
    assert_eq!(
        saved,
        [(SHARED, 30)],
        "the learned level is stored, a skill only the stance gave is not"
    );

    crate::game_loop::admin::transforms::remove_transform_state(&mut world, 8947);
    let book = world.comp::<SkillBook>(8947);
    assert_eq!(book.0.get(&SHARED), Some(&30), "the learned level is back");
    assert!(
        !book.0.contains_key(&STANCE_ONLY),
        "the stance's skill leaves with it"
    );
    assert!(!world.objects.has_component::<TransformGrantedSkills>(&8947));
}

#[test]
fn login_drops_only_transform_only_rows() {
    let (mut world, ..) = admin_world();
    world.data.transforms = stance_data("stance_login_rows").into();
    let rows = vec![(SHARED, 30, 0), (STANCE_ONLY, 2, 0)];
    let book = book_after_login(&mut world, 8948, rows);
    assert_eq!(book.0.get(&SHARED), Some(&30));
    assert!(!book.0.contains_key(&STANCE_ONLY));
}

fn basic_action_lists(pkts: &[Vec<u8>]) -> Vec<Vec<i32>> {
    let mut out = Vec::new();
    for p in pkts {
        if p.len() < 7 || !is_ex(p, 0x0060) {
            continue;
        }
        let rd = |o: usize| i32::from_le_bytes([p[o], p[o + 1], p[o + 2], p[o + 3]]);
        let count = usize::try_from(rd(3)).unwrap();
        if p.len() < 7 + count * 4 {
            continue;
        }
        out.push((0..count).map(|i| rd(7 + i * 4)).collect());
    }
    out
}

#[test]
fn admin_transform_swaps_and_restores_the_action_bar() {
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world.data.skill_data = dist::skills_owned();
    // The fixture's `ActionData` is empty, which would let the restore check
    // pass while proving nothing.
    world.data.action_data = data::ActionData::load_from(data::DIST_GAME).into();

    let expected = world
        .data
        .transforms
        .get(105)
        .expect("transform 105 loaded")
        .template(false)
        .actions
        .clone();
    assert!(
        !expected.is_empty(),
        "the dist template carries an <actions> block"
    );
    let default_bar = world.data.action_data.action_ids().to_vec();
    assert_ne!(
        expected, default_bar,
        "the form's bar must differ from the default, or this test proves nothing"
    );

    let mut gm_rx = gm_enters(&mut world, 8931);
    world.objects.add_components(&8931, TargetRef(Some(8931)));

    gm(&mut world, 1, "transform 105");
    let bars = basic_action_lists(&drain(&mut gm_rx));
    assert_eq!(
        bars.last(),
        Some(&expected),
        "transforming swaps the action bar for the template's <actions>"
    );

    gm(&mut world, 1, "untransform");
    let bars = basic_action_lists(&drain(&mut gm_rx));
    assert_eq!(
        bars.last(),
        Some(&default_bar),
        "untransforming restores ExBasicActionList.STATIC_PACKET"
    );
}

#[test]
fn transform_base_replaces_the_weapon_only_for_non_combat_forms() {
    const WEAPON: i32 = 41_320;
    const NON_COMBAT: i32 = 9011;
    const COMBAT: i32 = 9012;
    let (mut world, ..) = admin_world();
    for (id, kind, level_mod) in [(NON_COMBAT, "NON_COMBAT", 2.0), (COMBAT, "COMBAT", 1.5)] {
        let body = format!(
            r#"<common><base pAtk="7" /></common>
            <levels><level val="1" levelMod="{level_mod}" /></levels>"#
        );
        world.data.transforms.insert_xml_for_test(&format!(
            r#"<list><transform id="{id}" type="{kind}">
                <Male>{body}</Male><Female>{body}</Female>
            </transform></list>"#
        ));
    }
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id: WEAPON,
            kind: data::item_data::kinds::ItemKind::Weapon,
            body_part: data::item_data::SLOT_R_HAND,
            ..data::item_data::template::ItemTemplate::for_test()
        });
    world
        .data
        .item_data
        .insert_stats_for_test(WEAPON, vec![(Stat::PhysicalAttack, 40.0)]);

    let mut gm_rx = ingame_player_access(&mut world, 1, 8932, 100);
    let row = item_row(
        90_000,
        WEAPON,
        1,
        data::model::inventory::PaperdollSlot::RHand,
    );
    world
        .objects
        .add_components(&8932, Inventory::from_rows(&[row]));
    world.objects.add_components(&8932, TargetRef(Some(8932)));
    drain(&mut gm_rx);

    // With no stat bonus tables, p.atk is the base times the level modifier:
    // `(level + 89) / 100` untransformed.
    for (command, expected, why) in [
        (
            format!("transform {NON_COMBAT}"),
            7.0 * 2.0,
            "the form's <base> displaces the weapon",
        ),
        (
            "untransform".to_string(),
            40.0 * 0.9,
            "the weapon is back with the player's own form",
        ),
        (
            format!("transform {COMBAT}"),
            40.0 * 1.5,
            "a COMBAT form ignores <base> and keeps the weapon",
        ),
    ] {
        gm(&mut world, 1, &command);
        let p_atk = world.comp::<CombatStats>(8932).p_atk;
        assert!(
            (p_atk - expected).abs() < 1e-6,
            "{why}: expected {expected}, got {p_atk}"
        );
    }
}

#[test]
fn admin_untransform_stops_the_transform_buff() {
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world
        .data
        .skill_data
        .insert_for_test(dist::skills().get(2370, 1).unwrap().clone());
    let mut gm_rx = ingame_player_access(&mut world, 1, 8940, 100);
    drain(&mut gm_rx);
    land(&mut world, 8940, 8940, 2370);
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, 8940, 2370
    ));
    assert_ne!(
        world.player(8940).transform_id,
        0,
        "the scroll transformed the player"
    );

    gm(&mut world, 1, "untransform");
    assert_eq!(world.player(8940).transform_id, 0);
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, 8940, 2370
    ));
}
