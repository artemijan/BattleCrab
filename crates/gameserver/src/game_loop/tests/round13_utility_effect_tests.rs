//! Round 13 parity audit, utility effects (`build/utility.rs`): the fixes
//! from `docs/salvation/parity-audit-2026-12-23-round13-utility-effects.md`.

use super::*;
use crate::model::components::space::{Position, ZoneFlags};
use crate::model::skill::Skill;
use crate::model::skill::effects::{EscapeDest, SkillEffect};

const PLAYER: i32 = 13_001;
const OTHER: i32 = 13_002;
const CID: u32 = 1;

fn xy(world: &World, oid: i32) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&oid).unwrap();
    (p.x, p.y)
}

fn instant(effect: SkillEffect) -> Skill {
    Skill {
        id: 90_130,
        level: 1,
        effects: vec![effect],
        ..Default::default()
    }
}

/// The Player.ini scatter: on, 50 either way.
fn scatter_on(world: &mut World) {
    world.cfg.character.offset_on_teleport_enabled = true;
    world.cfg.character.max_offset_on_teleport = 50;
}

/// `Teleport.instant` is `teleToLocation(loc, true, null)`: the Scroll of
/// Escape lands within `MaxOffsetOnTeleport` of its point, not on it.
#[test]
fn a_teleport_scroll_lands_scattered_around_its_point() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    scatter_on(&mut world);
    // Skill 2213 level 1: Talking Island.
    let scroll = dist::skills().get(2213, 1).unwrap().clone();
    assert!(scroll.effects.iter().any(|e| matches!(
        e,
        SkillEffect::Teleport {
            x: -114558,
            y: 253605,
            ..
        }
    )));
    // `Rnd.get(-50, 50)` on x, then on y: +50, +50 (70 from the point, past
    // the collision floor, so nothing re-rolls).
    // Only the scatter's two: the magic crit is rolled by the damage and
    // heal handlers alone.
    world.force_rolls([100, 100]);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll);
    let (x, y) = xy(&world, PLAYER);
    assert!((x + 114558).abs() <= 50 && (y - 253605).abs() <= 50);
    assert_eq!((x, y), (-114558 + 50, 253605 + 50));
    assert_eq!(world.forced_rolls_len(), 0, "both rolls were spent");
}

/// `Escape` to an owned clan hall is `teleToLocation(TeleportWhereType,
/// null)`, which scatters like any typed teleport.
#[test]
fn a_clan_hall_escape_lands_scattered_around_the_restart_point() {
    let (mut world, ..) = combat_test_world();
    with_town(&mut world);
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .clan_id = 77;
    world
        .clan_halls
        .insert(21, hall(21, 77, (-100, -200, -300)));
    scatter_on(&mut world);
    // x, then y (no magic-crit roll for an escape).
    world.force_rolls([0, 100]);
    effects::apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &instant(SkillEffect::Escape {
            dest: EscapeDest::ClanHall,
        }),
    );
    let (x, y) = xy(&world, PLAYER);
    assert!((x + 100).abs() <= 50 && (y + 200).abs() <= 50);
    assert_eq!((x, y), (-150, -150));
}

/// `getTeleToLocation` skips every residence branch for a flier
/// (`!isFlyingMounted() && !isFlying()`): a wyvern rider's hall scroll is a
/// town escape.
#[test]
fn a_flying_player_escapes_to_town_not_to_the_hall() {
    let (mut world, ..) = combat_test_world();
    with_town(&mut world);
    world.cfg.character.random_respawn_in_town = false;
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    {
        let p = world.objects.get_component_mut::<Player>(&PLAYER).unwrap();
        p.clan_id = 77;
        p.mount_type = 2;
    }
    world
        .clan_halls
        .insert(21, hall(21, 77, (-100, -200, -300)));
    effects::apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &instant(SkillEffect::Escape {
            dest: EscapeDest::ClanHall,
        }),
    );
    assert_eq!(xy(&world, PLAYER), (5000, 6000), "the town, not the hall");
}

/// `TeleportToNpc` hops only when strictly closer than 900
/// (`isInsideRadius2D` is `<`): at exactly 900 it teleports.
#[test]
fn teleport_to_npc_hops_inside_900_and_teleports_at_900() {
    use crate::model::components::summons::SummonerRef;
    use crate::network::server_packets::opcodes::{FLY_TO_LOCATION, TELEPORT_TO_LOCATION};
    for (distance, hop) in [(899, true), (900, false)] {
        let (mut world, ..) = combat_test_world();
        world.data.npc_data = dist::npcs_owned();
        let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        // Power of Sayha (9373) and its T-shirt Portal (13354).
        let sayha = dist::skills().get(9373, 1).unwrap().clone();
        let portal =
            crate::game_loop::npc::spawn_npc_at(&mut world, 13354, distance, 0, 0, 0).unwrap();
        world.objects.add_components(&portal, SummonerRef(PLAYER));
        drain(&mut rx);
        effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &sayha);
        let out = drain(&mut rx);
        let has = |op: u8| out.iter().any(|p| p.first() == Some(&op));
        assert_eq!(xy(&world, PLAYER), (distance, 0), "at the portal");
        assert_eq!(has(FLY_TO_LOCATION), hop, "{distance}: a hop flies");
        assert_eq!(
            has(TELEPORT_TO_LOCATION),
            !hop,
            "{distance}: else a teleport"
        );
    }
}

/// `TeleportToTarget`: the caster moved, so its zones are revalidated at the
/// landing (Java revalidates the target, which stood still).
#[test]
fn teleport_to_target_revalidates_the_casters_zones() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let _rx2 = ingame_player(&mut world, CID + 1, OTHER, 300, 0, 0);
    effects::apply_skill_effects(
        &mut world,
        PLAYER,
        OTHER,
        &instant(SkillEffect::TeleportToTarget),
    );
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    assert_ne!((p.x, p.y), (0, 0), "the caster dashed");
    let flags = world.objects.get_component::<ZoneFlags>(&PLAYER).unwrap();
    assert_eq!(flags.last_validate, (p.x, p.y, p.z));
}

/// `ResetInstanceEntry` deletes the re-entry penalty of each listed
/// instance (`deleteInstanceTime`), in memory and in the database, and
/// leaves the others alone.
#[test]
fn reset_instance_entry_lifts_the_listed_penalties() {
    let (mut world, mut db, _l) = combat_test_world();
    world.data.instance_templates =
        crate::data::instance_data::InstanceData::load_from(crate::data::DIST_GAME).into();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.instances.set_reenter_penalty(PLAYER, 57, i64::MAX);
    world.instances.set_reenter_penalty(PLAYER, 99, i64::MAX);
    let _ = drain_db(&mut db);
    // Extra Pass: Kamaloka (Hall of the Abyss) — 57, 58, 60, … 72.
    let pass = dist::skills().get(2589, 1).unwrap().clone();
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &pass);
    assert_eq!(world.instances.instance_time(PLAYER, 57, 0).0, None);
    assert_eq!(
        world.instances.instance_time(PLAYER, 99, 0).0,
        Some(i64::MAX),
        "not on the pass"
    );
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteInstanceTime {
            char_id: PLAYER,
            instance_id: 57
        }
    )));
}

/// The class change sends `ExAcquireAPSkillList` ahead of `AcquireSkillDone`.
#[test]
fn the_class_change_sends_the_ability_list() {
    use crate::network::server_packets::opcodes;
    let (mut world, ..) = combat_test_world();
    let base = world.data.player_templates.get(0).unwrap().clone();
    let mut all = vec![base.clone()];
    for id in 1..=6 {
        let mut t = base.clone();
        t.class_id = id;
        all.push(t);
    }
    world.data.player_templates = crate::data::PlayerTemplateData::from_vec(all).into();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world
        .data
        .skill_data
        .insert_for_test(dist::skills().get(1570, 1).unwrap().clone());
    let index = crate::game_loop::character::subclass::add_subclass(&mut world, PLAYER, 3).unwrap();
    drain(&mut rx);
    let change = dist::skills().get(1566 + index, 1).unwrap().clone();
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &change);
    // The switch runs 500 ms after the skill (`ClassChange.instant`).
    advance_world(&mut world, 6);
    let out = drain(&mut rx);
    let ap = out.iter().position(|p| {
        p[0] == opcodes::EX && p[1..3] == opcodes::EX_ACQUIRE_AP_SKILL_LIST.to_le_bytes()
    });
    let done = out
        .iter()
        .rposition(|p| p[0] == opcodes::ACQUIRE_SKILL_DONE);
    let (Some(ap), Some(done)) = (ap, done) else {
        panic!("both packets went out: {ap:?} {done:?}");
    };
    assert!(ap < done, "the ability list comes first");
}

/// Report Status (6040), the bot-report `Flag`: the debuff lands, its
/// `onStart` raises the PvP flag, and its exit drops it.
#[test]
fn the_flag_debuff_lands_and_holds_the_pvp_flag() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let flag = |w: &World| {
        w.objects
            .get_component::<crate::model::components::combat::PvpState>(&PLAYER)
            .unwrap()
            .flag
    };
    let report = dist::skills().get(6040, 1).unwrap().clone();
    assert!(
        report
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::PvpFlag))
    );
    // The exit looks the skill up by id.
    world.data.skill_data.insert_for_test(report.clone());
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &report);
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 6040
    ));
    assert_eq!(flag(&world), 1);
    effects::handle_buff_expire(&mut world, PLAYER, 6040);
    assert_eq!(flag(&world), 0);
}

/// `SetSkill` of a skill `SkillData` does not hold returns: no book entry.
#[test]
fn set_skill_of_an_unknown_skill_adds_nothing() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    effects::apply_skill_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &instant(SkillEffect::SetSkill {
            skill_id: 999_999,
            skill_level: 1,
        }),
    );
    let book = world
        .objects
        .get_component::<crate::model::components::skills::SkillBook>(&PLAYER)
        .unwrap();
    assert!(!book.0.contains_key(&999_999));
}

/// The fame scroll (9439, +10,000) refreshes the character window.
#[test]
fn a_fame_scroll_sends_user_info() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let scroll = dist::skills().get(9439, 1).unwrap().clone();
    drain(&mut rx);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll);
    assert_eq!(
        world.objects.get_component::<Player>(&PLAYER).unwrap().fame,
        10_000
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p.first() == Some(&crate::network::user_info::OPCODE_USER_INFO))
    );
}
