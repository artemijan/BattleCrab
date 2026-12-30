//! `admin/transforms.rs` and `admin/mounts.rs` — transforming and riding,
//! and what each does to the action bar and the equipped weapon.

use super::*;

/// `//ride_strider` mounts the GM (durable `mount_type`/`mount_npc_id` + a Ride
/// broadcast); `//unride` clears it.
#[test]
fn admin_ride_and_unride() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8920, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("ride_strider"));
    let p = world.objects.get_component::<Player>(&8920).unwrap();
    assert_eq!(p.mount_type, 1, "strider = MountType 1");
    assert_eq!(p.mount_npc_id, 12526, "strider npc id");
    assert!(
        drain(&mut gm_rx)
            .iter()
            .any(|pk| pk[0] == server_packets::opcodes::RIDE),
        "Ride broadcast sent"
    );

    // Re-riding while mounted is refused (Java "already have a summon").
    on_packet(&mut world, 1, build_admin("ride_wolf"));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&8920)
            .unwrap()
            .mount_type,
        1,
        "still on the strider"
    );

    on_packet(&mut world, 1, build_admin("unride"));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&8920)
            .unwrap()
            .mount_type,
        0,
        "dismounted"
    );
}

/// Java `AdminRide`'s `isMounted() || hasSummon()` gate runs before *every*
/// `//ride_*` branch — including the transform-based `//ride_horse` — and
/// `AdminTransform` refuses a mounted target with SM 2063: a strider rider
/// can't stack a horse or a polymorph on top of the mount.
#[test]
fn admin_mounted_blocks_horse_and_transform() {
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    let mut gm_rx = ingame_player_access(&mut world, 1, 8925, 100);
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("ride_strider"));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&8925)
            .unwrap()
            .mount_type,
        1,
        "on the strider"
    );

    on_packet(&mut world, 1, build_admin("ride_horse"));
    {
        let p = world.objects.get_component::<Player>(&8925).unwrap();
        assert_eq!(p.transform_id, 0, "horse refused while mounted");
        assert_eq!(p.mount_type, 1, "still on the strider");
    }

    // `//transform` needs a player target: the GM targets itself.
    world.objects.add_components(&8925, TargetRef(Some(8925)));
    on_packet(&mut world, 1, build_admin("transform 106"));
    let p = world.objects.get_component::<Player>(&8925).unwrap();
    assert_eq!(p.transform_id, 0, "//transform refused while mounted");
    assert_eq!(p.mount_type, 1, "mount untouched");
}

/// `//transform` refuses **in water** (Java `player.isInWater()` → SM 2060).
///
/// The gate had no reader until `position::move_to::is_in_water` landed with the
/// water/swim work; the marker outlived its own blocker.
#[test]
fn admin_transform_refused_in_water() {
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    let mut rx = ingame_player_access(&mut world, 1, 8925, 100);
    drain(&mut rx);

    world.cfg.general.allow_water = true;
    // A water zone over the GM, then the revalidation Java runs on movement —
    // `checkWaterState` is what starts the drowning task, and that task (not
    // the zone) is what `Player.isInWater()` reports.
    insert_zone(
        &mut world,
        data::zone_data::ZoneKind::Water,
        -1000,
        1000,
        -1000,
        1000,
    );
    // Go through `revalidate_zone`, not `check_water_state` directly: since
    // the hot-paths work the latter reads the cached `ZoneFlags` mask that
    // revalidation writes, rather than walking the zone grid itself.
    zones::revalidate_zone(&mut world, 8925, true);
    assert!(
        crate::game_loop::space::water::is_drowning_task_active(&world, 8925),
        "fixture must actually be drowning for this to mean anything"
    );
    drain(&mut rx);

    // `//transform` needs a player target: the GM targets itself.
    world.objects.add_components(&8925, TargetRef(Some(8925)));
    on_packet(&mut world, 1, build_admin("transform 106"));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&8925)
            .unwrap()
            .transform_id,
        0,
        "//transform refused in water"
    );
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::YOU_CANNOT_POLYMORPH_INTO_THE_DESIRED_FORM_IN_WATER),
        "and says why"
    );
}

/// `//ride_bike` transforms the GM (transform 20001): durable transform id +
/// display id, the run speed overridden to the template's, and the transform's
/// skills granted; `//unride` reverts all of it.
#[test]
fn admin_ride_bike_transforms_and_reverts() {
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world.data.skill_data = dist::skills_owned();
    // Jet bike (20001) exists in the dist with run=170 + a Dismount skill.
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

    let mut gm_rx = ingame_player_access(&mut world, 1, 8930, 100);
    drain(&mut gm_rx);
    let base_run = world
        .objects
        .get_component::<Speeds>(&8930)
        .unwrap()
        .run_spd;

    on_packet(&mut world, 1, build_admin("ride_bike"));
    {
        let p = world.objects.get_component::<Player>(&8930).unwrap();
        assert_eq!(p.transform_id, 20001, "transformed into the bike");
        assert_eq!(
            p.transform_display_id, 20001,
            "display id == id on this dist"
        );
    }
    assert_eq!(
        world
            .objects
            .get_component::<Speeds>(&8930)
            .unwrap()
            .run_spd,
        bike_run + world.data.combat_caps.run_spd_boost,
        "the transform's run speed replaces the class base; RunSpeedBoost still adds"
    );
    assert!(
        world
            .objects
            .get_component::<SkillBook>(&8930)
            .unwrap()
            .0
            .contains_key(&bike_skill),
        "transform skill granted"
    );

    // Re-transforming while transformed is refused (Java polymorph message).
    on_packet(&mut world, 1, build_admin("ride_horse"));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&8930)
            .unwrap()
            .transform_id,
        20001,
        "still the bike"
    );

    on_packet(&mut world, 1, build_admin("unride"));
    let p = world.objects.get_component::<Player>(&8930).unwrap();
    assert_eq!(p.transform_id, 0, "reverted");
    assert_eq!(p.transform_display_id, 0, "display cleared");
    assert_eq!(
        world
            .objects
            .get_component::<Speeds>(&8930)
            .unwrap()
            .run_spd,
        base_run,
        "run speed restored"
    );
    assert!(
        !world
            .objects
            .get_component::<SkillBook>(&8930)
            .unwrap()
            .0
            .contains_key(&bike_skill),
        "transform skill removed"
    );
}

/// The transform-granted Dismount skill (839, `DispelBySlot TRANSFORM,-1` in
/// the dist) reverts a GM `//ride_bike` transform even though no buff backs it
/// — Java's `DispelBySlot` dispels "transformations (buff and by GM)" via
/// `stopTransformation`, and that skill is the only in-client revert path for
/// a ride transform. Before the fix the dispel only swept the buff list, so
/// clicking "transform back" was a silent no-op and the player stayed a bike.
#[test]
fn dismount_skill_reverts_gm_ride_transform() {
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world.data.skill_data = dist::skills_owned();

    let mut gm_rx = ingame_player_access(&mut world, 1, 8935, 100);
    drain(&mut gm_rx);
    let base_run = world
        .objects
        .get_component::<Speeds>(&8935)
        .unwrap()
        .run_spd;

    on_packet(&mut world, 1, build_admin("ride_bike"));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&8935)
            .unwrap()
            .transform_id,
        20001,
        "transformed into the bike"
    );

    // The dist parses 839 into a DispelBySlot with the TRANSFORM,-1 entry.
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
    let p = world.objects.get_component::<Player>(&8935).unwrap();
    assert_eq!(p.transform_id, 0, "transform dispelled");
    assert_eq!(p.transform_display_id, 0, "display cleared");
    assert_eq!(
        world
            .objects
            .get_component::<Speeds>(&8935)
            .unwrap()
            .run_spd,
        base_run,
        "run speed restored"
    );
}

/// Transform-granted skills are session-only (Java `_transformSkills`, which
/// `storeSkills` never writes): a flush while transformed must not persist
/// them, and rows a pre-filter flush already leaked into `character_skills`
/// are dropped on restore. Before the fix an autosave during `//ride_bike`
/// wrote Dismount 839 + Dissonance 5437 as learned rows, and 5437's passive
/// (Accuracy -50, P./M. Atk -95%) then followed the character across every
/// relog.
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
    on_packet(&mut world, 1, build_admin("ride_bike"));
    let book = world.objects.get_component::<SkillBook>(&8945).unwrap();
    for id in &bike_skills {
        assert!(
            book.0.contains_key(id),
            "skill {id} granted while transformed"
        );
    }

    // Flush mid-transform: the snapshot must not carry the transform skills.
    let save = build_save_data(&world, 8945).expect("save data");
    for id in &bike_skills {
        assert!(
            !save.skills.iter().any(|&(sid, _, _)| sid == *id),
            "transform skill {id} must not reach character_skills"
        );
    }

    // Restore with rows a pre-filter flush leaked: they're dropped, learned
    // skills survive.
    let mut chr = dummy_char(8946, "Poisoned");
    chr.skills = vec![(839, 1, 0), (5437, 2, 0), (1177, 1, 0)];
    crate::game_loop::client::lobby::enter_world::spawn_into(
        Player::from_char(&world.data, &chr),
        &mut world,
    );
    let book = world.objects.get_component::<SkillBook>(&8946).unwrap();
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

/// A made-up stance, a skill a tree teaches too and a skill only it grants.
const STANCE: i32 = 9010;
const SHARED: i32 = 9301;
const STANCE_ONLY: i32 = 9302;

/// The data of [`STANCE`] after `GameData::load_from` has consulted the skill
/// trees, which teach [`SHARED`].
fn stance_data(name: &str) -> data::TransformData {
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
    let mut transforms = crate::game_loop::tests::effect_scope_tests::with_datapack_file(
        name,
        data::transform_data::TRANSFORM_DIR,
        &xml,
        data::TransformData::load_from,
    );
    assert!(transforms.is_transform_skill(SHARED));
    transforms.forget_learnable(&std::collections::BTreeSet::from([SHARED]));
    transforms
}

/// Round 8: a learned skill that shares its id with a transform skill is kept.
/// Java holds transform skills apart (`Player._transformSkills`); the port
/// overrides the book entry and remembers the learned level
/// (`TransformGrantedSkills`). In the stance the player fights with the
/// stance's level, saves her own, and has it back on leaving; a skill only the
/// stance grants leaves with it and is never saved.
#[test]
fn a_learned_skill_shared_with_a_transform_survives_it() {
    use data::model::components::skills::TransformGrantedSkills;
    let (mut world, ..) = admin_world();
    world.data.transforms = stance_data("stance_shared_skill").into();
    let mut rx = ingame_player_access(&mut world, 1, 8947, 0);
    drain(&mut rx);
    world
        .objects
        .get_component_mut::<Player>(&8947)
        .unwrap()
        .level = 50;
    world
        .objects
        .get_component_mut::<SkillBook>(&8947)
        .unwrap()
        .0
        .insert(SHARED, 30);

    crate::game_loop::admin::transforms::apply_transform_state(&mut world, 8947, STANCE, true);
    let book = world.objects.get_component::<SkillBook>(&8947).unwrap();
    assert_eq!(
        book.0.get(&SHARED),
        Some(&19),
        "the stance's level for a level 50 player"
    );
    assert_eq!(book.0.get(&STANCE_ONLY), Some(&2), "granted");

    let save = build_save_data(&world, 8947).expect("save data");
    let saved = |id: i32| {
        save.skills
            .iter()
            .find(|&&(sid, _, _)| sid == id)
            .map(|&(_, l, _)| l)
    };
    assert_eq!(
        saved(SHARED),
        Some(30),
        "the learned level is what gets stored"
    );
    assert_eq!(
        saved(STANCE_ONLY),
        None,
        "a skill only the stance gave is not stored"
    );

    crate::game_loop::admin::transforms::remove_transform_state(&mut world, 8947);
    let book = world.objects.get_component::<SkillBook>(&8947).unwrap();
    assert_eq!(book.0.get(&SHARED), Some(&30), "the learned level is back");
    assert!(
        !book.0.contains_key(&STANCE_ONLY),
        "the stance's skill leaves with it"
    );
    assert!(!world.objects.has_component::<TransformGrantedSkills>(&8947));
}

/// Round 8: the login filter drops only skills no tree teaches: a stale row of
/// a skill only the form grants goes, a learned row stays though the form
/// grants that skill too.
#[test]
fn login_drops_only_transform_only_rows() {
    let (mut world, ..) = admin_world();
    world.data.transforms = stance_data("stance_login_rows").into();
    let mut chr = dummy_char(8948, "Knight");
    chr.skills = vec![(SHARED, 30, 0), (STANCE_ONLY, 2, 0)];
    crate::game_loop::client::lobby::enter_world::spawn_into(
        Player::from_char(&world.data, &chr),
        &mut world,
    );
    let book = world.objects.get_component::<SkillBook>(&8948).unwrap();
    assert_eq!(book.0.get(&SHARED), Some(&30));
    assert!(!book.0.contains_key(&STANCE_ONLY));
}

/// Every `ExBasicActionList` (0xFE 0x60 00) in `pkts`, decoded back to its id
/// list, so a test can compare against the template it expects.
fn basic_action_lists(pkts: &[Vec<u8>]) -> Vec<Vec<i32>> {
    let mut out = Vec::new();
    for p in pkts {
        if p.len() < 7 || !is_ex(p, 0x0060) {
            continue;
        }
        let rd = |o: usize| i32::from_le_bytes([p[o], p[o + 1], p[o + 2], p[o + 3]]);
        let count = rd(3) as usize;
        if p.len() < 7 + count * 4 {
            continue;
        }
        out.push((0..count).map(|i| rd(7 + i * 4)).collect());
    }
    out
}

/// Java `Transform.onTransform` sends `ExBasicActionList(template.actions)`,
/// and `onUntransform` sends `ExBasicActionList.STATIC_PACKET` — the client's
/// action bar becomes the form's own and is restored on the way out. All 174
/// templates on this dist carry an `<actions>` block, so the swap is the half
/// of the transform data a GM can reach on every single one of them.
#[test]
fn admin_transform_swaps_and_restores_the_action_bar() {
    let (mut world, ..) = admin_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    world.data.skill_data = dist::skills_owned();
    // The fixture world ships an *empty* ActionData, which would make the
    // restore leg below compare an empty bar against an empty bar and pass
    // while proving nothing. Load the real one.
    world.data.action_data = data::ActionData::load_from(data::DIST_GAME).into();

    // Transform 105 is one of the two forms a *player* can actually enter on
    // this dist (the Rabbits event casts it), which is why it is the one worth
    // pinning here rather than an admin-only id.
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

    let mut gm_rx = ingame_player_access(&mut world, 1, 8931, 100);
    drain(&mut gm_rx);
    // `//transform` needs a player target: the GM targets itself.
    world.objects.add_components(&8931, TargetRef(Some(8931)));

    on_packet(&mut world, 1, build_admin("transform 105"));
    let bars = basic_action_lists(&drain(&mut gm_rx));
    assert_eq!(
        bars.last(),
        Some(&expected),
        "transforming swaps the action bar for the template's <actions>"
    );

    on_packet(&mut world, 1, build_admin("untransform"));
    let bars = basic_action_lists(&drain(&mut gm_rx));
    assert_eq!(
        bars.last(),
        Some(&default_bar),
        "untransforming restores ExBasicActionList.STATIC_PACKET"
    );
}

/// Java `IStatFunction.calcWeaponBaseValue`: the transform's `<base>` values
/// replace the equipped weapon's for every form *except* `COMBAT` and
/// `MODE_CHANGE`, which keep the weapon.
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
    // Java's `//transform` needs a player target (no self fallback).
    world.objects.add_components(&8932, TargetRef(Some(8932)));
    drain(&mut gm_rx);

    // The test world has no stat bonus tables, so p.atk is the base times the
    // level modifier: `(level + 89) / 100` untransformed, else the form's own.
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
        on_packet(&mut world, 1, build_admin(&command));
        let p_atk = world
            .objects
            .get_component::<CombatStats>(&8932)
            .unwrap()
            .p_atk;
        assert!(
            (p_atk - expected).abs() < 1e-6,
            "{why}: expected {expected}, got {p_atk}"
        );
    }
}

/// `//untransform` is `stopTransformation(true)`: the transforming buff
/// itself stops (icon gone, no later expiry to revert a newer form), not only
/// the form.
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
        world
            .objects
            .get_component::<Player>(&8940)
            .unwrap()
            .transform_id,
        0,
        "the scroll transformed the player"
    );

    on_packet(&mut world, 1, build_admin("untransform"));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&8940)
            .unwrap()
            .transform_id,
        0
    );
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, 8940, 2370
    ));
}
