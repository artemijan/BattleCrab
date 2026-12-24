//! Round 23 backlog, Network/packets second half
//! (`parity-audit-2026-12-24-round23-backlog-net-b`).

use super::*;

use crate::model::components::stats::ExpertisePenalty;
use crate::network::server_packets::{opcodes, sm_ids};

const CASTER: i32 = 3001;

fn create_room_body(min: i32, max: i32, cap: i32, title: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PARTY_MATCH_LIST);
    w.write_i32(0);
    w.write_i32(cap);
    w.write_i32(min);
    w.write_i32(max);
    w.write_i32(0);
    w.write_string(title);
    w.into_bytes()
}

/// `Others` with nothing selected and `Summon` with no servitor return null
/// with no message in Java: a bare ActionFailed.
#[test]
fn others_and_summon_targets_refuse_silently() {
    use crate::game_loop::skills::cast::target::SILENT_REFUSAL;
    let (mut world, _db, _l) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let caster = world.objects.get_component::<Player>(&CASTER).unwrap();
    let pos = *world.objects.get_component::<Position>(&CASTER).unwrap();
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

/// `getRouteForSkill` is a `FxHashSet<Integer>`: the routes go out in its
/// bucket order.
#[test]
fn enchant_routes_follow_java_hash_set_order() {
    let mut routes = [1001, 2001, 3001, 4001];
    crate::game_loop::skills::enchant::java_hash_set_order(&mut routes);
    assert_eq!(routes, [2001, 4001, 1001, 3001]);
    let mut two = [1001, 3001];
    crate::game_loop::skills::enchant::java_hash_set_order(&mut two);
    assert_eq!(two, [1001, 3001]);
}

/// The grade penalties join the skill list (`addSkill` in Java).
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

/// A room leader outside his own level band is refused, and no room is made
/// (J, fixed: Java registers a leader-less room).
#[test]
fn a_room_leader_outside_his_band_is_refused() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, CASTER, 0, 0, 0);
    drain(&mut rx);
    on_packet(&mut world, 1, create_room_body(90, 99, 9, "hunt"));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_ENTER_THAT_PARTY_ROOM
    ));
    assert!(world.matching_rooms.room_id_of(CASTER).is_none());
}

/// Java keeps the whole room title; only the history column is 21 wide.
#[test]
fn a_room_title_is_kept_whole() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, CASTER, 0, 0, 0);
    drain(&mut rx);
    let title = "A party room title of thirty-two";
    on_packet(&mut world, 1, create_room_body(1, 99, 9, title));
    let room = world.matching_rooms.room_id_of(CASTER).unwrap();
    assert_eq!(world.matching_rooms.get(room).unwrap().title, title);
}

/// The pledge windows read the rank cache `updateClanRanks` fills; a level
/// change refreshes the clan's own entry.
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

/// `updateShortcuts` writes a new slot with characterType 1.
#[test]
fn an_updated_skill_shortcut_is_a_player_slot() {
    let (mut world, _db, _l) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let mut shortcuts = Shortcuts(Default::default());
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
    let sc = *world
        .objects
        .get_component::<Shortcuts>(&CASTER)
        .unwrap()
        .0
        .values()
        .next()
        .unwrap();
    assert_eq!((sc.level, sc.character_type), (2, 1));
}

/// The recruitment rows keep the last-seen name, level and class at logout.
#[test]
fn recruit_rows_keep_the_last_seen_identity() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, CASTER, 0, 0, 0);
    world.recruit_waiting.insert(
        CASTER,
        crate::model::clan_entry::PledgeWaitingInfo {
            player_id: CASTER,
            level: 1,
            karma: 0,
            class_id: 0,
            name: "Old".into(),
        },
    );
    {
        let p = world.objects.get_component_mut::<Player>(&CASTER).unwrap();
        p.level = 40;
        p.class_id = 1;
    }
    game_loop::clans::recruit::on_logout(&mut world, CASTER);
    let w = &world.recruit_waiting[&CASTER];
    assert_eq!((w.name.as_str(), w.level, w.class_id), ("P3001", 40, 1));
}

/// `isSummonSpawn` is parsed off the dist (Birthday Cake 22034).
#[test]
fn summon_npc_reads_is_summon_spawn() {
    use crate::model::skill::effects::SkillEffect;
    let sd = dist::skills();
    let cake = sd.get(22034, 1).expect("Birthday Cake");
    assert!(cake.effects.iter().any(|e| matches!(
        e,
        SkillEffect::SummonNpc {
            summon_spawn: true,
            ..
        }
    )));
}

/// `EvolveFinalizer`: `MagicSkillLaunched(player, 2046, 1)` to the owner.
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

/// `RaceManager`'s `val == 20` restart needs both picks empty (`&&`); with a
/// lane and no price the confirm branch returns without a page.
#[test]
fn a_race_confirm_with_one_pick_missing_is_silent() {
    use crate::game_loop::activities::monster_race;
    let (mut world, ..) = test_world();
    world.cfg.general.allow_race = true;
    world.monster_race.race_number = 2;
    world.monster_race.state = crate::model::monster_race::RaceState::AcceptingBets;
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
