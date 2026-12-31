use super::*;
use commons::number::ToNumber;
use data::pledge_skill_tree::PledgeSkillLearn;

fn level_8_clan(world: &mut World, id: i32, members: &[i32], skills: &[i32]) {
    world.clans.insert(
        id,
        data::model::clan::Clan {
            level: 8,
            members: members.iter().map(|&oid| clan_member_p(oid)).collect(),
            skills: skills.iter().map(|&skill| (skill, 1)).collect(),
            ..test_clan(id, members[0])
        },
    );
    for &oid in members {
        world.player_mut(oid).clan_id = id;
    }
}

fn register_pledge_skill(world: &mut World, id: i32, social_class: Option<u8>) {
    let skill = passive_clan_test_skill(id);
    world.data.skill_data.insert_for_test(skill);
    let learn = PledgeSkillLearn {
        skill_id: id,
        skill_level: 1,
        get_level: 3,
        social_class,
        residencial: false,
        residence_ids: Vec::new(),
        level_up_sp: 0,
    };
    world.data.pledge_skill_trees.insert_for_test(learn, false);
}

/// Pledge class 8 is social class 9, pledge class 5 is social class 6.
fn clan_given_two_skills() -> (World, db::CmdRx, i32, usize) {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    register_pledge_skill(&mut world, 370, Some(3));
    register_pledge_skill(&mut world, 371, Some(8));
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    drain_db(&mut db_rx);
    let clan_id = 0x3000_0055;
    level_8_clan(&mut world, clan_id, &[3001, 3002], &[]);
    let given = clans::give_clan_skills(&mut world, clan_id, false);
    (world, db_rx, clan_id, given)
}

#[test]
fn give_clan_skills_teaches_and_stores_what_the_clan_qualifies_for() {
    let (world, mut db_rx, clan_id, given) = clan_given_two_skills();
    assert_eq!(given, 2, "both level-3 pledge skills at clan level 8");
    let written = drain_db(&mut db_rx);
    let stored = |id: i32| {
        written.iter().any(|c| {
            matches!(c, db::DbCommand::SaveClanSkill { clan_id: clan, skill_id, skill_level: 1, .. }
                if (*clan, *skill_id) == (clan_id, id))
        })
    };
    for id in [370, 371] {
        assert_eq!(world.clans[&clan_id].skills.get(&id), Some(&1), "{id}");
        assert!(stored(id), "{id}: stored");
    }
}

#[test]
fn clan_skills_reach_the_members_of_the_social_class_until_the_clan_goes() {
    let (mut world, _db_rx, clan_id, _) = clan_given_two_skills();
    for (who, oid, id, gets) in [
        ("leader", 3001, 370, true),
        ("leader", 3001, 371, true),
        ("member", 3002, 370, true),
        ("member", 3002, 371, false),
    ] {
        assert_eq!(has_clan_skill(&world, oid, id), gets, "{who}, {id}");
        assert_eq!(pumped(&world, oid, id), gets, "{who}, {id}: buff");
    }

    let pkt = helpers::skill_list_packet(&world, 3001).expect("skill list");
    assert_eq!(pkt[0], 0x5F);
    let count_in_list = i32::from_le_bytes(pkt[1..5].try_into().unwrap());
    assert!(count_in_list >= 2, "it carries the 2 clan skills");

    clans::destroy_clan(&mut world, clan_id);
    for (oid, id) in [(3001, 370), (3001, 371), (3002, 370)] {
        assert!(!has_clan_skill(&world, oid, id), "{oid}, {id}: dispersed");
        assert!(!pumped(&world, oid, id), "{oid}, {id}: buff");
    }
}

#[test]
fn give_clan_skills_purges_residence_and_reapplies() {
    use data::model::components::skills::ClanSkills;

    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    register_pledge_skill(&mut world, 370, Some(3));
    let residence_skill = passive_clan_test_skill(590);
    world.data.skill_data.insert_for_test(residence_skill);
    world.data.pledge_skill_trees.insert_for_test(
        PledgeSkillLearn {
            skill_id: 590,
            skill_level: 1,
            get_level: 4,
            social_class: None,
            residencial: true,
            residence_ids: Vec::new(),
            level_up_sp: 0,
        },
        false,
    );

    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain_db(&mut db_rx);
    let clan_id = 0x3000_0056;
    level_8_clan(&mut world, clan_id, &[3001], &[370, 590]);
    world.objects.add_components(
        &3001,
        ClanSkills(rustc_hash::FxHashMap::from_iter([(590, 1)])),
    );

    let count = clans::give_clan_skills(&mut world, clan_id, false);

    assert!(
        !world.clans[&clan_id].skills.contains_key(&590),
        "residence skill purged from clan"
    );
    assert!(
        world.clans[&clan_id].skills.contains_key(&370),
        "clan skill kept"
    );
    let leader_skills = world.comp::<ClanSkills>(3001);
    assert!(
        !leader_skills.0.contains_key(&590),
        "residence skill reverted on the member"
    );
    assert!(
        leader_skills.0.contains_key(&370),
        "real clan skill applied immediately (no relog)"
    );
    let cmds = drain_db(&mut db_rx);
    assert!(cmds.iter().any(|c| matches!(c, db::DbCommand::DeleteClanSkill { clan_id: c, skill_id: 590 } if *c == clan_id)), "residence DB row deleted");
    assert_eq!(count, 1, "reports the clan's applied skill count");
}

#[test]
fn max_vitals_finalizers_apply_buff_modifiers() {
    use data::model::components::stats::StatModifiers;
    use data::model::stats::Stat;

    let (world, _db_rx, _link_rx) = quest_test_world();
    let t = world.data.player_templates.get(0).cloned().unwrap();
    let mut mods = StatModifiers::default();
    mods.mul.insert(Stat::MaxHp, 1.5);
    mods.add.insert(Stat::MaxHp, 100.0);
    mods.mul.insert(Stat::MaxMp, 2.0);
    mods.mul.insert(Stat::MaxCp, 1.2);

    let hp_base = t.base_hp_max(80) * world.data.stat_bonus.con_bonus(t.base_con);
    let mp_base = t.base_mp_max(80) * world.data.stat_bonus.men_bonus(t.base_men);
    let cp_base = t.base_cp_max(80) * world.data.stat_bonus.con_bonus(t.base_con);

    let base = data::model::components::stats::BaseStats::from_template(&t);
    let max_hp = |mods: &StatModifiers| {
        model::max_vitals::calc_max_hp(&world.data, &t, &base, 80, None, mods)
    };
    let hp = max_hp(&mods);
    let mp = model::max_vitals::calc_max_mp(&world.data, &t, &base, 80, None, &mods);
    let cp = model::max_vitals::calc_max_cp(&world.data, &t, &base, 80, &mods);
    assert!(
        (hp - (1.5 * hp_base + 100.0)).abs() < 1e-6,
        "MaxHp = mul*base + add"
    );
    assert!((mp - (2.0 * mp_base)).abs() < 1e-6, "MaxMp = mul*base");
    assert!((cp - (1.2 * cp_base)).abs() < 1e-6, "MaxCp = mul*base");
    assert!((max_hp(&StatModifiers::default()) - hp_base).abs() < 1e-6);
}

#[test]
fn superhaste_maxmp_doubles_mp() {
    use data::model::skill::effects::{SkillEffect, StatModifierEffect};
    use data::model::stats::{Stat, StatModifierType};

    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let haste = Skill {
        id: 92_702,
        level: 1,
        operate_type: OperateType::Toggle,
        abnormal_type: "TEST_HASTE".into(),
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::MaxMp,
            mode: StatModifierType::Per,
            amount: 100.0,
            ..Default::default()
        })],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(haste.clone());

    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let max_mp = |world: &World| world.vitals(3001).max_mp;
    let base_mp = max_mp(&world);
    assert!(base_mp > 0);

    effects::apply_skill_effects(&mut world, 3001, 3001, &haste);
    assert_eq!(max_mp(&world), base_mp * 2, "+100 % doubles the bar");

    effects::handle_buff_expire(&mut world, 3001, haste.id);
    assert_eq!(max_mp(&world), base_mp, "and it shrinks back");
}

#[test]
fn passive_max_mp_skill_boosts_mp_at_login() {
    use data::model::components::stats::StatModifiers;
    use data::model::skill::effects::SkillEffect;
    use data::model::skill::target::OperateType;
    use data::model::stats::{Stat, StatModifierType};

    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let mut s = passive_clan_test_skill(9001);
    s.operate_type = OperateType::Passive;
    s.effects = vec![SkillEffect::StatModifier(stat_modifier(
        Stat::MaxMp,
        StatModifierType::Per,
        100.0,
    ))];
    world.data.skill_data.insert_for_test(s);

    let t = world.data.player_templates.get(0).cloned().unwrap();
    let base_mp = model::max_vitals::calc_max_mp(
        &world.data,
        &t,
        &data::model::components::stats::BaseStats::from_template(&t),
        1,
        None,
        &StatModifiers::default(),
    );

    let mut chr = dummy_char(7001, "Mage");
    chr.skills = vec![(9001, 1, 0)];
    let bundle = Player::from_char(&world.data, &chr);
    assert_eq!(
        bundle.vitals.max_mp,
        (base_mp * 2.0).to_i32(),
        "passive MaxMp folded into max_mp at login"
    );
}

#[test]
fn clan_skills_move_max_hp_mp_cp() {
    use data::model::components::stats::{PlayerVitals, StatModifiers};
    use data::model::skill::effects::SkillEffect;
    use data::model::stats::{Stat, StatModifierType};

    let (mut world, mut db_rx, _link_rx) = quest_test_world();

    for (id, effs) in [
        (
            370,
            vec![
                (Stat::MaxMp, StatModifierType::Per, 100.0),
                (Stat::MaxHp, StatModifierType::Diff, 300.0),
            ],
        ),
        (
            371,
            vec![
                (Stat::MaxMp, StatModifierType::Per, 50.0),
                (Stat::MaxCp, StatModifierType::Per, 20.0),
            ],
        ),
    ] {
        register_pledge_skill(&mut world, id, None);
        let mut s = passive_clan_test_skill(id);
        s.effects = effs
            .into_iter()
            .map(|(stat, mode, amount)| {
                SkillEffect::StatModifier(stat_modifier(stat, mode, amount))
            })
            .collect();
        world.data.skill_data.insert_for_test(s);
    }

    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain_db(&mut db_rx);

    let (base_hp, base_mana, base_combat) = {
        let p = world.player(3001);
        let t = world
            .data
            .player_templates
            .get(p.class_id)
            .cloned()
            .unwrap();
        let inv = Some(world.bag(3001));
        let none = StatModifiers::default();
        let base = data::model::components::stats::BaseStats::from_template(&t);
        (
            model::max_vitals::calc_max_hp(&world.data, &t, &base, p.level, inv, &none),
            model::max_vitals::calc_max_mp(&world.data, &t, &base, p.level, inv, &none),
            model::max_vitals::calc_max_cp(&world.data, &t, &base, p.level, &none),
        )
    };

    let clan_id = 0x3000_00AA;
    level_8_clan(&mut world, clan_id, &[3001], &[]);
    clans::give_clan_skills(&mut world, clan_id, false);

    let v = *world.vitals(3001);
    let pv = *world.comp::<PlayerVitals>(3001);
    // Two percent buffs on MaxMp stack multiplicatively: 2.0 * 1.5 = 3.0.
    assert_eq!(
        v.max_mp,
        (base_mana * 3.0).to_i32(),
        "MaxMp % buffs stacked onto the bar"
    );
    assert_eq!(
        v.max_hp,
        (base_hp + 300.0).to_i32(),
        "flat MaxHp buff applied"
    );
    assert_eq!(
        pv.max_cp,
        (base_combat * 1.2).to_i32(),
        "MaxCp % buff applied"
    );
}

#[test]
fn siege_skills_granted_to_level5_clan_leader_only() {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let clan_id = 0x3000_0077;
    level_8_clan(&mut world, clan_id, &[3001, 3002], &[]);
    world.clans.get_mut(&clan_id).unwrap().level = 4;

    clans::on_enter_world(&mut world, 1, 3001);
    assert!(
        !has_clan_skill(&world, 3001, 247),
        "no siege skills below clan level 5"
    );

    clans::set_clan_level(&mut world, clan_id, 5);
    for id in [247, 19034, 19035] {
        assert!(
            has_clan_skill(&world, 3001, id),
            "leader gains siege skill {id} at clan level 5"
        );
    }
    clans::on_enter_world(&mut world, 2, 3002);
    assert!(
        !has_clan_skill(&world, 3002, 247),
        "non-leader member gets no siege skills"
    );

    // The siege skill set has no Outpost skills, so a castle adds nothing.
    world.clans.get_mut(&clan_id).unwrap().castle_id = 3;
    clans::on_enter_world(&mut world, 1, 3001);
    assert!(!has_clan_skill(&world, 3001, 844) && !has_clan_skill(&world, 3001, 845));

    clans::set_clan_level(&mut world, clan_id, 4);
    for id in [247, 19034, 19035] {
        assert!(
            !has_clan_skill(&world, 3001, id),
            "siege skill {id} removed"
        );
    }

    clans::set_clan_level(&mut world, clan_id, 5);
    assert!(clans::force_new_leader(&mut world, clan_id, 3002));
    assert!(!has_clan_skill(&world, 3001, 247), "ex-leader loses them");
    assert!(has_clan_skill(&world, 3002, 247), "new leader gains them");
}

#[test]
fn clan_skills_reapply_on_member_login() {
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    register_pledge_skill(&mut world, 370, Some(3));
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain_db(&mut db_rx);
    let clan_id = 0x3000_0066;
    level_8_clan(&mut world, clan_id, &[3001], &[370]);

    clans::on_enter_world(&mut world, 1, 3001);
    assert!(
        has_clan_skill(&world, 3001, 370),
        "clan skills re-derived on login"
    );
    assert!(
        world
            .objects
            .get_component::<SkillBook>(&3001)
            .is_some_and(|b| !b.0.contains_key(&370)),
        "clan skill is transient — never in the persisted SkillBook"
    );
}

#[test]
fn pledge_skill_has_info_but_no_learn() {
    use crate::game_loop::skills::acquire::handle_request_acquire_skill_info;
    use data::model::components::player::LastFolkNpc;

    const PLEDGE: i32 = 2;
    let (mut world, mut db_rx, _link_rx) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30026, "VillageMaster", 5, 100, 0, 0);
    world
        .data
        .skill_data
        .insert_for_test(passive_clan_test_skill(370));
    world.data.pledge_skill_trees.insert_for_test(
        PledgeSkillLearn {
            skill_id: 370,
            skill_level: 1,
            get_level: 3,
            social_class: None,
            residencial: false,
            residence_ids: Vec::new(),
            level_up_sp: 1_500,
        },
        false,
    );
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    install_clan(&mut world, 5000, &[3001, 3002]);
    world.clans.get_mut(&5000).unwrap().level = 3;
    world.clans.get_mut(&5000).unwrap().reputation_score = 10_000;
    drain_db(&mut db_rx);

    bypass(&mut world, 1, &format!("npc_{NPC_OID}_learn_clan_skills"));
    assert!(
        !drain(&mut a_rx).iter().any(|p| is_ex(p, 0xFA)),
        "no pledge list"
    );

    world.objects.remove_component::<LastFolkNpc>(&3001);
    world.objects.remove_component::<LastFolkNpc>(&3002);
    handle_request_acquire_skill_info(&world, 1, 370, 1, PLEDGE);
    commons::assert_empty!(drain(&mut a_rx));
    world.objects.add_components(&3001, LastFolkNpc(NPC_OID));
    world.objects.add_components(&3002, LastFolkNpc(NPC_OID));
    handle_request_acquire_skill_info(&world, 1, 370, 1, PLEDGE);
    assert!(
        drain(&mut a_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::ACQUIRE_SKILL_INFO)
    );
    handle_request_acquire_skill_info(&world, 2, 370, 1, PLEDGE);
    commons::assert_empty!(drain(&mut b_rx));

    handle_request_acquire_skill(&mut world, 1, &acquire_skill_body(370, 1, PLEDGE));
    assert!(world.clans[&5000].skills.is_empty());
    assert_eq!(world.clans[&5000].reputation_score, 10_000);
}
