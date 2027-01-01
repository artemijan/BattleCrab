use super::*;

use data::model::skill::effect_flag;
use data::model::skill::effects::SkillEffect;

const PLAYER: i32 = 5001;
const CID: u32 = 1;
const MOB_ID: i32 = 45000;
const RAID_ID: i32 = 45001;
const MOB_OID: i32 = NPC_OID;

pub(super) fn register_watcher(world: &mut World, id: i32, type_name: &str) {
    register_npc_with(world, id, type_name, 20, 500.0, |t| {
        t.name = format!("Watcher {id}");
        t.is_aggressive = true;
        t.aggro_range = 450;
        t.collision_radius = 10.0;
    });
}

fn stealth_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    for (id, type_name) in [(MOB_ID, "Monster"), (RAID_ID, "RaidBoss")] {
        register_watcher(&mut world, id, type_name);
    }
    (world, db, l)
}

/// `NpcAi.global_aggro` starts at -10 and rises by 1 per think tick (every 10
/// game ticks); a monster notices nobody until it reaches 0, about 100 ticks.
const AGGRO_WARMUP: u64 = 120;

#[test]
fn the_aggro_scan_and_the_two_ways_to_hide_from_it() {
    const GUARD_ID: i32 = 45002;
    let silent = Some((221, effect_flag::SILENT_MOVE));
    let feigning = Some((60, effect_flag::FAKE_DEATH));
    for (what, npc_id, buff, noticed) in [
        ("a monster, nothing on", MOB_ID, None, true),
        ("a monster, silent move", MOB_ID, silent, false),
        ("a raid boss, silent move", RAID_ID, silent, true),
        ("a monster, fake death", MOB_ID, feigning, false),
        ("a raid boss, fake death", RAID_ID, feigning, false),
        ("a guard, nothing on", GUARD_ID, None, true),
        ("a guard, silent move", GUARD_ID, silent, false),
    ] {
        let (mut world, _db, _l) = stealth_world();
        register_watcher(&mut world, GUARD_ID, "Guard");
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        if npc_id == GUARD_ID {
            world.player_mut(PLAYER).reputation = -500;
        }
        add_test_npc(&mut world, MOB_OID, npc_id, "", 20, 300, 0, 0);
        if let Some((skill_id, flag)) = buff {
            give_flag_buff(&mut world, PLAYER, skill_id, flag);
        }

        advance_world(&mut world, AGGRO_WARMUP);
        let hate = hate_on(&world, MOB_OID, PLAYER);
        assert_eq!(hate > 0.0, noticed, "{what}: hate {hate}");
    }
}

#[test]
fn an_access_level_without_aggro_spares_the_player_and_the_summon() {
    const SUMMON_ID: i32 = 45003;
    // The summon takes the first free NPC id.
    const MOB: i32 = NPC_OID + 50;
    for take_aggro in [true, false] {
        let (mut world, _db, _l) = stealth_world();
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        super::servitor_tests::register_summon(&mut world, SUMMON_ID, "Servitor", 20, 400.0, 200.0);
        let summon = crate::game_loop::servitor::summon_servitor(
            &mut world, PLAYER, SUMMON_ID, 1, 1200, 0, 0,
        )
        .unwrap();
        world.player_mut(PLAYER).access_level = 30;
        let access = data::admin_data::AccessLevel {
            level: 30,
            take_aggro,
            ..Default::default()
        };
        world.data.admin.insert_level_for_test(access);
        add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 300, 0, 0);

        for target in [PLAYER, summon] {
            assert_eq!(
                ai::notices_target(&world, MOB, target),
                take_aggro,
                "{target}"
            );
        }
        advance_world(&mut world, AGGRO_WARMUP);
        let hate = hate_on(&world, MOB, PLAYER) + hate_on(&world, MOB, summon);
        assert_eq!(hate > 0.0, take_aggro, "hate {hate}");

        combat::npc_receive_damage(&mut world, MOB, PLAYER, 1.0, combat::DamageHit::default());
        assert!(
            hate_on(&world, MOB, PLAYER) > 0.0,
            "an attacker is hated all the same"
        );
    }
}

#[test]
fn feigning_death_stops_a_grudge_already_held() {
    let (mut world, _db, _l) = stealth_world();
    // Seeded: the mob's idle rolls (random walk, return home) could drop the
    // hate entry.
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, MOB_OID, MOB_ID, "Monster", 20, 300, 0, 0);
    add_hate(&mut world, MOB_OID, PLAYER, 100.0, 100.0);
    give_flag_buff(&mut world, PLAYER, 60, effect_flag::FAKE_DEATH);

    advance_world(&mut world, AGGRO_WARMUP);
    let held = world
        .objects
        .get_component::<AggroList>(&MOB_OID)
        .and_then(|a| a.0.get(&PLAYER).map(|i| i.hate));
    assert_eq!(held, Some(0.0), "the entry stays, its hate stopped");
}

#[test]
fn damage_breaks_fake_death_but_a_miss_does_not() {
    let (mut world, _db, _l) = stealth_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, MOB_OID, MOB_ID, "Monster", 20, 300, 0, 0);
    give_flag_buff(&mut world, PLAYER, 60, effect_flag::FAKE_DEATH);
    let feigning = |world: &World| abnormal::flags_of(world, PLAYER) & effect_flag::FAKE_DEATH != 0;
    assert!(feigning(&world), "playing dead to begin with");

    for (damage, still) in [(0.0, true), (10.0, false)] {
        combat::apply_physical_damage(
            &mut world,
            MOB_OID,
            PLAYER,
            damage,
            combat::DamageHit::default(),
        );
        assert_eq!(feigning(&world), still, "after {damage} damage");
    }
}

#[test]
fn standing_up_sends_change_wait_type_and_revive() {
    let (mut world, _db, _l) = stealth_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    give_flag_buff(&mut world, PLAYER, 60, effect_flag::FAKE_DEATH);
    let _ = drain(&mut out);

    effects::handle_buff_expire(&mut world, PLAYER, 60);

    let opcodes: Vec<u8> = drain(&mut out)
        .iter()
        .filter_map(|p| p.first().copied())
        .collect();
    assert!(
        opcodes.contains(&server_packets::opcodes::CHANGE_WAIT_TYPE),
        "ChangeWaitType is broadcast, got {opcodes:?}"
    );
    assert!(
        opcodes.contains(&server_packets::opcodes::REVIVE),
        "and Revive alongside it, got {opcodes:?}"
    );
}

#[test]
fn a_fake_death_skill_sets_both_flags_while_it_lasts() {
    const FEIGN: i32 = 9850;
    let both = effect_flag::FAKE_DEATH | effect_flag::SILENT_MOVE;
    let (mut world, _db, _l) = stealth_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let feign = Skill {
        id: FEIGN,
        is_continuous: true,
        effect_point: 100,
        abnormal_time: 600,
        effects: vec![
            SkillEffect::FakeDeath {
                power: 1.0,
                ticks: 5,
            },
            SkillEffect::SilentMove,
        ],
        ..cast_test_base_skill()
    };
    world.data.skill_data.insert_for_test(feign.clone());
    drain(&mut out);

    assert!(effects::apply_continuous_effects(
        &mut world, PLAYER, PLAYER, &feign, None
    ));
    assert_eq!(abnormal::flags_of(&world, PLAYER) & both, both);
    assert!(
        drain(&mut out)
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::CHANGE_WAIT_TYPE)),
        "the player lies down"
    );

    effects::handle_buff_expire(&mut world, PLAYER, FEIGN);
    assert_eq!(abnormal::flags_of(&world, PLAYER) & both, 0);
}

#[test]
fn the_sit_stand_toggle_ends_fake_death() {
    let (mut world, _db, _l) = stealth_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    give_flag_buff(&mut world, PLAYER, 60, effect_flag::FAKE_DEATH);
    crate::game_loop::character::sit_stand::handle_sit_stand(&mut world, PLAYER);
    assert_eq!(
        abnormal::flags_of(&world, PLAYER) & effect_flag::FAKE_DEATH,
        0,
        "the effect is gone"
    );
    assert!(!crate::game_loop::character::sit_stand::is_sitting(
        &world, PLAYER
    ));
}
