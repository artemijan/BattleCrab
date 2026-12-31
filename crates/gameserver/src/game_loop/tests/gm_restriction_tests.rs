//! In the GM restriction keys of `General.ini`, `True` withdraws the GM
//! exemption rather than granting it.

use super::*;
use crate::game_loop::skills::conditions;
use data::model::skill::condition::SkillCondition;
use data::model::skill::{AffectType, Skill};

const GM_LEVEL: i32 = 100;

fn level_gated_skill() -> Skill {
    let mut skill = Skill::default();
    skill.conditions.push(SkillCondition::CheckLevel {
        min: 99,
        max: i32::MAX,
        affect: AffectType::Caster,
    });
    skill
}

const BOUND_QUEST_ITEM: i32 = 687;

fn say_line(pkt: &[u8]) -> Option<(String, String)> {
    if pkt[0] != server_packets::opcodes::SAY2 {
        return None;
    }
    let mut r = commons::network::PacketReader::new(&pkt[9..]);
    let name = r.read_string()?;
    r.read_i32()?;
    Some((name, r.read_string()?))
}

#[test]
fn gm_skill_restriction_true_binds_a_gm_to_skill_conditions() {
    for (key, expect_allowed) in [(true, false), (false, true)] {
        let (mut world, ..) = admin_world();
        world.cfg.general.gm_skill_restriction = key;
        let _rx = ingame_player_access(&mut world, 1, 7301, GM_LEVEL);
        let _t = ingame_player(&mut world, 2, 7302, 0, 0, 0);

        let skill = level_gated_skill();

        let allowed = conditions::check_cast(&world, 7301, &skill, 7302).is_ok();
        assert_eq!(
            allowed,
            expect_allowed,
            "GMSkillRestriction = {key}: the GM should {} cast",
            if expect_allowed { "" } else { "not" }
        );
    }
}

#[test]
fn gm_restart_fighting_exempts_only_a_gm_and_only_while_set() {
    for (key, access, expect_can_logout) in [
        (true, GM_LEVEL, true),
        (false, GM_LEVEL, false),
        (true, 0, false),
        (false, 0, false),
    ] {
        let (mut world, ..) = admin_world();
        world.cfg.general.gm_restart_fighting = key;
        let mut rx = ingame_player_access(&mut world, 1, 7305, access);
        crate::game_loop::combat::refresh_attack_stance(&mut world, 7305);
        drain(&mut rx);

        on_packet(&mut world, 1, &[cop::REQUEST_RESTART]);
        // `RestartResponse` goes out on success and failure alike, so check
        // whether the character left the world.
        let still_in_world = world.objects.has_component::<Player>(&7305);
        assert_eq!(
            !still_in_world, expect_can_logout,
            "GMRestartFighting = {key}, access {access}"
        );
    }
}

#[test]
fn gm_trade_restricted_items_gates_dropping_bound_and_quest_items() {
    for key in [false, true] {
        let (mut world, ..) = admin_world();
        world.cfg.general.gm_trade_restricted_items = key;
        world.data.item_data = data::dist::items_owned();
        let mut rx = ingame_player_access(&mut world, 1, 7306, GM_LEVEL);
        let bound = 90_001;
        give_item(&mut world, 7306, bound, BOUND_QUEST_ITEM, 1);
        drain(&mut rx);

        let pos = *world.position(7306);
        on_packet(
            &mut world,
            1,
            &drop_packet_for(bound, 1, pos.x, pos.y, pos.z),
        );
        let dropped = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&7306)
            .is_some_and(|i| i.by_object_id(bound).is_none());
        assert_eq!(
            dropped,
            key,
            "GMTradeRestrictedItems = {key}: the bound item should {} leave the inventory",
            if key { "" } else { "not" }
        );
    }
}

#[test]
fn the_announcer_name_is_appended_only_when_set_and_never_on_screen() {
    for (key, announced) in [(true, "hello [P7307]"), (false, "hello")] {
        let (mut world, ..) = admin_world();
        world.cfg.general.gm_announcer_name = key;
        let _gm_rx = ingame_player_access(&mut world, 1, 7307, GM_LEVEL);
        let mut other_rx = ingame_player(&mut world, 2, 7308, 0, 0, 0);
        drain(&mut other_rx);

        gm(&mut world, 1, "announce hello");
        let lines: Vec<String> = drain(&mut other_rx)
            .iter()
            .filter_map(|p| say_line(p))
            .map(|(_, text)| text)
            .collect();
        assert_eq!(lines, [announced], "GMShowAnnouncerName = {key}");

        gm(&mut world, 1, "announce_screen hello");
        let seen = drain(&mut other_rx);
        assert!(
            seen.iter().any(|p| contains_utf16(p, "hello")),
            "GMShowAnnouncerName = {key}: the screen message is shown"
        );
        assert!(
            !seen.iter().any(|p| contains_utf16(p, "P7307")),
            "announce_screen is exempt in Java"
        );
    }
}

#[test]
fn use_super_haste_as_gm_speed_redirects_the_command() {
    const SUPER_HASTE: i32 = 7029;
    let (mut world, ..) = admin_world();
    let _rx = ingame_player_access(&mut world, 1, 7309, GM_LEVEL);
    gm(&mut world, 1, "gmspeed 3");
    assert!(
        world
            .objects
            .get_component::<data::model::components::stats::StatModifiers>(&7309)
            .is_some_and(|m| m.fixed.contains_key(&data::model::stats::Stat::RunSpeed)),
        "the fixed run speed is what //gmspeed changes"
    );

    let (mut world, ..) = admin_world();
    for level in 1..=4 {
        world.data.skill_data.insert_for_test(Skill {
            id: SUPER_HASTE,
            level,
            abnormal_time: 600,
            abnormal_level: level,
            abnormal_type: "SPEED_UP_SPECIAL".into(),
            effects: vec![data::model::skill::effects::SkillEffect::StatModifier(
                data::model::skill::effects::StatModifierEffect {
                    stat: Stat::RunSpeed,
                    amount: 100.0,
                    ..test_stat_modifier_effect()
                },
            )],
            ..cast_test_base_skill()
        });
    }
    world.cfg.general.use_super_haste_as_gm_speed = true;
    let _rx = ingame_player_access(&mut world, 1, 7310, GM_LEVEL);
    gm(&mut world, 1, "gmspeed 3");
    assert!(
        world
            .objects
            .get_component::<data::model::components::stats::StatModifiers>(&7310)
            .is_some_and(|m| m.fixed.is_empty()),
        "forwarded — no fixed speed"
    );
    let landed: Vec<(i32, i32)> = world
        .comp::<Buffs>(7310)
        .0
        .iter()
        .map(|b| (b.skill_id, b.skill_level))
        .collect();
    assert_eq!(landed, [(SUPER_HASTE, 3)], "super haste of the level asked");
    let mul = crate::game_loop::helpers::stat_mul(&world, 7310, Stat::RunSpeed);
    assert!((mul - 2.0).abs() < 1e-9, "and it does its +100%: {mul}");
}

#[test]
fn only_a_gm_is_shown_html_paths_and_only_while_the_key_is_on() {
    for (key, access, expect_line) in [
        (true, GM_LEVEL, true),
        (true, 0, false),
        (false, GM_LEVEL, false),
    ] {
        let (mut world, ..) = admin_world();
        world.data.root = data::DIST_GAME.to_string();
        world.cfg.general.gm_debug_html_paths = key;
        let mut rx = ingame_player_access(&mut world, 1, 7311, access);
        drain(&mut rx);

        let _ = crate::game_loop::helpers::read_htm_for(
            &world,
            7311,
            format!("{}data/html/npcdefault.htm", world.data.root),
        );
        let row = format!("GMDebugHtmlPaths = {key}, access {access}");
        let sent = drain(&mut rx);
        let saw = sent
            .iter()
            .filter_map(|p| say_line(p))
            .any(|(name, text)| name == "HTML" && text == "html/npcdefault.htm");
        assert_eq!(saw, expect_line, "{row}");
        assert_eq!(sent.is_empty(), !expect_line, "{row}: nothing else is sent");
    }
}

#[test]
fn default_access_level_promotes_only_when_above_zero_and_defined() {
    let admin = data::AdminData::load_from(data::DIST_GAME);
    assert_eq!(admin.effective_access_level(0, 0), 0, "the dist's inert 0");
    assert_eq!(
        admin.effective_access_level(0, GM_LEVEL),
        GM_LEVEL,
        "a level-0 character is promoted"
    );
    assert_eq!(
        admin.effective_access_level(GM_LEVEL, 1),
        GM_LEVEL,
        "an already-privileged character is left alone"
    );
    assert_eq!(
        admin.effective_access_level(0, 999_999),
        0,
        "an undefined default falls back to 0"
    );
    // The `> 0` guard matters: a negative level folds to -1, the banned tier,
    // so `DefaultAccessLevel = -1` would ban every character.
    assert_eq!(
        admin.effective_access_level(0, -1),
        0,
        "a negative default is ignored, not resolved to the banned tier"
    );
    assert!(
        admin.access_level(-1).level < 0,
        "sanity: -1 really is a defined, negative tier"
    );
}
