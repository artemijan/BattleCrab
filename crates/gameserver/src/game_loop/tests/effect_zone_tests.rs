//! `EffectZone` (G21 slice 5): zones that periodically cast on the players
//! standing in them.

use super::*;

use data::model::components::stats::Vitals;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};
use data::zone_data::{EffectZoneParams, Zone, ZoneKind};

const PLAYER: i32 = 2001;
const CID: u32 = 1;
const BURN_ID: i32 = 8500;
const BUFF_ID: i32 = 8501;

fn zone_skill(id: i32, effects: Vec<SkillEffect>, abnormal: &str) -> Skill {
    Skill {
        without_action: false,
        trait_type: model::skill::traits::TraitType::None,
        item_consume_id: 0,
        item_consume_count: 0,
        id,
        level: 1,
        name: format!("Zone {id}"),
        operate_type: OperateType::Active,
        is_continuous: !abnormal.is_empty(),
        target_type: TargetType::Self_,
        magic_type: 1,
        magic_level: 1,
        effect_point: -100,
        cast_range: -1,
        effect_range: -1,
        hit_time: 0,
        hit_cancel_time: 0.0,
        cool_time: 0,
        reuse_delay: 0,
        reuse_delay_group: -1,
        mp_consume: 0,
        mp_initial_consume: 0,
        hp_consume: 0,
        abnormal_time: if abnormal.is_empty() { 0 } else { 100 },
        abnormal_level: 1,
        abnormal_type: if abnormal.is_empty() {
            "NONE".into()
        } else {
            abnormal.into()
        },
        activate_rate: -1,
        lvl_bonus_rate: 0,
        over_hit: false,
        soul_max_consume_count: 0,
        is_triggered_skill: false,
        charge_consume_count: 0,
        abnormal_visuals: Vec::new(),
        toggle_group_id: 0,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        affect_range: 0,
        affect_limit: (0, 0),
        can_be_dispelled: true,
        is_debuff: !abnormal.is_empty(),
        stay_after_death: false,
        delete_abnormal_on_leave: false,
        effects,
        ..Default::default()
    }
}

fn params(skills: Vec<(i32, i32)>) -> EffectZoneParams {
    EffectZoneParams {
        skills,
        chance: 100,
        initial_delay: 0,
        // 6000 ms is the shortest reuse in the datapack.
        reuse: 6000,
        enabled: true,
        casts_on_players: true,
        remove_effects_on_exit: false,
        show_danger_icon: true,
    }
}

fn insert_effect_zone(world: &mut World, p: EffectZoneParams) {
    world.data.zone_data.insert(Zone {
        id: 0,
        name: "test_effect_zone".into(),
        kind: ZoneKind::Effect,
        territory: test_territory(),
        castle_id: 0,
        clan_hall_id: 0,
        effect: Some(p),
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        sayune_shut: false,
        rules: Default::default(),
        teleport: None,
    });
    refresh_zone_masks(world);
}

fn zone_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    // A flat 50-damage burn, and a stat buff with an abnormal type.
    world.data.skill_data.insert_for_test(zone_skill(
        BURN_ID,
        vec![SkillEffect::MagicalDamage {
            power: 50.0,
            debuff_modifier: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
        }],
        "",
    ));
    world.data.skill_data.insert_for_test(zone_skill(
        BUFF_ID,
        vec![SkillEffect::StatModifier(test_stat_modifier_effect())],
        "MIGHT",
    ));
    (world, db, l)
}

/// Run the effect-zone sweep `n` times at its real period.
fn sweep(world: &mut World, n: u64) {
    for _ in 0..n {
        world.tick += crate::game_loop::space::effect_zones::SWEEP_PERIOD;
        crate::game_loop::space::effect_zones::effect_zone_tick(world);
    }
}

// ---------------------------------------------------------------------------

#[test]
fn a_player_standing_in_a_damage_zone_takes_damage() {
    let (mut world, _db, _l) = zone_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    insert_effect_zone(&mut world, params(vec![(BURN_ID, 1)]));
    let before = hp(&world, PLAYER);

    sweep(&mut world, 20); // 20 s — several 6 s reuses

    assert!(
        hp(&world, PLAYER) < before,
        "the zone should have burned the player ({before} → {})",
        hp(&world, PLAYER)
    );
}

#[test]
fn a_player_outside_the_zone_is_untouched() {
    let (mut world, _db, _l) = zone_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 5000, 5000);
    insert_effect_zone(&mut world, params(vec![(BURN_ID, 1)]));
    let before = hp(&world, PLAYER);

    sweep(&mut world, 20);

    assert_eq!(
        hp(&world, PLAYER),
        before,
        "standing outside the cuboid must be safe"
    );
}

/// `scheduleAtFixedRate(task, reuse)`: the sweep runs every second, the 6 s
/// zone acts on one in six, counted from the sweep that first saw it occupied.
#[test]
fn the_zone_fires_on_its_own_reuse_not_every_sweep() {
    const HEAL_ID: i32 = 8502;
    let (mut world, _db, _l) = zone_world();
    // A heal far below the missing HP: every application shows, no roll can
    // hide one.
    world.data.skill_data.insert_for_test(Skill {
        effect_point: 100,
        ..zone_skill(HEAL_ID, vec![SkillEffect::Heal { power: 10.0 }], "")
    });
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let v = world.objects.get_component_mut::<Vitals>(&PLAYER).unwrap();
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
fn a_disabled_zone_does_nothing() {
    let (mut world, _db, _l) = zone_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let mut p = params(vec![(BURN_ID, 1)]);
    p.enabled = false; // `default_enabled="false"`, e.g. the siege traps
    insert_effect_zone(&mut world, p);
    let before = hp(&world, PLAYER);

    sweep(&mut world, 20);

    assert_eq!(
        hp(&world, PLAYER),
        before,
        "a disabled zone waits for a script to enable it"
    );
}

#[test]
fn an_npc_targeted_zone_casts_on_nobody() {
    // 27 zones on this dist declare `targetClass="Npc"`. Java tracks only NPCs
    // as inside, then the tick requires `isPlayer()` — so they reach no one.
    let (mut world, _db, _l) = zone_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let mut p = params(vec![(BURN_ID, 1)]);
    p.casts_on_players = false;
    insert_effect_zone(&mut world, p);
    let before = hp(&world, PLAYER);

    sweep(&mut world, 20);

    assert_eq!(
        hp(&world, PLAYER),
        before,
        "targetClass=Npc zones are inert for players"
    );
}

#[test]
fn zero_chance_never_fires() {
    let (mut world, _db, _l) = zone_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let mut p = params(vec![(BURN_ID, 1)]);
    p.chance = 0;
    insert_effect_zone(&mut world, p);
    let before = hp(&world, PLAYER);

    sweep(&mut world, 30);

    assert_eq!(hp(&world, PLAYER), before, "chance 0 means never");
}

#[test]
fn a_buff_zone_grants_its_buff_once_not_repeatedly() {
    // The Hot Springs trio: without Java's `getAffectedSkillLevel < level`
    // guard the zone would re-cast every reuse forever.
    let (mut world, _db, _l) = zone_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    insert_effect_zone(&mut world, params(vec![(BUFF_ID, 1)]));

    sweep(&mut world, 30);

    let buffs = world.objects.get_component::<Buffs>(&PLAYER).unwrap();
    let count = buffs.0.iter().filter(|b| b.skill_id == BUFF_ID).count();
    assert_eq!(count, 1, "the zone buff should be held once, not stacked");
}

#[test]
fn a_dead_player_is_skipped() {
    let (mut world, _db, _l) = zone_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    insert_effect_zone(&mut world, params(vec![(BURN_ID, 1)]));
    {
        let v = world.objects.get_component_mut::<Vitals>(&PLAYER).unwrap();
        v.cur_hp = 1.0;
        v.dead = true;
    }

    sweep(&mut world, 20);

    assert_eq!(hp(&world, PLAYER), 1.0, "a corpse doesn't keep burning");
}

#[test]
fn multiple_skills_all_land_in_one_tick() {
    let (mut world, _db, _l) = zone_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    // The burn lands first, and nothing lands on the dead
    // (`EffectList.add`): this player only cannot die.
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
    let buffs = world.objects.get_component::<Buffs>(&PLAYER).unwrap();
    assert!(
        buffs.0.iter().any(|b| b.skill_id == BUFF_ID),
        "and the buff skill landed too"
    );
}

/// Move `PLAYER` to `(x, 0)` and revalidate its zones, returning what its
/// client was sent.
fn walk_to(world: &mut World, out: &mut UnboundedReceiver<bytes::Bytes>, x: i32) -> Vec<Vec<u8>> {
    world
        .objects
        .get_component_mut::<data::model::components::space::Position>(&PLAYER)
        .unwrap()
        .x = x;
    crate::game_loop::space::zones::revalidate_zone(world, PLAYER, false);
    drain(out)
}

/// `EffectZone.onEnter/onExit`: the danger-area icon (`EtcStatusUpdate` bit
/// 0x02) lights on entering and clears on leaving, and the compass reads
/// ALTERED (0x08) inside — `Player.revalidateZone` checks the effect zone
/// before anything else.
#[test]
fn an_effect_zone_lights_the_danger_icon_and_the_altered_compass() {
    let (mut world, _db, _l) = zone_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 5000, 0);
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

/// `showDangerIcon="false"`: still an ALTERED zone for the compass, but no
/// danger icon and so no `EtcStatusUpdate`.
#[test]
fn an_effect_zone_without_the_danger_icon_sends_no_etc_status() {
    let (mut world, _db, _l) = zone_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 5000, 0);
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
