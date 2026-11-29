//! Essence's `SkillCaster` over Salvation's: Time Distortion, the ground fan
//! packet, the `SetHate*` ratio, the raid-boss support block, the raid and
//! champion flag, and a triggered attack's flag.

use super::*;
use crate::model::components::combat::PvpState;
use crate::model::components::space::GroundSkillTarget;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::{AffectScope, TargetType};

const CASTER: i32 = 3001;
const CID: u32 = 1;

fn flagged(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<PvpState>(&oid)
        .is_some_and(|s| s.flag > 0)
}

fn damage_skill(id: i32) -> Skill {
    Skill {
        id,
        name: format!("Strike {id}"),
        effect_point: -100,
        effects: vec![SkillEffect::MagicalDamage {
            power: 1.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
            abnormals: Vec::new(),
            abnormal_modifier: 1.0,
            repeat_count: 1,
            chance_to_repeat: 0,
        }],
        ..Default::default()
    }
}

/// `TIME_DISTORTION` adds 30 s to every reuse, and to a skill with none.
#[test]
fn time_distortion_adds_thirty_seconds_to_the_reuse() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    world
        .objects
        .get_component_mut::<Buffs>(&CASTER)
        .unwrap()
        .0
        .push(model::skill::active_buff::ActiveBuff {
            skill_id: 87455,
            abnormal_type: "TIME_DISTORTION".into(),
            ..test_buff()
        });
    let timed = Skill {
        id: 9600,
        reuse_delay: 4_000,
        ..Default::default()
    };
    let free = Skill {
        id: 9601,
        ..Default::default()
    };

    assert_eq!(set_skill_reuse(&mut world, CASTER, &timed), 34_000);
    assert_eq!(set_skill_reuse(&mut world, CASTER, &free), 30_000);
    let reuses = world.objects.get_component::<Reuses>(&CASTER).unwrap();
    assert_eq!(reuses.0.get(&timed.reuse_key()).unwrap().total_ms, 34_000);
    assert_eq!(reuses.0.get(&free.reuse_key()).unwrap().total_ms, 30_000);
}

fn ground_body(x: i32, y: i32, z: i32, skill_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(skill_id);
    w.write_i32(0);
    w.write_u8(0);
    w.into_bytes()
}

/// A `GROUND`/`FAN_PB` cast shows its aimed spot 100 ms after the cast
/// starts (`ExMagicSkillUseGround`), and forgets the spot when it lands.
#[test]
fn a_ground_fan_cast_shows_its_spot_then_forgets_it() {
    let (mut world, ..) = cast_test_world();
    let mut rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let skill = Skill {
        target_type: TargetType::Ground,
        affect_scope: AffectScope::FanPointBlank,
        cast_range: 900,
        effect_range: 1000,
        affect_range: 200,
        hit_time: 500,
        ..damage_skill(9602)
    };
    learn_skill(&mut world, CASTER, &skill);
    drain(&mut rx);

    handle_request_magic_skill_use_ground(&mut world, CID, &ground_body(300, 40, 0, 9602));
    let ground = |pkts: &[Vec<u8>]| {
        pkts.iter()
            .find(|p| {
                p[0] == 0xFE
                    && i16::from_le_bytes([p[1], p[2]])
                        == server_packets::opcodes::EX_MAGIC_SKILL_USE_GROUND
            })
            .cloned()
    };
    assert!(ground(&drain(&mut rx)).is_none(), "not with the cast start");

    advance_ticks(&mut world, 1);
    let pkt = ground(&drain(&mut rx)).expect("ExMagicSkillUseGround 100 ms on");
    let int = |at: usize| i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap());
    assert_eq!((int(3), int(7)), (CASTER, 9602));
    assert_eq!((int(11), int(15), int(19)), (300, 40, 0));

    advance_ticks(&mut world, 30);
    assert!(
        !world.objects.has_component::<GroundSkillTarget>(&CASTER),
        "the spot is forgotten once the fan lands"
    );
}

/// A mob template with `SetHate*` parameters.
fn hate_mob(world: &mut World, npc_id: i32, params: &[(&str, &str)]) {
    add_test_npc(world, NPC_OID, npc_id, "Monster", 5, 100, 0, 0);
    let mut template = world.data.npc_data.get(npc_id).unwrap().clone();
    for (k, v) in params {
        template.ai_params.insert((*k).into(), (*v).into());
    }
    world.data.npc_data.insert_for_test(template);
}

/// `getHateRatio`: a matching category adds its ratio; anyone but a player
/// draws ×1; a value Java cannot parse throws (`None`).
#[test]
fn the_hate_ratio_reads_the_set_hate_parameters() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let class_id = world
        .objects
        .get_component::<Player>(&CASTER)
        .unwrap()
        .class_id;
    world
        .data
        .categories
        .insert_for_test("ATTACKER_GROUP", &[class_id]);
    hate_mob(
        &mut world,
        20761,
        &[
            ("SetHateGroup", "ATTACKER_GROUP"),
            ("SetHateGroupRatio", "20"),
        ],
    );
    assert_eq!(
        game_loop::npc::hate_ratio(&world, NPC_OID, CASTER),
        Some(1.2)
    );
    assert_eq!(
        game_loop::npc::hate_ratio(&world, NPC_OID, NPC_OID + 50),
        Some(1.0),
        "not a player"
    );

    for (key, value) in [
        ("SetHateGroup", "attacker_group"),
        ("SetHateOccupation", "elven_wizard"),
        ("SetHateRace", "race_dark_elf"),
    ] {
        let mut template = world.data.npc_data.get(20761).unwrap().clone();
        template.ai_params.clear();
        template.ai_params.insert(key.into(), value.into());
        world.data.npc_data.insert_for_test(template);
        assert_eq!(
            game_loop::npc::hate_ratio(&world, NPC_OID, CASTER),
            None,
            "{key}={value} throws"
        );
    }
}

/// A throwing `getHateRatio` inside `addDamage`: the AI wake still seeds the
/// player with 1 hate, but the hit records no damage and no hit hate.
#[test]
fn an_unparseable_hate_parameter_drops_the_players_damage() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    hate_mob(&mut world, 20006, &[("SetHateRace", "race_human")]);

    combat::npc_receive_damage(&mut world, NPC_OID, CASTER, 50.0, combat::DamageHit::SKILL);

    let aggro = world.objects.get_component::<AggroList>(&NPC_OID).unwrap();
    let entry = aggro.0.get(&CASTER).expect("the wake lists the attacker");
    assert_eq!((entry.damage, entry.hate), (0.0, 1.0));
}

/// `DisableRaidBossHealFromPlayers`: a player's heal passes over a raid boss,
/// and a cast left with no target ends. A damage skill is untouched.
#[test]
fn a_disabled_raid_heal_passes_over_the_boss() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 29001, "RaidBoss", 40, 100, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, 20001, "Monster", 5, 120, 0, 0);
    let heal = Skill {
        id: 9603,
        effect_point: 100,
        effects: vec![SkillEffect::Heal { power: 100.0 }],
        ..Default::default()
    };

    let mut targets = vec![NPC_OID, NPC_OID + 1];
    assert!(game_loop::skills::cast::drop_supported_raids(
        &world,
        CASTER,
        &heal,
        &mut targets
    ));
    assert_eq!(targets.len(), 2, "off by default");

    world.cfg.grand_boss.disable_raidboss_heal_from_players = true;
    assert!(game_loop::skills::cast::drop_supported_raids(
        &world,
        CASTER,
        &heal,
        &mut targets
    ));
    assert_eq!(targets, vec![NPC_OID + 1]);
    let mut only_boss = vec![NPC_OID];
    assert!(!game_loop::skills::cast::drop_supported_raids(
        &world,
        CASTER,
        &heal,
        &mut only_boss
    ));

    let mut struck = vec![NPC_OID];
    assert!(game_loop::skills::cast::drop_supported_raids(
        &world,
        CASTER,
        &damage_skill(9604),
        &mut struck
    ));
    assert_eq!(struck, vec![NPC_OID]);
}

/// `FlagPlayerOnRaidAttack`: an offensive skill on a raid boss flags the
/// caster; without the key it does not.
#[test]
fn striking_a_raid_flags_only_with_the_key() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 29001, "RaidBoss", 40, 100, 0, 0);
    let strike = damage_skill(9605);

    game_loop::skills::cast::call_skill_on_targets(&mut world, CASTER, vec![NPC_OID], &strike);
    assert!(!flagged(&world, CASTER));

    world.cfg.pvp.flag_player_on_raid_attack = true;
    game_loop::skills::cast::call_skill_on_targets(&mut world, CASTER, vec![NPC_OID], &strike);
    assert!(flagged(&world, CASTER));
}

/// A triggered skill that deals damage flags its caster against the player
/// it hits, even at `effectPoint` 0.
#[test]
fn a_triggered_attack_on_a_player_flags_the_caster() {
    let (mut world, ..) = cast_test_world();
    let _a = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _b = ingame_caster(&mut world, 2, CASTER + 1, 50, 0);
    let proc = Skill {
        effect_point: 0,
        ..damage_skill(9606)
    };

    game_loop::skills::cast::trigger_cast(&mut world, CASTER, CASTER + 1, proc);

    assert!(flagged(&world, CASTER));
}
