//! `General.ini`'s GM-restriction family — the keys that decide what being a
//! GM actually exempts a character from.
//!
//! Three of them (`GMSkillRestriction`, `GMItemRestriction`,
//! `GMTradeRestrictedItems`) read as though they *grant* GM powers and in fact
//! **withdraw** them: Java's guard is `isGM() && !Config.KEY`, so setting the
//! key to `True` is what stops the exemption applying. This dist
//! sets two of the three, which is why the port letting GMs bypass everything
//! was a divergence rather than a convenience.

use super::*;
use crate::game_loop::skills::conditions;
use data::model::skill::condition::SkillCondition;
use data::model::skill::{AffectType, Skill};

/// A GM access level from the real table.
const GM_LEVEL: i32 = 100;

/// A skill no character in these fixtures can satisfy: level 99+.
fn level_gated_skill() -> Skill {
    let mut skill = Skill::default();
    skill.conditions.push(SkillCondition::CheckLevel {
        min: 99,
        max: i32::MAX,
        affect: AffectType::Caster,
    });
    skill
}

/// `Darin's Letter` — undroppable **and** a quest item, so one item exercises
/// both gates the key covers.
const BOUND_QUEST_ITEM: i32 = 687;

/// `(sender name, text)` of a `CreatureSay`, or `None` for any other packet.
fn say_line(pkt: &[u8]) -> Option<(String, String)> {
    if pkt[0] != server_packets::opcodes::SAY2 {
        return None;
    }
    // opcode, i32 sender id, i32 chat type, name, i32 NpcString id, text.
    let mut r = commons::network::PacketReader::new(&pkt[9..]);
    let name = r.read_string()?;
    r.read_i32()?;
    Some((name, r.read_string()?))
}

fn gm_world() -> World {
    let (mut world, ..) = test_world();
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    world
}

/// **The divergence this cluster was opened for.** `GMSkillRestriction` is
/// **True** on this dist, which means a GM is bound by every skill condition
/// like anyone else. The port skipped them all, behind a comment asserting the
/// key was off.
///
/// The `False` branch is asserted too, because a check that always refuses
/// would satisfy the `True` half on its own.
#[test]
fn gm_skill_restriction_true_binds_a_gm_to_skill_conditions() {
    for (key, expect_allowed) in [(true, false), (false, true)] {
        let mut world = gm_world();
        world.cfg.general.gm_skill_restriction = key;
        let _rx = ingame_player_access(&mut world, 1, 7301, GM_LEVEL);
        let _t = ingame_player(&mut world, 2, 7302, 0, 0, 0);

        // A condition no character can satisfy here: level 99 or above.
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

/// `GMRestartFighting` (**True** here) — the one key in the family that grants
/// rather than restricts: a GM may log out mid-fight, an ordinary player may
/// not.
///
/// All four combinations are covered, because the interesting failure is a
/// gate that exempts everyone or no one.
#[test]
fn gm_restart_fighting_exempts_only_a_gm_and_only_while_set() {
    for (key, access, expect_can_logout) in [
        (true, GM_LEVEL, true),
        (false, GM_LEVEL, false),
        (true, 0, false),
        (false, 0, false),
    ] {
        let mut world = gm_world();
        world.cfg.general.gm_restart_fighting = key;
        let mut rx = ingame_player_access(&mut world, 1, 7305, access);
        crate::game_loop::combat::refresh_attack_stance(&mut world, 7305);
        drain(&mut rx);

        on_packet(&mut world, 1, vec![cop::REQUEST_RESTART]);
        // `RestartResponse` goes out on **both** paths (Java sends TRUE as well
        // as FALSE), so the packet says nothing. What distinguishes them is
        // whether the character actually left the world.
        let still_in_world = world.objects.has_component::<Player>(&7305);
        assert_eq!(
            !still_in_world, expect_can_logout,
            "GMRestartFighting = {key}, access {access}"
        );
    }
}

/// `GMTradeRestrictedItems` (**False** here) and the drop gate. Java exempts on
/// `isGM() && GM_TRADE_RESTRICTED_ITEMS`, covering
/// **both** the undroppable gate and the quest-item gate.
///
/// The dist value means a GM currently may not drop either, which is what the
/// port already did — so the test exists to pin the *other* branch, the one an
/// operator reaches by turning the key on.
#[test]
fn gm_trade_restricted_items_gates_dropping_bound_and_quest_items() {
    for key in [false, true] {
        let mut world = gm_world();
        world.cfg.general.gm_trade_restricted_items = key;
        world.data.item_data = data::dist::items_owned();
        let mut rx = ingame_player_access(&mut world, 1, 7306, GM_LEVEL);
        let bound = 90_001;
        give_item(&mut world, 7306, bound, BOUND_QUEST_ITEM, 1);
        drain(&mut rx);

        let pos = *world
            .objects
            .get_component::<data::model::components::space::Position>(&7306)
            .unwrap();
        on_packet(
            &mut world,
            1,
            drop_packet_for(bound, 1, pos.x, pos.y, pos.z),
        );
        let dropped = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&7306)
            .map(|i| i.by_object_id(bound).is_none())
            .unwrap_or(false);
        assert_eq!(
            dropped,
            key,
            "GMTradeRestrictedItems = {key}: the bound item should {} leave the inventory",
            if key { "" } else { "not" }
        );
    }
}

/// `GMShowAnnouncerName` appends ` [Name]` to `//announce`, and Java
/// deliberately leaves `//announce_screen` alone — the screen message has no
/// room for it and returns before the append.
#[test]
fn the_announcer_name_is_appended_only_when_set_and_never_on_screen() {
    for (key, announced) in [(true, "hello [P7307]"), (false, "hello")] {
        let mut world = gm_world();
        world.cfg.general.gm_announcer_name = key;
        let _gm_rx = ingame_player_access(&mut world, 1, 7307, GM_LEVEL);
        let mut other_rx = ingame_player(&mut world, 2, 7308, 0, 0, 0);
        drain(&mut other_rx);

        on_packet(&mut world, 1, build_admin("announce hello"));
        let lines: Vec<String> = drain(&mut other_rx)
            .iter()
            .filter_map(|p| say_line(p))
            .map(|(_, text)| text)
            .collect();
        assert_eq!(lines, [announced], "GMShowAnnouncerName = {key}");

        // The screen message arrives, and never carries the name.
        on_packet(&mut world, 1, build_admin("announce_screen hello"));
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

/// `UseSuperHasteAsGMSpeed` (**False** here) makes `//gmspeed <n>` forward to
/// `//superhaste <n>` — a different effect entirely: the super-haste *skill*
/// rather than a run-speed multiplier. The argument is reinterpreted with it,
/// which is why the two branches have to be told apart by what they change.
#[test]
fn use_super_haste_as_gm_speed_redirects_the_command() {
    // Off: the multiplier moves.
    let mut world = gm_world();
    let _rx = ingame_player_access(&mut world, 1, 7309, GM_LEVEL);
    on_packet(&mut world, 1, build_admin("gmspeed 3"));
    assert!(
        world
            .objects
            .get_component::<data::model::components::stats::StatModifiers>(&7309)
            .is_some_and(|m| m.fixed.contains_key(&data::model::stats::Stat::RunSpeed)),
        "the fixed run speed is what //gmspeed changes"
    );

    // On: it forwards, so the multiplier is untouched and the super-haste
    // skill lands instead, at the level the argument names.
    /// `AdminSuperHaste.SUPER_HASTE_ID`.
    const SUPER_HASTE: i32 = 7029;
    let mut world = gm_world();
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
    on_packet(&mut world, 1, build_admin("gmspeed 3"));
    assert!(
        world
            .objects
            .get_component::<data::model::components::stats::StatModifiers>(&7310)
            .is_some_and(|m| m.fixed.is_empty()),
        "forwarded — no fixed speed"
    );
    let landed: Vec<(i32, i32)> = world
        .objects
        .get_component::<Buffs>(&7310)
        .unwrap()
        .0
        .iter()
        .map(|b| (b.skill_id, b.skill_level))
        .collect();
    assert_eq!(landed, [(SUPER_HASTE, 3)], "super haste of the level asked");
    let mul = crate::game_loop::helpers::stat_mul(&world, 7310, Stat::RunSpeed);
    assert!((mul - 2.0).abs() < 1e-9, "and it does its +100%: {mul}");
}

/// `GMDebugHtmlPaths` (**True** here): a GM is told the path of every html the
/// server serves them, and an ordinary player is not.
///
/// Java prints `newPath.substring(5)` — the path without its leading `data/`,
/// as a datapack author would write it — as a general-chat line from "HTML".
#[test]
fn a_gm_is_shown_the_path_of_every_html_served_to_them() {
    for (access, expect_line) in [(GM_LEVEL, true), (0, false)] {
        let mut world = gm_world();
        world.data.root = data::DIST_GAME.to_string();
        // `test_world` leaves this off deliberately: it is `True` on the dist
        // and in Java, but switching it on globally would add a chat line to
        // every packet-exact admin fixture that opens a dialog.
        world.cfg.general.gm_debug_html_paths = true;
        let mut rx = ingame_player_access(&mut world, 1, 7311, access);
        drain(&mut rx);

        let _ = crate::game_loop::helpers::read_htm_for(
            &world,
            7311,
            format!("{}data/html/npcdefault.htm", world.data.root),
        );
        let saw = drain(&mut rx)
            .iter()
            .filter_map(|p| say_line(p))
            .any(|(name, text)| name == "HTML" && text == "html/npcdefault.htm");
        assert_eq!(saw, expect_line, "access {access}");
    }
}

/// The key still gates it with a GM present.
#[test]
fn the_html_path_line_is_off_when_the_key_is() {
    let mut world = gm_world();
    world.data.root = data::DIST_GAME.to_string();
    world.cfg.general.gm_debug_html_paths = false;
    let mut rx = ingame_player_access(&mut world, 1, 7312, GM_LEVEL);
    drain(&mut rx);
    let _ = crate::game_loop::helpers::read_htm_for(
        &world,
        7312,
        format!("{}data/html/npcdefault.htm", world.data.root),
    );
    assert!(drain(&mut rx).is_empty());
}

/// `DefaultAccessLevel` (**0** here) promotes a character resolving to level 0,
/// behind Java's `> 0` guard. The guard is the feature: without it every
/// character would be re-resolved through the table, and a `0` in the config
/// would read as "promote everyone to 0" rather than "promote nobody".
///
/// An undefined level falls back to 0 rather than granting a tier that does not
/// exist.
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
    // The `> 0` guard is what makes a **negative** default harmless, and this
    // is the case that shows why it is a guard rather than an optimisation:
    // `AdminData.access_level` folds every negative to `-1`, the banned tier,
    // so without it a mistyped `DefaultAccessLevel = -1` would ban every
    // character on the server at login.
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
