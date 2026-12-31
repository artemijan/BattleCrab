use super::*;

#[test]
fn hero_aura_resolves_from_gm_config() {
    let (mut world, ..) = admin_world();
    world.data.gm.hero_aura = true;

    let _gm = ingame_player_access(&mut world, 1, 6401, 100);
    assert!(world.player(6401).hero_aura);

    let _user = ingame_player_access(&mut world, 2, 6402, 0);
    assert!(!world.player(6402).hero_aura);

    world.data.gm.hero_aura = false;
    let _gm2 = ingame_player_access(&mut world, 3, 6403, 100);
    assert!(!world.player(6403).hero_aura);
}

#[test]
fn gm_special_skills_are_granted_but_never_persisted() {
    const SUPER_HASTE: i32 = 7029;

    let (mut world, ..) = admin_world();
    world.data.skill_trees = dist::skill_trees_owned();
    assert!(
        world.data.skill_trees.gm_skills(false).len() > 1
            && !world.data.skill_trees.gm_skills(true).is_empty(),
        "sanity: both GM trees really loaded from the dist"
    );

    let mut rx = ingame_player_access(&mut world, 1, 6431, 100);
    drain(&mut rx);
    admin::apply_gm_startup(&mut world, 1, 6431);
    assert!(
        !world.comp::<SkillBook>(6431).0.contains_key(&SUPER_HASTE),
        "no kit while the config is off"
    );

    world.data.gm.give_special_skills = true;
    world.data.gm.give_special_aura_skills = true;
    let mut rx = ingame_player_access(&mut world, 2, 6432, 100);
    drain(&mut rx);
    admin::apply_gm_startup(&mut world, 2, 6432);
    let book = world.comp::<SkillBook>(6432).0.clone();
    assert!(book.contains_key(&SUPER_HASTE), "the kit is granted");

    let saved = build_save_data(&world, 6432).expect("save data");
    for (id, ..) in &saved.skills {
        assert!(
            !world.data.skill_trees.is_gm_skill(*id),
            "GM skill {id} must never become a learned row"
        );
    }
    assert!(
        book.contains_key(&SUPER_HASTE) && !saved.skills.iter().any(|(id, ..)| *id == SUPER_HASTE),
        "granted in the live book, absent from the save — the whole point"
    );
}

fn gm_on_itself(world: &mut World, oid: i32) -> UnboundedReceiver<bytes::Bytes> {
    let mut rx = ingame_player_access(world, 1, oid, 100);
    world.objects.add_components(&oid, TargetRef(Some(oid)));
    drain(&mut rx);
    rx
}

#[test]
fn admin_add_remove_and_set_skill() {
    let (mut world, ..) = admin_world();
    world.data.skill_data.insert_for_test(Skill {
        id: 1177,
        ..Default::default()
    });
    let mut gm_rx = gm_on_itself(&mut world, 8001);
    let level = |world: &World| world.comp::<SkillBook>(8001).0.get(&1177).copied();

    gm(&mut world, 1, "add_skill 99999999 1");
    assert_eq!(
        count_system_messages(&drain(&mut gm_rx)),
        1,
        "does-not-exist line"
    );

    gm(&mut world, 1, "add_skill 1177 1");
    assert_eq!(level(&world), Some(1), "skill added to the book");
    assert!(
        has_opcode(&drain(&mut gm_rx), 0x5F),
        "SkillList refresh sent"
    );

    gm(&mut world, 1, "remove_skill 1177");
    assert_eq!(level(&world), None, "skill removed");

    world.comp_mut::<TargetRef>(8001).0 = None;
    gm(&mut world, 1, "setskill 1177 1");
    assert_eq!(level(&world), Some(1), "skill added to the GM");
}

#[test]
fn admin_buff_applies_a_known_skill_and_stopbuff_removes_it() {
    let (mut world, ..) = admin_world();
    let mut gm_rx = gm_on_itself(&mut world, 8201);
    for id in [9601, 9602] {
        world.data.skill_data.insert_for_test(gm_buff(id));
    }

    gm(&mut world, 1, "buff 99999999 1");
    assert_eq!(
        count_system_messages(&drain(&mut gm_rx)),
        1,
        "does-not-exist line"
    );
    assert_eq!(all_buff_ids(&world, 8201), [0i32; 0]);

    gm(&mut world, 1, "buff 9601 1");
    gm(&mut world, 1, "buff 9602 1");
    assert_eq!(all_buff_ids(&world, 8201), [9601, 9602], "//buff applied");
    gm(&mut world, 1, "stopbuff 8201 9601");
    assert_eq!(all_buff_ids(&world, 8201), [9602], "only the named one");
}

#[test]
fn admin_getbuffs_lists_active_buffs() {
    let (mut world, ..) = admin_world();
    world.data.skill_data = dist::skills_owned();
    world.data.root = data::DIST_GAME.to_string();
    let mut gm_rx = gm_on_itself(&mut world, 8401);

    gm(&mut world, 1, "buff 1068 1");
    world.objects.add_components(&8401, TargetRef(None));
    drain(&mut gm_rx);
    gm(&mut world, 1, "getbuffs");
    assert!(has_system_message(
        &drain(&mut gm_rx),
        server_packets::sm_ids::THAT_IS_AN_INCORRECT_TARGET
    ));
    let name = world.player(8401).name.clone();
    let html = window_of(&mut world, &mut gm_rx, &format!("getbuffs {name}"));
    assert!(
        !html.contains("My text is missing"),
        "getbuff_skills.htm found"
    );
    assert!(
        html.contains("admin_viewskilleffects 8401 1068 1"),
        "the row links to the skill's effects: {html}"
    );
    assert!(
        html.contains("admin_stopbuff 8401 1068"),
        "buff row carries a cancel button"
    );
    assert!(
        !html.contains("admin_getbuffs "),
        "no pager for a single page: {html}"
    );
}

fn gm_buff(id: i32) -> Skill {
    Skill {
        id,
        name: format!("Buff {id}"),
        abnormal_time: 120,
        abnormal_type: format!("TEST_{id}"),
        effects: vec![model::skill::effects::SkillEffect::StatModifier(
            test_stat_modifier_effect(),
        )],
        ..Default::default()
    }
}

#[test]
fn admin_getbuffs_pages_at_seven() {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let mut gm_rx = gm_on_itself(&mut world, 8402);

    for id in 9601..=9608 {
        world.data.skill_data.insert_for_test(gm_buff(id));
        gm(&mut world, 1, &format!("buff {id} 1"));
    }
    drain(&mut gm_rx);

    let page = |world: &mut World, rx: &mut _, arg: &str| -> String {
        gm(world, 1, arg);
        served_html(rx).expect("getbuffs html")
    };

    let first = page(&mut world, &mut gm_rx, "getbuffs P8402");
    let rows = |h: &str| h.matches("admin_stopbuff 8402").count();
    assert_eq!(rows(&first), 7, "page one holds seven: {first}");
    assert!(
        first.contains("admin_getbuffs "),
        "a pager appears past one page"
    );

    let second = page(&mut world, &mut gm_rx, "getbuffs P8402 1");
    assert_eq!(rows(&second), 1, "page two holds the eighth: {second}");
}

#[test]
fn admin_viewskilleffects_lists_the_effects() {
    let (mut world, ..) = admin_world();
    world.data.skill_data.insert_for_test(Skill {
        effect_names: vec!["PhysicalAttack".into(), "Speed".into()],
        ..gm_buff(9609)
    });
    world.data.root = data::DIST_GAME.to_string();
    let mut gm_rx = gm_on_itself(&mut world, 8403);
    gm(&mut world, 1, "buff 9609 1");
    drain(&mut gm_rx);

    gm(&mut world, 1, "viewskilleffects 8403 9609 1");
    let html = served_html(&mut gm_rx).expect("effects html");
    assert!(
        !html.contains("My text is missing"),
        "getbuff_effects.htm found"
    );
    for effect in ["PhysicalAttack", "Speed"] {
        assert!(
            html.contains(&format!("Buff 9609 Lv. 1 ({effect})")),
            "the {effect} row: {html}"
        );
    }
    assert!(html.contains("admin_stopbuff 8403 9609"));

    gm(&mut world, 1, "viewskilleffects 999 9609 1");
    let pkts = drain(&mut gm_rx);
    assert!(pkts.iter().all(|p| decode_npc_html(p).is_none()));
}

#[test]
fn stopallbuffs_clears_timed_buffs_after_the_confirm_and_keeps_passives() {
    let (mut world, ..) = admin_world();
    let _gm_rx = ingame_player_access(&mut world, 1, 7831, 100);
    let entry = |skill_id: i32, passive: bool| model::skill::active_buff::ActiveBuff {
        displayed: !passive,
        skill_id,
        abnormal_type: format!("T{skill_id}"),
        abnormal_level: 1,
        expires_at_tick: world.tick + 1000,
        passive,
        ..test_buff()
    };
    world.objects.add_components(
        &7831,
        Buffs(vec![
            entry(1204, false),
            entry(1078, false),
            entry(313, true),
        ]),
    );

    gm(&mut world, 1, "stopallbuffs 7831");
    assert_eq!(pbuffs(&world, 7831), 3, "not cleared until confirmed");
    gm_cmd_confirmed(&mut world, "stopallbuffs 7831");
    let left: Vec<(i32, bool)> = world
        .comp::<Buffs>(7831)
        .0
        .iter()
        .map(|x| (x.skill_id, x.passive))
        .collect();
    assert_eq!(
        left,
        vec![(313, true)],
        "only the passive survives //stopallbuffs"
    );
}

#[test]
fn admin_sethero_toggles_status_skills_and_aura() {
    const ROOT: &str = data::DIST_GAME;
    let (mut world, ..) = admin_world();
    world.data.root = ROOT.to_string();
    world.data.skill_trees = dist::skill_trees_owned();
    let mut rx = ingame_player_access(&mut world, 1, 7301, 100);
    drain(&mut rx);
    world.objects.add_components(&7301, TargetRef(Some(7301)));
    assert!(
        !world.data.skill_trees.hero_skills().is_empty(),
        "hero skill tree loaded from XML"
    );

    gm_cmd_confirmed(&mut world, "sethero");
    let p = world.player(7301);
    assert!(p.is_hero && p.hero_aura, "hero status + aura on");
    assert!(
        world.comp::<SkillBook>(7301).0.contains_key(&395),
        "Heroic Miracle granted"
    );

    gm_cmd_confirmed(&mut world, "sethero");
    let p = world.player(7301);
    assert!(!p.is_hero, "hero status off");
    assert!(
        !world.comp::<SkillBook>(7301).0.contains_key(&395),
        "hero skill removed"
    );

    drain(&mut rx);
    gm_cmd_confirmed(&mut world, "givehero");
    let msgs = sm_texts(&drain(&mut rx));
    assert!(
        msgs.iter()
            .any(|t| t.contains("cannot claim the hero status")),
        "givehero blocked without a crowned hero"
    );
}

#[test]
fn admin_give_clan_skills_command_grants_targeted_clan() {
    use data::pledge_skill_tree::PledgeSkillLearn;

    let (mut world, _tx, mut db_rx, _link) = admin_world();
    world
        .data
        .skill_data
        .insert_for_test(passive_clan_test_skill(370));
    world.data.pledge_skill_trees.insert_for_test(
        PledgeSkillLearn {
            skill_id: 370,
            skill_level: 1,
            get_level: 3,
            social_class: Some(3),
            residencial: false,
            residence_ids: Vec::new(),
            level_up_sp: 0,
        },
        false,
    );

    let mut rx = ingame_player_access(&mut world, 1, 6500, 100);
    let clan_id = 0x3000_0077;
    let mut clan = test_clan(clan_id, 6500);
    clan.members = vec![clan_leader(6500)];
    world.clans.insert(clan_id, clan);
    world.player_mut(6500).clan_id = clan_id;
    world.objects.add_components(&6500, TargetRef(Some(6500)));
    drain(&mut rx);
    drain_db(&mut db_rx);

    gm(&mut world, 1, "give_clan_skills");

    assert_eq!(
        world.clans[&clan_id].skills.get(&370),
        Some(&1),
        "clan learned the pledge skill"
    );
    assert!(
        has_clan_skill(&world, 6500, 370),
        "skill applied to the online leader"
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::SaveClanSkill { skill_id: 370, .. })),
        "clan skill persisted"
    );
}

#[test]
fn getbuffs_follows_an_npc_target_and_a_name_argument() {
    let (mut world, ..) = admin_world();
    world.data.skill_data = dist::skills_owned();
    world.data.root = data::DIST_GAME.to_string();
    let mut t = data::npc_data::default_template(30001);
    t.name = "Buffed Mob".into();
    t.type_name = "Monster".into();
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let mut gm_rx = gm_on_itself(&mut world, 8410);
    gm(&mut world, 1, "buff 1068 1");
    world.objects.add_components(
        &NPC_OID,
        Buffs(vec![model::skill::active_buff::ActiveBuff {
            skill_id: 1204,
            abnormal_type: "WIND_WALK".into(),
            abnormal_level: 1,
            expires_at_tick: world.tick + 1000,
            ..test_buff()
        }]),
    );
    handle_action(&mut world, 1, &action_body(NPC_OID, 0));
    drain(&mut gm_rx);

    let html = window_of(&mut world, &mut gm_rx, "getbuffs");
    assert!(
        html.contains("Buffed Mob"),
        "the window names the NPC target, got: {html}"
    );
    assert!(
        html.contains(&format!("admin_stopbuff {NPC_OID} 1204")),
        "the NPC's buff is listed with its cancel button, got: {html}"
    );
    assert!(
        !html.contains("admin_stopbuff 8410 1068"),
        "the GM's own buffs must not be what an NPC target shows"
    );

    let gm_name = world.player(8410).name.clone();
    let html = window_of(&mut world, &mut gm_rx, &format!("getbuffs {gm_name}"));
    assert!(
        html.contains("admin_stopbuff 8410 1068"),
        "the named player's buffs, not the target's, got: {html}"
    );
}

#[test]
fn give_clan_skills_refuses_with_javas_two_distinct_messages() {
    let (mut world, mut gm_rx, _clanless_rx) = with_gm_and_other(7821, 7822);

    gm(&mut world, 1, "give_clan_skills");
    let pkts = drain(&mut gm_rx);
    assert!(
        has_system_message(&pkts, server_packets::sm_ids::INVALID_TARGET),
        "no target → INVALID_TARGET"
    );
    assert!(
        !has_system_message(
            &pkts,
            server_packets::sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER
        ),
        "and NOT the clan-member message"
    );

    world.objects.add_components(&7821, TargetRef(Some(7822)));
    gm(&mut world, 1, "give_clan_skills");
    let pkts = drain(&mut gm_rx);
    assert!(
        has_system_message(
            &pkts,
            server_packets::sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER
        ),
        "clanless target → THE_TARGET_MUST_BE_A_CLAN_MEMBER"
    );
    assert!(
        !has_system_message(&pkts, server_packets::sm_ids::INVALID_TARGET),
        "and NOT INVALID_TARGET — a resolved player is a valid target"
    );
}

#[test]
fn admin_remove_skills_generates_the_targets_own_skill_list() {
    let (mut world, ..) = admin_world();
    world.data.skill_data = dist::skills_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, 7130, 100);
    let _victim_rx = ingame_player(&mut world, 2, 7131, 0, 0, 0);
    world.objects.add_components(&7130, TargetRef(Some(7131)));
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&7131) {
        book.0.clear();
        book.0.insert(1177, 1);
    }
    drain(&mut gm_rx);

    let html = window_of(&mut world, &mut gm_rx, "remove_skills 0");
    assert!(
        html.contains("admin_remove_skill 1177"),
        "the page offers the skill the target actually knows: {html:.400}"
    );
    assert!(
        html.contains("Wind Strike"),
        "and names it, so the GM can tell what they are clicking"
    );
}

#[test]
fn admin_skill_test_plays_the_animation_at_the_gm() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, 7405, 100);
    add_test_npc(&mut world, NPC_OID, 20002, "Monster", 20, 100, 0, 0);
    world.data.skill_data.insert_for_test(Skill {
        id: 1177,
        level: 1,
        hit_time: 1500,
        ..Skill::default()
    });
    drain(&mut rx);

    gm(&mut world, 1, "skill_test 1177");
    let pkts = drain(&mut rx);
    assert_eq!(count_system_messages(&pkts), 1, "usage line");
    assert!(!has_opcode(&pkts, server_packets::opcodes::MAGIC_SKILL_USE));

    world
        .objects
        .add_components(&7405, TargetRef(Some(NPC_OID)));
    gm(&mut world, 1, "skill_test 1177");
    assert!(
        has_opcode(&drain(&mut rx), server_packets::opcodes::MAGIC_SKILL_USE),
        "the targeted NPC casts it at the GM"
    );

    gm(&mut world, 1, "skill_test 999999");
    let pkts = drain(&mut rx);
    assert!(!has_opcode(&pkts, server_packets::opcodes::MAGIC_SKILL_USE));
    assert_eq!(count_system_messages(&pkts), 0);
}
