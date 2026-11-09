//! Taking the Orc Fortress: the flag raised on the flagpole, the condition,
//! the change of owner and what follows it.

use super::*;
use crate::game_loop::siege::combat_flag::{self, ORC_FORTRESS_FLAG};
use crate::game_loop::siege::fort_capture;
use crate::game_loop::siege::orc_fortress::{self, ORC_FORTRESS};
use crate::model::Player;
use crate::model::components::commerce::GroundItem;
use crate::model::components::skills::ClanSkills;
use crate::model::fort::Fort;
use crate::model::npc::Npc;
use crate::model::static_object::StaticObj;
use crate::network::server_packets::sm_ids;

const PLAYER: i32 = 4801;
const DEFENDER: i32 = 4802;
const CLAN: i32 = 81;
const OWNER_CLAN: i32 = 82;
/// Beside the flagpole (110387, -16638, -966).
const POLE_SIDE: (i32, i32, i32) = (110420, -16638, -966);
const NOW: i64 = 20_000 * 86_400_000 + 10 * 3_600_000 + 54 * 60_000;
const FLAG_DISPLAY: i32 = 52001;
const OWNER_BUFF: i32 = 52016;

fn capture_world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x5000_0000..0x5000_4000;
    world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        Arc::new(crate::scripts::orc_fortress::GregSentry),
    ]));
    world.orc_fortress = Some(Fort {
        id: ORC_FORTRESS,
        name: "OrcFortess".into(),
        ..Default::default()
    });
    crate::model::static_object::spawn_static_objects(&mut world);
    let (x, y, z) = POLE_SIDE;
    let rx = ingame_player(&mut world, 1, PLAYER, x, y, z);
    let owner_rx = ingame_player(&mut world, 2, DEFENDER, 78000, 148000, -3500);
    add_clan(&mut world, CLAN, PLAYER, 5);
    add_clan(&mut world, OWNER_CLAN, DEFENDER, 5);
    (world, rx, owner_rx)
}

fn add_clan(world: &mut World, id: i32, member: i32, level: i32) {
    let mut clan = test_clan(id, member);
    clan.level = level;
    clan.members.push(clan_member(member, "M"));
    world.clans.insert(id, clan);
    world
        .objects
        .get_component_mut::<Player>(&member)
        .unwrap()
        .clan_id = id;
}

fn fort(world: &World) -> &Fort {
    world.orc_fortress.as_ref().unwrap()
}

fn flagpole(world: &mut World) -> i32 {
    let mut pole = 0;
    world.objects.for_each_mut::<&StaticObj>(|s| {
        if s.static_id == 23170500 {
            pole = s.object_id;
        }
    });
    assert_ne!(pole, 0, "the flagpole spawns");
    pole
}

/// The battle running and the player wearing a flag, standing at the pole.
fn holding_a_flag(world: &mut World) {
    orc_fortress::start_siege(world, NOW);
    let seq = fort(world).seq;
    orc_fortress::handle_greg_spawn(world, seq);
    let mut greg = 0;
    {
        let World { objects, data, .. } = &mut *world;
        objects.for_each_mut::<&Npc>(|npc| {
            let (s, g, _) = npc.spawn_ref;
            if data.spawn_data.spawns[s].groups[g].name.as_deref()
                == Some("orc_fortress_greg_upper_left")
            {
                greg = npc.object_id;
            }
        });
    }
    crate::game_loop::npc::npc_do_die(world, greg, PLAYER);
    let flag = world
        .ground_item_regions
        .values()
        .flatten()
        .copied()
        .find(|oid| {
            world
                .objects
                .get_component::<GroundItem>(oid)
                .is_some_and(|g| g.item_id == ORC_FORTRESS_FLAG)
        })
        .unwrap();
    crate::game_loop::items::ground_items::pickup_ground_item(world, 1, PLAYER, flag);
    let p = world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&PLAYER)
        .unwrap();
    (p.x, p.y, p.z) = POLE_SIDE;
    let v = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&PLAYER)
        .unwrap();
    (v.max_mp, v.cur_mp) = (1000, 1000.0);
    assert!(combat_flag::is_equipped(world, PLAYER));
}

fn has_owner_buff(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<ClanSkills>(&oid)
        .is_some_and(|c| c.0.contains_key(&OWNER_BUFF))
}

#[test]
fn the_flag_skills_parse_with_their_start_effect() {
    use crate::model::skill::condition::SkillCondition;
    use crate::model::skill::effects::SkillEffect;
    let skills = dist::skills();
    for id in [52001, 52017] {
        let s = skills.get(id, 1).unwrap();
        assert!(
            s.conditions
                .iter()
                .any(|c| matches!(c, SkillCondition::CanTakeFort))
        );
        assert!(matches!(s.start_effects[..], [SkillEffect::TakeFortStart]));
        assert!(s.effects.iter().any(|e| matches!(e, SkillEffect::TakeFort)));
    }
}

#[test]
fn clicking_the_flagpole_selects_it() {
    let (mut world, _rx, _) = capture_world();
    let pole = flagpole(&mut world);
    crate::game_loop::combat::target::handle_action(&mut world, 1, &action_body(pole, 0));
    assert_eq!(
        crate::game_loop::combat::target::current(&world, PLAYER),
        Some(pole)
    );
}

#[test]
fn raising_the_flag_takes_the_fortress() {
    let (mut world, mut rx, mut owner_rx) = capture_world();
    world.orc_fortress.as_mut().unwrap().owner_clan_id = OWNER_CLAN;
    holding_a_flag(&mut world);
    let pole = flagpole(&mut world);
    drain(&mut rx);
    drain(&mut owner_rx);
    crate::game_loop::skills::cast::use_magic_on(
        &mut world,
        1,
        PLAYER,
        FLAG_DISPLAY,
        false,
        false,
        Some(pole),
    );
    // The owners hear who is raising it as the cast starts.
    assert!(has_sm(
        &drain(&mut owner_rx),
        sm_ids::S1_IS_TRYING_TO_DISPLAY_THE_FLAG
    ));
    advance_ticks(&mut world, 200);
    assert_eq!(fort(&world).owner_clan_id, CLAN);
    assert!(fort(&world).last_owned_time > 0);
    assert!(!fort(&world).in_progress);
    assert!(!combat_flag::is_equipped(&world, PLAYER));
    assert_eq!(
        crate::game_loop::character::inventory::count_of(&world, PLAYER, ORC_FORTRESS_FLAG),
        0
    );
    let mail: Vec<_> = world.mail.inbox(PLAYER).into_iter().cloned().collect();
    assert_eq!(mail.len(), 1);
    assert_eq!(mail[0].subject, "Orc Fortress");
    assert_eq!(
        world.mail.attachments[&mail[0].id].count_of(crate::data::item_data::ADENA_ID),
        30_000_000
    );
    assert!(has_owner_buff(&world, PLAYER));
    assert!(!has_owner_buff(&world, DEFENDER));
    assert_eq!(world.clans[&CLAN].reputation_score, 200);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::S1_IS_VICTORIOUS_IN_THE_FORTRESS_BATTLE_OF_S2
    ));
    assert_eq!(orc_fortress::fort_id_of_clan(&world, CLAN), ORC_FORTRESS);
    assert_eq!(orc_fortress::fort_id_of_clan(&world, OWNER_CLAN), 0);
}

#[test]
fn the_flag_goes_up_only_on_the_flagpole_during_the_battle() {
    let (mut world, _rx, _) = capture_world();
    let pole = flagpole(&mut world);
    let lines = |r: Result<(), crate::game_loop::skills::conditions::Refusal>| match r {
        Ok(()) => None,
        Err(r) => Some(match r.0 {
            Some(crate::game_loop::skills::conditions::RefusalLine::Lines(l)) => l.len(),
            _ => 0,
        }),
    };
    // No battle: "requirements are not met".
    assert_eq!(
        lines(fort_capture::can_take_fort(&world, PLAYER, pole)),
        Some(1)
    );
    world.orc_fortress.as_mut().unwrap().in_progress = true;
    assert_eq!(
        lines(fort_capture::can_take_fort(&world, PLAYER, pole)),
        None
    );
    // Anything else: "Invalid target".
    assert_eq!(
        lines(fort_capture::can_take_fort(&world, PLAYER, DEFENDER)),
        Some(1)
    );
    // A clan below level 4, on the wrong target: both lines.
    world.clans.get_mut(&CLAN).unwrap().level = 3;
    assert_eq!(
        lines(fort_capture::can_take_fort(&world, PLAYER, DEFENDER)),
        Some(2)
    );
    // `FortSiege.ini` `SiegeClanMinLevel` sets the bar.
    world.cfg.fort_siege.siege_clan_min_level = 3;
    assert_eq!(
        lines(fort_capture::can_take_fort(&world, PLAYER, pole)),
        None
    );
}

#[test]
fn a_castle_holder_takes_nothing() {
    let (mut world, _rx, _) = capture_world();
    world.orc_fortress.as_mut().unwrap().owner_clan_id = OWNER_CLAN;
    orc_fortress::start_siege(&mut world, NOW);
    world.clans.get_mut(&CLAN).unwrap().castle_id = 3;
    assert!(!fort_capture::set_owner(&mut world, CLAN, true, NOW));
    // The old owner has lost it all the same.
    assert_eq!(fort(&world).owner_clan_id, 0);
    assert!(!fort(&world).in_progress);
    assert_eq!(world.clans[&CLAN].reputation_score, 0);
}

#[test]
fn the_owners_members_get_the_residential_skill_at_login() {
    let (mut world, _rx, _) = capture_world();
    world.orc_fortress.as_mut().unwrap().owner_clan_id = OWNER_CLAN;
    crate::game_loop::clans::apply_clan_skills_to_member(&mut world, OWNER_CLAN, DEFENDER);
    assert!(has_owner_buff(&world, DEFENDER));
    assert_eq!(
        crate::game_loop::clans::pledge_standing(&world, OWNER_CLAN).fort_id,
        ORC_FORTRESS
    );
}
