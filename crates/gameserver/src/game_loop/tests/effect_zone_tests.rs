use super::*;

use crate::game_loop::space::effect_zones;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::zone_data::{EffectZoneParams, Zone, ZoneKind};

const PLAYER: i32 = 2001;
const CID: u32 = 1;
const BURN_ID: i32 = 8500;
const BUFF_ID: i32 = 8501;

fn zone_skill(id: i32, effect: SkillEffect, abnormal: &str) -> Skill {
    let skill = Skill {
        id,
        magic_type: 1,
        magic_level: 1,
        effect_point: -100,
        cast_range: -1,
        effect_range: -1,
        effects: vec![effect],
        ..Default::default()
    };
    if abnormal.is_empty() {
        return skill;
    }
    Skill {
        is_continuous: true,
        is_debuff: true,
        abnormal_time: 100,
        abnormal_level: 1,
        abnormal_type: abnormal.into(),
        ..skill
    }
}

fn params(skills: Vec<(i32, i32)>) -> EffectZoneParams {
    EffectZoneParams {
        skills,
        chance: 100,
        initial_delay: 0,
        reuse: 6000,
        enabled: true,
        casts_on_players: true,
        remove_effects_on_exit: false,
        show_danger_icon: true,
    }
}

fn insert_effect_zone(world: &mut World, p: EffectZoneParams) {
    world.data.zone_data.insert(Zone {
        effect: Some(p),
        ..cuboid_zone(ZoneKind::Effect, (-500, 500), (-500, 500))
    });
    refresh_zone_masks(world);
}

fn zone_world(x: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let burn = SkillEffect::MagicalDamage {
        power: 50.0,
        debuff_modifier: 1.0,
        races: Vec::new(),
        race_modifier: 1.0,
    };
    let pump = SkillEffect::StatModifier(test_stat_modifier_effect());
    for skill in [
        zone_skill(BURN_ID, burn, ""),
        zone_skill(BUFF_ID, pump, "MIGHT"),
    ] {
        world.data.skill_data.insert_for_test(skill);
    }
    let out = ingame_caster(&mut world, CID, PLAYER, x, 0);
    (world, out)
}

fn sweep(world: &mut World, n: usize) {
    zone_sweeps(world, n, effect_zones::effect_zone_tick);
}

#[test]
fn a_damage_zone_burns_the_living_players_inside_it() {
    let burn = || params(vec![(BURN_ID, 1)]);
    for (case, x, dead, zone, burns) in [
        ("standing inside", 0, false, burn(), true),
        ("outside the cuboid", 5000, false, burn(), false),
        ("a corpse", 0, true, burn(), false),
        (
            "disabled",
            0,
            false,
            EffectZoneParams {
                enabled: false,
                ..burn()
            },
            false,
        ),
        (
            // A `targetClass=Npc` zone reaches no one: only NPCs are tracked
            // inside, yet the tick affects only players.
            "targetClass=Npc",
            0,
            false,
            EffectZoneParams {
                casts_on_players: false,
                ..burn()
            },
            false,
        ),
        (
            "chance 0",
            0,
            false,
            EffectZoneParams {
                chance: 0,
                ..burn()
            },
            false,
        ),
    ] {
        let (mut world, _out) = zone_world(x);
        insert_effect_zone(&mut world, zone);
        world.vitals_mut(PLAYER).dead = dead;
        let before = hp(&world, PLAYER);
        assert!(before > 0.0, "{case}: there is HP to burn");

        sweep(&mut world, 20);
        assert_eq!(hp(&world, PLAYER) < before, burns, "{case}");
    }
}

/// The sweep runs every second; a zone acts once per its own reuse, counted
/// from the sweep that first saw it occupied.
#[test]
fn the_zone_fires_on_its_own_reuse_not_every_sweep() {
    const HEAL_ID: i32 = 8502;
    let (mut world, _out) = zone_world(0);
    world.data.skill_data.insert_for_test(Skill {
        effect_point: 100,
        ..zone_skill(HEAL_ID, SkillEffect::Heal { power: 10.0 }, "")
    });
    let v = world.vitals_mut(PLAYER);
    v.max_hp = 1_000_000;
    v.cur_hp = 1.0;
    insert_effect_zone(&mut world, params(vec![(HEAL_ID, 1)]));

    let mut fired_on = Vec::new();
    for n in 1..=14 {
        let before = hp(&world, PLAYER);
        sweep(&mut world, 1);
        if hp(&world, PLAYER) > before {
            fired_on.push(n);
        }
    }

    assert_eq!(fired_on, [7, 13], "armed on sweep 1, then every 6 s");
}

#[test]
fn a_buff_zone_grants_its_buff_once_not_repeatedly() {
    // Without the check against the level already held, the zone would re-cast
    // every reuse forever.
    let (mut world, _out) = zone_world(0);
    insert_effect_zone(&mut world, params(vec![(BUFF_ID, 1)]));

    sweep(&mut world, 30);

    let buffs = world.comp::<Buffs>(PLAYER);
    let count = buffs.0.iter().filter(|b| b.skill_id == BUFF_ID).count();
    assert_eq!(count, 1, "the zone buff should be held once, not stacked");
}

#[test]
fn multiple_skills_all_land_in_one_tick() {
    let (mut world, _out) = zone_world(0);
    // The burn lands first because nothing lands on the dead; this player only
    // cannot die.
    world.objects.add_components(
        &PLAYER,
        AdminFlags {
            undying: true,
            ..Default::default()
        },
    );
    insert_effect_zone(&mut world, params(vec![(BURN_ID, 1), (BUFF_ID, 1)]));
    let before = hp(&world, PLAYER);

    sweep(&mut world, 20);

    assert!(hp(&world, PLAYER) < before, "the damage skill landed");
    let buffs = world.comp::<Buffs>(PLAYER);
    assert!(
        buffs.0.iter().any(|b| b.skill_id == BUFF_ID),
        "and the buff skill landed too"
    );
}

fn walk_to(world: &mut World, out: &mut UnboundedReceiver<bytes::Bytes>, x: i32) -> Vec<Vec<u8>> {
    world.position_mut(PLAYER).x = x;
    crate::game_loop::space::zones::revalidate_zone(world, PLAYER, false);
    drain(out)
}

/// `EtcStatusUpdate` bit 0x02 is the danger-area icon, and compass 0x08 is
/// ALTERED.
#[test]
fn an_effect_zone_lights_the_danger_icon_and_the_altered_compass() {
    let (mut world, mut out) = zone_world(5000);
    insert_effect_zone(&mut world, params(vec![(BURN_ID, 1)]));
    crate::game_loop::space::zones::revalidate_zone(&mut world, PLAYER, true);
    drain(&mut out);

    let inside = walk_to(&mut world, &mut out, 0);
    assert_eq!(etc_status_mask(&inside).map(|m| m & 0x02), Some(0x02));
    assert_eq!(
        inside
            .iter()
            .filter_map(|p| compass_code(p))
            .collect::<Vec<_>>(),
        vec![server_packets::compass_zone::ALTERED]
    );

    let outside = walk_to(&mut world, &mut out, 5000);
    assert_eq!(etc_status_mask(&outside).map(|m| m & 0x02), Some(0));
    assert_eq!(
        outside
            .iter()
            .filter_map(|p| compass_code(p))
            .collect::<Vec<_>>(),
        vec![server_packets::compass_zone::GENERAL]
    );
}

#[test]
fn an_effect_zone_without_the_danger_icon_sends_no_etc_status() {
    let (mut world, mut out) = zone_world(5000);
    let mut p = params(vec![(BURN_ID, 1)]);
    p.show_danger_icon = false;
    insert_effect_zone(&mut world, p);
    crate::game_loop::space::zones::revalidate_zone(&mut world, PLAYER, true);
    drain(&mut out);

    let inside = walk_to(&mut world, &mut out, 0);
    assert_eq!(etc_status_mask(&inside), None);
    assert!(
        inside
            .iter()
            .any(|p| compass_code(p) == Some(server_packets::compass_zone::ALTERED))
    );
}
