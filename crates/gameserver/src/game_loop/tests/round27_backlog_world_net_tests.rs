//! Round 27 backlog (world/network): the world's x/y bounds (off-grid
//! disposal, spawn-point pull-in), the henna change's `CharInfo`, a GM's
//! targetable door and `broadcastModifiedStats`' per-stat `UserInfo` masks.

use super::*;
use crate::game_loop::space::position::{pos_of, region_cell_of, set_position};
use crate::model::region::{WORLD_X_MAX, WORLD_X_MIN, WORLD_Y_MAX, WORLD_Y_MIN};
use crate::model::skill::effects::SkillEffect;

/// Java's region array spans `(x >> 11) + OFFSET_X` in `0..=REGIONS_X`, so the
/// last 2048-unit column past `WORLD_X_MAX` is still on the grid; the spawn
/// pull-in puts a point past an edge 5000 units inside it.
#[test]
fn the_region_grid_ends_at_the_map_edges() {
    assert_eq!(
        (WORLD_X_MIN, WORLD_X_MAX, WORLD_Y_MIN, WORLD_Y_MAX),
        (-294_912, 294_912, -262_144, 294_912)
    );
    assert!(crate::model::region::on_region_grid(
        WORLD_X_MIN,
        WORLD_Y_MIN
    ));
    assert!(crate::model::region::on_region_grid(296_959, 296_959));
    assert!(!crate::model::region::on_region_grid(296_960, 0));
    assert!(!crate::model::region::on_region_grid(WORLD_X_MIN - 1, 0));
    assert!(!crate::model::region::on_region_grid(0, WORLD_Y_MIN - 1));

    assert_eq!(
        crate::model::region::pull_inside_world(WORLD_X_MAX + 1, WORLD_Y_MIN - 1),
        (WORLD_X_MAX - 5000, WORLD_Y_MIN + 5000)
    );
    assert_eq!(
        crate::model::region::pull_inside_world(WORLD_X_MAX, WORLD_Y_MIN),
        (WORLD_X_MAX, WORLD_Y_MIN),
        "the edge itself stays"
    );
}

/// `disposeOutOfBoundsObject` for a player: `stopMove(getLastServerPosition())`.
#[test]
fn a_player_off_the_grid_goes_back_to_the_last_server_position() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, 3001, WORLD_X_MAX, 0, 0);
    if let Some(p) = world.objects.get_component_mut::<Player>(&3001) {
        p.last_server_position = (WORLD_X_MAX, 0, 0);
    }
    set_position(&mut world, 3001, (WORLD_X_MAX + 5000, 0, 0));
    crate::game_loop::space::visibility::update_region(&mut world, 3001);
    assert_eq!(pos_of(&world, 3001), Some((WORLD_X_MAX, 0, 0)));
    assert_eq!(
        region_cell_of(&world, 3001),
        Some(crate::model::region::region_of(WORLD_X_MAX, 0, 0))
    );
}

/// `disposeOutOfBoundsObject` for an NPC: `deleteMe()`.
#[test]
fn an_npc_off_the_grid_is_deleted() {
    let (mut world, ..) = combat_test_world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, WORLD_X_MAX, 0, 0);
    set_position(&mut world, NPC_OID, (WORLD_X_MAX + 5000, 0, 0));
    crate::game_loop::space::visibility::update_npc_region(&mut world, NPC_OID);
    assert_eq!(region_cell_of(&world, NPC_OID), None);
    assert!(
        !world
            .npcs_visible_from(crate::model::region::region_of(WORLD_X_MAX, 0, 0))
            .contains(&NPC_OID)
    );
}

/// `Spawn.initializeNpc` → `spawnMe(x, y, z)` and `Player.restore` →
/// `setXYZInvisible(x, y, z)`: a point past an edge is pulled back inside.
/// The restored player's last server position stays the stored one.
#[test]
fn spawn_points_past_the_edge_are_pulled_inside() {
    let (mut world, ..) = combat_test_world();
    register_npc_vitals(&mut world, 20001, "Monster", 10, 100.0, 50.0);
    let oid = crate::game_loop::npc::spawn_npc_at(
        &mut world,
        20001,
        WORLD_X_MAX + 10_000,
        WORLD_Y_MIN - 10_000,
        0,
        0,
    )
    .expect("spawned");
    assert_eq!(
        pos_of(&world, oid),
        Some((WORLD_X_MAX - 5000, WORLD_Y_MIN + 5000, 0))
    );

    let mut chr = dummy_char(3002, "P3002");
    chr.x = WORLD_X_MIN - 100;
    chr.y = 1000;
    let bundle = Player::from_char(&world.data, &chr);
    assert_eq!(
        (bundle.position.x, bundle.position.y),
        (WORLD_X_MIN + 5000, 1000)
    );
    assert_eq!(bundle.player.last_server_position.0, WORLD_X_MIN - 100);
}

/// `addHenna` / `removeHenna` → `broadcastUserInfo(BASE_STATS, …)`, which
/// schedules the onlookers' `CharInfo` too.
#[test]
fn a_dye_change_schedules_char_info_for_onlookers() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    crate::game_loop::character::henna::apply_henna_change(&mut world, 1, 3001);
    assert!(
        world
            .objects
            .get_component::<Player>(&3001)
            .is_some_and(|p| p.char_info_pending)
    );
}

/// `Door.sendInfo`: `new StaticObjectInfo(this, player.isGM())`.
#[test]
fn a_gm_gets_the_targetable_door_info() {
    let (mut world, _db_tx, _db_rx, _link) = admin_world();
    let mut gm = ingame_player_access(&mut world, 1, 8901, 100);
    let mut pl = ingame_player_access(&mut world, 2, 8902, 0);
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(27_000_001, crate::data::door_data::DoorOpenMethod::None),
    );
    drain(&mut gm);
    drain(&mut pl);
    let expected = |world: &World, targetable: bool| {
        let d = world
            .objects
            .get_component::<crate::model::door::Door>(&door)
            .unwrap();
        let t = world.data.door_data.get(d.door_id).unwrap();
        server_packets::static_object_info_door(
            d,
            t,
            crate::game_loop::npc::doors::door_max_hp(world, d),
            crate::game_loop::npc::doors::door_open_state(world, door, d.door_id),
            targetable,
            crate::game_loop::npc::doors::door_siege(world, door, t.show_hp),
        )
    };
    for (oid, rx, gm_flag) in [(8901, &mut gm, true), (8902, &mut pl, false)] {
        let cs = world.clients.session_of_player(oid).unwrap();
        crate::game_loop::npc::doors::send_door_info(&world, cs, door);
        let pkts = drain(rx);
        assert_eq!(pkts.first(), Some(&expected(&world, gm_flag)));
        assert_ne!(expected(&world, true), expected(&world, false));
    }
}

/// The mask bytes of a `UserInfo` packet.
fn user_info_mask(pkt: &[u8]) -> [u8; 3] {
    pkt[11..14].try_into().unwrap()
}

fn last_user_info(pkts: &[Vec<u8>]) -> Option<[u8; 3]> {
    pkts.iter()
        .rev()
        .find(|p| p[0] == crate::network::user_info::OPCODE_USER_INFO)
        .map(|p| user_info_mask(p))
}

fn timed_buff(id: i32, effects: Vec<SkillEffect>) -> crate::model::skill::Skill {
    crate::model::skill::Skill {
        id,
        level: 1,
        operate_type: crate::model::skill::target::OperateType::Active,
        is_continuous: true,
        abnormal_time: 60,
        abnormal_type: format!("TYPE_{id}"),
        effects,
        ..Default::default()
    }
}

/// `broadcastModifiedStats`: a pAtk buff landing and leaving sends SLOTS +
/// ENCHANTLEVEL + STATS (mask bits 18, 5 and 8), not the full `UserInfo`.
#[test]
fn a_stat_buff_sends_only_the_changed_blocks() {
    let (mut world, ..) = cast_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let skill = timed_buff(
        27_001,
        vec![SkillEffect::StatModifier(test_stat_modifier_effect())],
    );
    world.data.skill_data.insert_for_test(skill.clone());
    drain(&mut rx);

    assert!(effects::apply_continuous_effects(
        &mut world, 3001, 3001, &skill, None
    ));
    assert_eq!(last_user_info(&drain(&mut rx)), Some([0x04, 0x80, 0x20]));
    assert!(
        world
            .objects
            .get_component::<Player>(&3001)
            .is_some_and(|p| p.char_info_pending),
        "onlookers get CharInfo"
    );

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, 3001, 27_001);
    assert_eq!(last_user_info(&drain(&mut rx)), Some([0x04, 0x80, 0x20]));
}

/// A run speed buff is the MULTIPLIER block (bit 12).
#[test]
fn a_speed_buff_sends_the_multiplier_block() {
    let (mut world, ..) = cast_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut pump = test_stat_modifier_effect();
    pump.stat = crate::model::stats::Stat::RunSpeed;
    let skill = timed_buff(27_002, vec![SkillEffect::StatModifier(pump)]);
    world.data.skill_data.insert_for_test(skill.clone());
    drain(&mut rx);

    assert!(effects::apply_continuous_effects(
        &mut world, 3001, 3001, &skill, None
    ));
    assert_eq!(last_user_info(&drain(&mut rx)), Some([0x04, 0x08, 0x20]));
}

/// No stat moved, so `broadcastModifiedStats` returns before sending
/// anything (J, fixed: Java's diff counts nearly every stat as changed).
#[test]
fn a_buff_without_stats_sends_no_user_info() {
    let (mut world, ..) = cast_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let skill = timed_buff(27_003, vec![SkillEffect::NoblesseBless]);
    world.data.skill_data.insert_for_test(skill.clone());
    drain(&mut rx);

    assert!(effects::apply_continuous_effects(
        &mut world, 3001, 3001, &skill, None
    ));
    assert_eq!(last_user_info(&drain(&mut rx)), None);
}
