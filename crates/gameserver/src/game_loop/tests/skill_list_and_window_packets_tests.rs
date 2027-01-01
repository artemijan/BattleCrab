use super::*;
use std::collections::BTreeMap;

use data::model::components::stats::ExpertisePenalty;
use network::server_packets::opcodes;

const CASTER: i32 = 3001;

#[test]
fn others_and_summon_targets_refuse_silently() {
    use crate::game_loop::skills::cast::target::SILENT_REFUSAL;
    let (mut world, _db, _l) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let caster = world.player(CASTER);
    let pos = *world.position(CASTER);
    for target_type in [TargetType::Others, TargetType::Summon] {
        let skill = Skill {
            id: 426,
            level: 1,
            target_type,
            ..Default::default()
        };
        assert_eq!(
            resolve_cast_target(&world, caster, &pos, None, &skill, false, false),
            Err(SILENT_REFUSAL),
            "{target_type:?}"
        );
    }
}

#[test]
fn enchant_routes_follow_java_hash_set_order() {
    let mut routes = [1001, 2001, 3001, 4001];
    crate::game_loop::skills::enchant::java_hash_set_order(&mut routes);
    assert_eq!(routes, [2001, 4001, 1001, 3001]);
    let mut two = [1001, 3001];
    crate::game_loop::skills::enchant::java_hash_set_order(&mut two);
    assert_eq!(two, [1001, 3001]);
}

#[test]
fn the_skill_list_goes_in_learn_order() {
    const FIRST_CLASS: i32 = 9001;
    const SECOND_CLASS: i32 = 9002;
    let (mut world, _db, _l) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let mut book = data::model::components::skills::SkillBook::default();
    for (class_id, id, get_level) in [
        (Some(SECOND_CLASS), 9501, 44),
        (Some(SECOND_CLASS), 9502, 40),
        (Some(FIRST_CLASS), 9503, 25),
        (Some(FIRST_CLASS), 9504, 20),
        (None, 9500, 0),
    ] {
        if let Some(class_id) = class_id {
            world.data.skill_trees.insert_for_test(
                class_id,
                data::skill_tree::SkillLearn {
                    skill_id: id,
                    skill_level: 1,
                    get_level,
                    ..Default::default()
                },
            );
        }
        book.0.insert(id, 1);
    }
    world
        .data
        .skill_trees
        .set_parent_for_test(SECOND_CLASS, FIRST_CLASS);
    world.objects.add_components(&CASTER, book);
    world
        .objects
        .get_component_mut::<Player>(&CASTER)
        .unwrap()
        .class_id = SECOND_CLASS;
    let ids: Vec<i32> = crate::game_loop::helpers::skill_list_rows(&world, CASTER)
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(ids, [9504, 9503, 9502, 9501, 9500]);
}

#[test]
fn grade_penalty_skills_are_listed() {
    let (mut world, _db, _l) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let listed = |world: &World, id: i32| {
        crate::game_loop::helpers::skill_list_rows(world, CASTER)
            .unwrap()
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.level)
    };
    assert_eq!(listed(&world, 6209), None);
    world.objects.add_components(
        &CASTER,
        ExpertisePenalty {
            weapon: 2,
            armor: 0,
        },
    );
    assert_eq!(listed(&world, 6209), Some(2), "weapon grade penalty");
    assert_eq!(listed(&world, 6213), None, "no armor penalty");
}

#[test]
fn the_clan_rank_is_cached() {
    let (mut world, _db, _l) = quest_test_world();
    let _rx = ingame_player(&mut world, 1, CASTER, 0, 0, 0);
    let mut clan = test_clan(5000, CASTER);
    clan.level = 5;
    world.clans.insert(5000, clan);
    assert_eq!(game_loop::clans::pledge_standing(&world, 5000).rank, 0);
    game_loop::clans::update_clan_ranks(&mut world);
    assert_eq!(game_loop::clans::pledge_standing(&world, 5000).rank, 1);
    game_loop::clans::set_clan_level(&mut world, 5000, 2);
    assert_eq!(
        game_loop::clans::pledge_standing(&world, 5000).rank,
        0,
        "below level 3 after the level change"
    );
}

#[test]
fn an_updated_skill_shortcut_is_a_player_slot() {
    let (mut world, _db, _l) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let mut shortcuts = Shortcuts(BTreeMap::default());
    shortcuts.put(Shortcut {
        slot: 0,
        page: 0,
        kind: ShortcutType::Skill,
        id: 1177,
        level: 1,
        sub_level: 0,
        character_type: 2,
        shared_reuse_group: -1,
    });
    world.objects.add_components(&CASTER, shortcuts);
    game_loop::client::shortcuts::update_skill_shortcuts(&mut world, CASTER, 1177, 2, 0);
    let sc = *world.comp::<Shortcuts>(CASTER).0.values().next().unwrap();
    assert_eq!((sc.level, sc.character_type), (2, 1));
}

#[test]
fn recruit_rows_keep_the_last_seen_identity() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, CASTER, 0, 0, 0);
    world.recruit_waiting.insert(
        CASTER,
        data::model::clan_entry::PledgeWaitingInfo {
            player_id: CASTER,
            level: 1,
            karma: 0,
            class_id: 0,
            name: "Old".into(),
        },
    );
    {
        let p = world.player_mut(CASTER);
        p.level = 40;
        p.class_id = 1;
    }
    game_loop::clans::recruit::on_logout(&mut world, CASTER);
    let w = &world.recruit_waiting[&CASTER];
    assert_eq!((w.name.as_str(), w.level, w.class_id), ("P3001", 40, 1));
}

#[test]
fn the_evolve_finalizer_sends_the_launch() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, CASTER, 0, 0, 0);
    drain(&mut rx);
    game_loop::servitor::evolve::evolve_finalizer(&mut world, CASTER);
    let pkts = drain(&mut rx);
    let launched = pkts
        .iter()
        .find(|p| p[0] == opcodes::MAGIC_SKILL_LAUNCHED)
        .expect("MagicSkillLaunched");
    let mut r = commons::network::PacketReader::new(&launched[1..]);
    r.read_i32();
    assert_eq!(r.read_i32(), Some(CASTER));
    assert_eq!(r.read_i32(), Some(2046));
}

#[test]
fn a_race_confirm_with_one_pick_missing_is_silent() {
    use crate::game_loop::activities::monster_race;
    let (mut world, ..) = test_world();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 2;
    world.monster_race.state = data::model::monster_race::RaceState::AcceptingBets;
    add_test_npc(&mut world, 600, 30995, "RaceManager", 70, 0, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 3");
    drain(&mut rx);
    monster_race::race_bypass(&mut world, 1, 100, 600, "BuyTicket 20");
    assert!(
        drain(&mut rx)
            .iter()
            .all(|p| p[0] != opcodes::NPC_HTML_MESSAGE),
        "no page"
    );
}
