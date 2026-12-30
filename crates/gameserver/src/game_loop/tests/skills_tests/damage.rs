//! Direct damage: nukes, blows, lethal, vampiric and the heal/skill-power
//! terms that scale them, plus the force charges an energy attack spends.

use super::*;

/// Give `oid` a million HP, so that no hit under test meets the clamp.
fn deep_pool(world: &mut World, oid: i32) {
    let v = world.vitals_mut(oid);
    v.max_hp = 1_000_000;
    v.cur_hp = 1_000_000.0;
}

/// A lethal nuke kills (G9): HP hits 0, the victim is dead, and `Die` with
/// the to-village flag reaches both sides.
#[test]
fn nuke_kills_at_zero_hp() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let mut b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    world.comp_mut::<PlayerVitals>(3002).cur_cp = 0.0;
    world.vitals_mut(3002).cur_hp = 5.0;
    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    advance_ticks(&mut world, 45);
    let b = pvit(&world, 3002);
    assert_eq!(b.cur_hp, 0.0);
    assert!(b.dead);
    let a_packets = drain(&mut a_rx);
    let b_packets = drain(&mut b_rx);
    for packets in [&a_packets, &b_packets] {
        let die = packets
            .iter()
            .find(|p| is_for(p, server_packets::opcodes::DIE, 3002))
            .expect("Die packet for B");
        assert_eq!(
            i32::from_le_bytes(die[5..9].try_into().unwrap()),
            1,
            "to-village flag"
        );
    }
}

/// An offensive skill lands on a siege gate: `resolve_cast_target` accepts the
/// door (siege-attackable), the LOS check is skipped for a door target (Java
/// `canSeeTarget` short-circuit), the pipeline resolves the door's position,
/// and the magic damage routes to the gate's HP instead of the creature path.
#[test]
fn cast_nuke_damages_siege_door() {
    use data::door_data::DoorOpenMethod;
    use model::door::Door;
    use model::siege::Siege;
    let (mut world, ..) = cast_test_world();
    insert_siege_zone(&mut world, 3, 0, 1000, -1000, 1000); // covers the gate at (100, 0)
    let mut siege = Siege::new(3);
    siege.in_progress = true;
    world.sieges.insert(3, siege);
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24190001, DoorOpenMethod::None),
    );
    world.comp_mut::<Door>(door).current_hp = 100_000;
    let mut rx = ingame_caster(&mut world, 1, 3001, 150, 0); // within Wind Strike's 600 cast range

    // Ctrl-cast Wind Strike (1177, EnemyOnly) at the gate.
    handle_action(&mut world, 1, &action_body(door, 0));
    drain(&mut rx);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
    assert!(
        world.objects.has_component::<Casting>(&3001),
        "the door is a valid enemy target"
    );
    advance_ticks(&mut world, 45); // launch (35) + finish (5) with margin

    assert!(
        world.comp::<Door>(door).current_hp < 100_000,
        "the nuke damaged the gate"
    );
    let pkts = drain(&mut rx);
    // `Door.broadcastStatusUpdate`: the door's own status packet, no plain
    // `StatusUpdate`.
    assert!(
        pkts.iter()
            .any(|p| is_for(p, server_packets::opcodes::DOOR_STATUS_UPDATE, door)),
        "the gate's HP bar is refreshed for onlookers",
    );
    assert!(
        !pkts
            .iter()
            .any(|p| is_for(p, server_packets::opcodes::STATUS_UPDATE, door))
    );
}

/// A mob that dies **mid-chase** must broadcast `StopMove` (Java `doDie` →
/// `stopMove(null)`) so the client freezes the corpse at the death spot instead
/// of sliding it toward its last move destination — the lingering selection/
/// target decal "where the mob died". The `StopMove` carries the mob's current
/// position and comes before the `Die` broadcast.
#[test]
fn moving_mob_death_broadcasts_stop_move() {
    use crate::game_loop::npc;
    use model::components::space::Movement;
    use model::movement::MoveData;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 40, 0, 0);
    // Give it an in-flight chase move (client is interpolating it toward 400,0).
    world.objects.add_components(
        &npc_oid,
        Movement(MoveData {
            start_x: 40,
            start_y: 0,
            start_z: 0,
            dest_x: 400,
            dest_y: 0,
            dest_z: 0,
            start_tick: world.tick,
            total_ticks: 100,
            speed: 0.0,
            geo_path: None,
            progress: None,
            last_broadcast_tick: None,
        }),
    );
    drain(&mut a_rx);

    npc::death::npc_do_die(&mut world, npc_oid, 3001);

    let packets = drain(&mut a_rx);
    let stop_idx = packets
        .iter()
        .position(|p| is_for(p, server_packets::opcodes::STOP_MOVE, npc_oid))
        .expect("StopMove broadcast for the dying mob");
    // Frozen at the death spot (40,0), not the move destination (400,0).
    let stop = &packets[stop_idx];
    assert_eq!(
        i32::from_le_bytes(stop[5..9].try_into().unwrap()),
        40,
        "StopMove at death x"
    );
    assert_eq!(
        i32::from_le_bytes(stop[9..13].try_into().unwrap()),
        0,
        "StopMove at death y"
    );
    // Ordering: StopMove precedes Die (Java doDie order).
    let die_idx = packets
        .iter()
        .position(|p| is_for(p, server_packets::opcodes::DIE, npc_oid))
        .expect("Die broadcast");
    assert!(stop_idx < die_idx, "StopMove is sent before Die");
}

/// Nuking a monster with a skill wakes its AI exactly like a melee hit and
/// kills through the same death path (the "kill a monster with a skill"
/// half of the G9 gate).
#[test]
fn nuke_kills_monster_and_rewards() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 11;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 100, 0, 0);

    world.player_mut(3001).exp = 4000; // level 5 on the test table
    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    drain(&mut a_rx);

    // Monsters are valid Enemy targets without ctrl.
    let exp_before = world.player(3001).exp;
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(
        world.objects.has_component::<Casting>(&3001),
        "cast accepted without force-use"
    );
    // Roll order at cast finish: magic crit (d1000, 999_999 → no crit), the
    // `MagicFailures` success roll (d100, 0 → lands at full damage against a
    // level-5 mob), then the drop roll at death (999_999 → fails, so no loot
    // noise in this test).
    world.force_rolls([999_999, 0, 999_999]);
    advance_world(&mut world, 45);

    assert!(nvit(&world, npc_oid).dead, "the nuke killed it");
    assert!(
        world.player(3001).exp > exp_before,
        "XP rewarded through the same death path"
    );
    let packets = drain(&mut a_rx);
    assert!(packets.iter().any(|p| p[0] == server_packets::opcodes::DIE));
}

/// A nuke against a far-higher-level monster is resisted down to 1 damage:
/// `Formulas.calcMagicDam`'s `ALT_GAME_MAGICFAILURES` branch. `calcMagicSuccess`
/// scales the failure term by `1.3^(targetLevel - skillMagicLevel)`, so at a
/// ~55-level gap the rate is far below 0 and *both* rolls fail whatever they
/// land on, floating the damage to 1. Until this was wired up, a level-5
/// character's Wind Strike killed a level-60 mob at full damage.
///
/// At a 4-level gap the rate is 97 %, so the same nuke does its full MDAM
/// figure (pinned by `magic_dam_matches_java_formula`) and kills.
#[test]
fn a_nuke_is_resisted_only_by_a_far_higher_level_monster() {
    for (level, npc_id, resisted) in [(60, 40099, true), (5, 40098, false)] {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        zero_random_damage(&mut world, 3001);
        world.player_mut(3001).exp = 4000; // level 5

        let npc_oid = NPC_OID + 31;
        add_test_npc(&mut world, npc_oid, npc_id, "Monster", level, 100, 0, 0);
        let hp_before = nvit(&world, npc_oid).cur_hp;
        let unresisted = formulas::magic::calc_magic_dam(
            pcs(&world, 3001).m_atk,
            pcs(&world, npc_oid).m_def, // `pcs` reads any object's CombatStats
            12.0,
            false,
            2.0,
            1.0,
            formulas::magic::MagicFailure::None,
            1.0,
        );
        if !resisted {
            assert!(
                unresisted > hp_before,
                "sanity: an unresisted nuke overkills the mob ({unresisted})"
            );
        }

        handle_action(&mut world, 1, &action_body(npc_oid, 0));
        drain(&mut a_rx);
        handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
        // Crit misses (it would double the floored damage to 2). The success
        // roll of 0 lands against 97 %; at the far gap both success rolls fail
        // on any value.
        world.force_rolls([999, 0]);
        advance_world(&mut world, 45);

        let v = nvit(&world, npc_oid);
        assert_eq!(v.dead, !resisted, "level {level}: killed");
        if resisted {
            // The next regen tick is at 60, past the cast, so nothing heals
            // the 1 back.
            let dealt = hp_before - v.cur_hp;
            assert!(
                (dealt - 1.0).abs() < 1e-9,
                "a resisted nuke deals exactly 1 damage, dealt {dealt}"
            );
        }
        assert_eq!(
            has_sm(
                &drain(&mut a_rx),
                server_packets::sm_ids::C1_HAS_RESISTED_YOUR_S2
            ),
            resisted,
            "level {level}: the caster is told when the target resisted"
        );
    }
}

/// Dagger blows deal damage (Mortal Blow, a FatalBlow), and Backstab only
/// lands from a flank: behind the mob it hits, from the front it silently fails.
#[test]
fn dagger_blows_deal_damage_and_backstab_requires_flank() {
    use model::components::stats::CombatStats;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0); // caster at (0,0)
    let npc_oid = NPC_OID + 16;
    // NPC at (40,0). Heading 0 (faces +x, east) → caster to its west is BEHIND.
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 40, 0, 0);
    deep_pool(&mut world, npc_oid);
    // Deterministic land roll: crit rate > 0 so the blow can land, no random spread.
    {
        let c = world.comp_mut::<CombatStats>(3001);
        c.crit_hit = 1000.0;
        c.random_dmg = 0;
    }
    drain(&mut a_rx);

    // Mortal Blow (FatalBlow) — lands from behind, deals damage.
    let mortal = world
        .data
        .skill_data
        .get(16, 1)
        .expect("Mortal Blow")
        .clone();
    let hp0 = nvit(&world, npc_oid).cur_hp;
    world.force_rolls([0, 999_999]); // success lands; crit-double fails (a blow rolls no magic crit)
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &mortal);
    assert!(
        nvit(&world, npc_oid).cur_hp < hp0,
        "FatalBlow dealt damage (was a no-op before)"
    );
    world.vitals_mut(npc_oid).cur_hp = hp0;

    // Backstab from behind — lands. The first blow woke the mob, whose think
    // in the blow turned it on the caster; put its back to them again.
    world.clear_forced_rolls();
    world
        .objects
        .remove_component::<model::components::space::Movement>(&npc_oid);
    world.position_mut(npc_oid).heading = 0;
    let backstab = world.data.skill_data.get(30, 1).expect("Backstab").clone();
    world.force_rolls([0, 999_999]);
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &backstab);
    assert!(
        nvit(&world, npc_oid).cur_hp < hp0,
        "Backstab from the flank landed"
    );
    world.vitals_mut(npc_oid).cur_hp = hp0;

    // Turn the mob to face the caster (heading 0x8000 = west) → caster is now in
    // front → Backstab silently fails, dealing no damage.
    world.position_mut(npc_oid).heading = 0x8000;
    world.force_rolls([0, 999_999]);
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &backstab);
    assert_eq!(
        nvit(&world, npc_oid).cur_hp,
        hp0,
        "front Backstab dealt no damage"
    );
}

/// Vampiric Touch (1147, HpDrain) deals magic damage to the mob and heals the
/// caster by 40% of the HP drained — the regression guard for the whole
/// `HpDrain` family, which used to cast but deal (and drain) nothing.
#[test]
fn vampiric_touch_deals_damage_and_heals_caster() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 15;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 40, 0, 0);
    deep_pool(&mut world, npc_oid);
    // Wound the caster (with ample headroom) so the lifesteal isn't
    // overheal-clamped away.
    {
        let v = world.vitals_mut(3001);
        v.max_hp = 100_000;
        v.cur_hp = 1.0;
    }
    let npc_hp_before = nvit(&world, npc_oid).cur_hp;
    let caster_hp_before = world.vitals(3001).cur_hp;
    drain(&mut a_rx);

    let skill = world
        .data
        .skill_data
        .get(1147, 1)
        .expect("Vampiric Touch")
        .clone();
    // magic-crit roll fails, then the `MagicFailures` success roll lands (0).
    world.force_rolls([999_999, 0]);
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);

    let dmg = npc_hp_before - nvit(&world, npc_oid).cur_hp;
    assert!(
        dmg > 0.0,
        "Vampiric Touch dealt damage (was a silent no-op before)"
    );
    let healed = world.vitals(3001).cur_hp - caster_hp_before;
    assert!(
        (healed - 0.40 * dmg).abs() < 1.0,
        "caster healed {healed}, expected 40% of {dmg}"
    );
}

/// G19 `HealPercent` effect: "Revival" (181, real dist data — a self-target,
/// 100%-power heal) restores HP on cast. Before this slice every
/// `HealPercent` skill — including the priest staples Miracle, Benediction,
/// Restore Life, Touch of Life — parsed to an empty effect list, so the cast
/// landed but healed nothing. Self-cast rather than on another player only
/// because that's what this particular skill is — see
/// `enemy_not_targets_a_friendly_player_but_refuses_a_hostile_one` for
/// Restore Life healing someone else (its `targetType ENEMY_NOT`).
#[test]
fn heal_percent_restores_a_share_of_max_hp() {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();

    let mut rx = ingame_player_access(&mut world, 1, 5301, 0);
    drain(&mut rx);
    world.comp_mut::<SkillBook>(5301).0.insert(181, 1);

    let max_hp = pvit(&world, 5301).max_hp as f64;
    // Revival's own `<condition name="RemainHpPer">` is `LESS 10` on the
    // caster — it is the emergency self-heal, and Java refuses it above 10 %.
    // The fixture used to sit at 20 % and cast anyway, because no condition
    // was enforced (G34 S1).
    let low = max_hp * 0.05;
    world.vitals_mut(5301).cur_hp = low;

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(181, false));
    advance_world(&mut world, 40); // hitTime 1500 ms, well inside 40 × 100 ms ticks

    assert!(
        (pvit(&world, 5301).cur_hp - max_hp).abs() < 1e-6,
        "Revival (power 100) fully restores HP: {} (max {})",
        pvit(&world, 5301).cur_hp,
        max_hp
    );
    let packets = drain(&mut rx);
    assert!(
        has_system_message(&packets, server_packets::sm_ids::S1_HP_HAS_BEEN_RESTORED),
        "self-cast heal SystemMessage sent"
    );
}

/// G19 `Lethal` effect: Lethal Blow (344, real dist data — pairs `FatalBlow`
/// with `fullLethal` 0 / `halfLethal` 15) sets the target's CP to 1 on a
/// landed half-kill — previously dropped, so Backstab/Lethal Blow/Deadly
/// Blow/Critical Blow/Lethal Shot dealt their (already-ported) damage but
/// never rolled the bonus kill chance. Force-targets a second player (`ctrl`)
/// so the assertion (CP → 1) is decoupled from FatalBlow's own HP damage,
/// which lands first in the same effect list. Every `world.roll` is flooded
/// with `0` — not just the half-kill roll, since `FatalBlow`'s own land/crit
/// rolls (and the spawned NPC's periodic AI think tick, present in other
/// tests in this file) also draw from the same queue ahead of it.
#[test]
fn lethal_half_kill_sets_player_cp_to_1() {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();

    let mut a_rx = ingame_player_access(&mut world, 1, 5601, 0);
    let mut b_rx = ingame_player_access(&mut world, 2, 5602, 0);
    drain(&mut a_rx);
    drain(&mut b_rx);
    world.position_mut(5602).x = 30;
    world.comp_mut::<SkillBook>(5601).0.insert(344, 1);
    // `EquipWeapon` DAGGER/DUALDAGGER — Bone Dagger satisfies it.
    arm(&mut world, 5601, 11);
    world.vitals_mut(5601).cur_mp = 200.0;
    // A level-1 default has a tiny naked CP pool (possibly already ≤ 1) —
    // give the target real headroom so "drained to 1" is an observable drop.
    {
        let pv = world.comp_mut::<PlayerVitals>(5602);
        pv.max_cp = 50;
        pv.cur_cp = 50.0;
    }

    handle_action(&mut world, 1, &action_body(5602, 0));
    drain(&mut a_rx);
    world.force_rolls(std::iter::repeat_n(0, 30));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(344, true)); // ctrl: force a clean player target
    advance_world(&mut world, 30); // hitTime 1080 ms

    assert_eq!(
        world.comp::<PlayerVitals>(5602).cur_cp,
        1.0,
        "half-kill drains CP to 1"
    );
    let b_packets = drain(&mut b_rx);
    assert!(
        has_system_message(&b_packets, server_packets::sm_ids::HALF_KILL)
            && has_system_message(&b_packets, server_packets::sm_ids::YOUR_CP_WAS_DRAINED_BECAUSE_YOU_WERE_HIT_WITH_A_HALF_KILL_SKILL),
        "target sees both Half-Kill SystemMessages"
    );
}

/// `Lethal.instant`'s closing `calcCounterAttack` — "No matter if lethal
/// succeeded or not, its reflected", in Java's own words.
///
/// Java has exactly two `calcCounterAttack` call sites: `reduceCurrentHp`
/// (once per damaging skill) and `Lethal.instant`. Every lethal carrier on
/// this dist pairs Lethal with a damage effect, so both fire and the victim
/// counters **twice** for one cast. That double is the observable, and it is
/// Java's behaviour, not a duplicate to suppress — before this, only one
/// counter fired.
#[test]
fn a_lethal_cast_counters_twice_because_java_rolls_it_from_both_sites() {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();

    let mut a_rx = ingame_player_access(&mut world, 1, 5621, 0);
    let mut b_rx = ingame_player_access(&mut world, 2, 5622, 0);
    drain(&mut a_rx);
    drain(&mut b_rx);
    world.position_mut(5622).x = 30;
    world.comp_mut::<SkillBook>(5621).0.insert(344, 1);
    arm(&mut world, 5621, 11);
    world.vitals_mut(5621).cur_mp = 200.0;
    // Survive the blow: the counter bails on a dead target, so a one-shot
    // victim would silently lose the second roll and look like a missing
    // call site.
    {
        let v = world.vitals_mut(5622);
        v.max_hp = 100_000;
        v.cur_hp = 100_000.0;
    }
    // The counter needs a real p_atk behind it or the damage rounds to 0 and
    // the whole thing bails before sending anything.
    if let Some(cs) = world.objects.get_component_mut::<CombatStats>(&5622) {
        cs.p_atk = 500.0;
    }
    // `VENGEANCE_SKILL_PHYSICAL_DAMAGE` at 100 — the counter always rolls.
    set_add_modifier(&mut world, 5622, Stat::VengeanceSkillPhysicalDamage, 100.0);

    handle_action(&mut world, 1, &action_body(5622, 0));
    drain(&mut a_rx);
    drain(&mut b_rx);
    world.force_rolls(std::iter::repeat_n(0, 40));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(344, true));
    advance_world(&mut world, 30);

    let counters = drain(&mut b_rx)
        .iter()
        .filter(|p| {
            has_system_message(
                std::slice::from_ref(*p),
                server_packets::sm_ids::YOU_COUNTERED_C1_S_ATTACK,
            )
        })
        .count();
    assert_eq!(
        counters, 2,
        "one counter from the damage effect and one from Lethal — Java's two \
         call sites; a single counter means the Lethal one is missing"
    );
}

/// The other half of `Lethal`: raid bosses are immune (`isLethalable()`),
/// mirroring the same raid-immunity check `Mute`'s cast-interrupt already
/// has. A real dist raid boss (3404 "Tracker Captain Sharuk", level 23 — well
/// under Lethal Blow's magicLevel 76, so the separate level gate doesn't
/// interfere) takes `FatalBlow`'s damage but keeps its Force/CP-equivalent
/// untouched: HP drops from the blow, but never gets forced to 1 or halved
/// again on top of that by a landed Lethal.
#[test]
fn lethal_spares_a_raid_boss() {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();

    let mut a_rx = ingame_player_access(&mut world, 1, 5611, 0);
    drain(&mut a_rx);
    world.comp_mut::<SkillBook>(5611).0.insert(344, 1);
    // `EquipWeapon` DAGGER/DUALDAGGER — Bone Dagger satisfies it.
    arm(&mut world, 5611, 11);
    world.vitals_mut(5611).cur_mp = 200.0;

    let npc_oid = NPC_OID + 10;
    add_test_npc(&mut world, npc_oid, 3404, "Monster", 5, 30, 0, 0);
    deep_pool(&mut world, npc_oid);
    assert!(
        world.data.npc_data.get(3404).unwrap().is_raid(),
        "sanity: 3404 really is a RaidBoss template"
    );
    let hp_before = pvit(&world, npc_oid).cur_hp;

    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    drain(&mut a_rx);
    world.force_rolls(std::iter::repeat_n(0, 30));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(344, false));
    advance_world(&mut world, 30); // hitTime 1080 ms

    let hp_after = pvit(&world, npc_oid).cur_hp;
    assert!(
        hp_after < hp_before,
        "sanity: FatalBlow's own damage still landed"
    );
    assert!(
        hp_after > hp_before * 0.4,
        "a landed Lethal half-kill would have halved *whatever HP FatalBlow left* on top \
         of the blow's own damage — well below 50% of the pre-cast HP; immunity keeps it \
         from ever compounding like that: {hp_before} -> {hp_after}"
    );
}

/// G34 S4 sub-slice 2: `PHYSICAL_SKILL_POWER` / `MAGICAL_SKILL_POWER`, the
/// last multiplier a skill's damage passes through. Focus Skill Mastery (334)
/// is the learnable physical source; the magical one is item-only here.
///
/// Java applies the physical stat from each `PhysicalAttack`-family *effect
/// handler* but the magical one from **inside `calcMagicDam`**, so every
/// caller of that function gets it, HpDrain included, even though HpDrain's own
/// handler never mentions the stat. Both damage paths are asserted for that
/// reason.
///
/// **`SKILL_POWER_ADD` is added to a skill's power before the formula runs.**
/// A nuke's damage is proportional to its power, so adding the skill's own
/// power doubles it exactly; a physical skill's is `k·(pAtk·levelMod + power)`,
/// so each equal step of the add raises it by the same amount.
///
/// One world, because loading the dist for every measurement made this the
/// slowest test of the suite; the mob's HP is refilled before each.
#[test]
fn the_skill_power_stats_scale_a_skills_damage() {
    const POWER_STRIKE: i32 = 3;
    const WIND_STRIKE: i32 = 1177;
    const CASTER: i32 = 6401;
    let npc = NPC_OID + 7801;

    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let _rx = ingame_player_access(&mut world, 1, CASTER, 0);
    add_test_npc(&mut world, npc, 20001, "Monster", 20, 0, 0, 0);

    let measure = |world: &mut World, skill_id: i32| -> f64 {
        deep_pool(world, npc);
        let skill = skill_by_id(world, skill_id, 1).expect("skill");
        world.clear_forced_rolls();
        world.force_rolls([50; 12]);
        effects::apply_skill_effects(world, CASTER, npc, &skill);
        1_000_000.0 - hp_of(world, npc)
    };

    let mut plain = [0.0; 2];
    for (i, (skill, stat)) in [
        (POWER_STRIKE, Stat::PhysicalSkillPower),
        (WIND_STRIKE, Stat::MagicalSkillPower),
    ]
    .into_iter()
    .enumerate()
    {
        plain[i] = measure(&mut world, skill);
        assert!(plain[i] > 0.0, "skill {skill} deals damage: {}", plain[i]);
        set_mul_modifier(&mut world, CASTER, stat, 2.0);
        let boosted = measure(&mut world, skill);
        set_mul_modifier(&mut world, CASTER, stat, 1.0);
        assert!(
            (boosted - plain[i] * 2.0).abs() < 1.0,
            "{stat:?} x2 doubles it ({} → {boosted})",
            plain[i]
        );
    }

    let wind_power = skill_by_id(&world, WIND_STRIKE, 1)
        .expect("Wind Strike")
        .effects
        .iter()
        .find_map(|e| match e {
            model::skill::effects::SkillEffect::MagicalDamage { power, .. } => Some(*power),
            _ => None,
        })
        .expect("MagicalDamage");
    let added = |world: &mut World, skill: i32, add: f64| {
        set_add_modifier(world, CASTER, Stat::SkillPowerAdd, add);
        measure(world, skill)
    };
    let nuke = added(&mut world, WIND_STRIKE, wind_power);
    assert!(
        (nuke - plain[1] * 2.0).abs() < 1.0,
        "SKILL_POWER_ADD = power doubles a nuke ({} → {nuke})",
        plain[1]
    );
    let d0 = plain[0];
    let d1 = added(&mut world, POWER_STRIKE, 100.0);
    let d2 = added(&mut world, POWER_STRIKE, 200.0);
    assert!(d1 > d0 + 1.0, "the add raises the skill ({d0} → {d1})");
    assert!(
        ((d2 - d1) - (d1 - d0)).abs() < 1.0,
        "and linearly in power ({d0}, {d1}, {d2})"
    );
}

/// **A nuke carries the caster's random-damage spread**, exactly as a swing
/// does: `calcMagicDam`'s tail multiplies by
/// `attacker.getRandomDamageMultiplier()`, `1 + Rnd.get(-r, r) / 100`. The
/// same cast with the lowest, the middle and the highest roll.
#[test]
fn magic_damage_varies_with_the_casters_random_spread() {
    const HP: i32 = 100_000;
    // The damage of one Wind Strike whose spread roll is `pick(r)`, and `r`.
    let nuke = |pick: fn(i32) -> i32| -> (f64, i32) {
        let (mut world, ..) = cast_test_world();
        let _a = ingame_caster(&mut world, 1, 3001, 0, 0);
        let _b = ingame_caster(&mut world, 2, 3002, 100, 0);
        let v = world.vitals_mut(3002);
        v.max_hp = HP;
        v.cur_hp = f64::from(HP);
        let r = pcs(&world, 3001).random_dmg;
        handle_action(&mut world, 1, &action_body(3002, 0));
        handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, true));
        // Launch at 35 ticks, finish at 40. The finish rolls the magic crit
        // (d1000), `MagicFailures` (d100), then the spread.
        advance_ticks(&mut world, 39);
        let before = hp_of(&world, 3002) + pcp(&world, 3002).cur_cp;
        world.clear_forced_rolls();
        world.force_rolls([999, 0, pick(r)]);
        advance_ticks(&mut world, 1);
        let after = hp_of(&world, 3002) + pcp(&world, 3002).cur_cp;
        (before - after, r)
    };

    let (low, r) = nuke(|_| 0);
    let (middle, _) = nuke(|r| r);
    let (high, _) = nuke(|r| 2 * r);
    assert!(r > 0, "the template has a spread");
    assert!(middle > 1.0, "the nuke lands: {middle}");
    let spread = f64::from(r) / 100.0;
    assert!(
        (low - middle * (1.0 - spread)).abs() < 1e-6,
        "the low end: {low} of {middle}"
    );
    assert!(
        (high - middle * (1.0 + spread)).abs() < 1e-6,
        "the high end: {high} of {middle}"
    );
}

/// `calcMagicDam`'s half-damage failure (the first `calcMagicSuccess` lost,
/// the second won) tells a player caster `YOUR_ATTACK_HAS_FAILED`. The port
/// sent 2280, which is `calcManaDam`'s line.
#[test]
fn a_half_failed_nuke_says_the_attack_failed() {
    use commons::system_messages::generated::DAMAGE_IS_DECREASED_BECAUSE_C1_RESISTED_C2_S_MAGIC;
    use model::skill::effects::SkillEffect;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);
    let mut skill = world.data.skill_data.get(1160, 1).expect("fixture").clone();
    skill.id = 9903;
    skill.magic_type = 1;
    skill.activate_rate = -1;
    skill.magic_level = 1; // the level-5 mob makes the success rate 97
    skill.effects = vec![SkillEffect::MagicalDamage {
        power: 10.0,
        debuff_modifier: 1.0,
        races: Vec::new(),
        race_modifier: 1.0,
    }];
    // Magic crit (no), the first `calcMagicSuccess` (99: lost), the second
    // (0: won, so the hit is halved rather than resisted).
    world.force_rolls([999, 99, 0]);
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);
    let out = drain(&mut a_rx);
    assert!(has_sm(&out, server_packets::sm_ids::YOUR_ATTACK_HAS_FAILED));
    assert!(!has_sm(
        &out,
        DAMAGE_IS_DECREASED_BECAUSE_C1_RESISTED_C2_S_MAGIC::ID as i16
    ));
}
