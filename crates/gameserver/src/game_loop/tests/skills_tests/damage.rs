use super::*;
use commons::number::ToNumber;

fn deep_pool(world: &mut World, oid: i32) {
    set_hp_pool(world, oid, 1_000_000.0, 1_000_000);
}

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
        assert_eq!(i32_at(die, 5), 1, "to-village flag");
    }
}

#[test]
fn cast_nuke_damages_siege_door() {
    use data::door_data::DoorOpenMethod;
    use model::door::Door;
    use model::siege::Siege;
    let (mut world, ..) = cast_test_world();
    insert_siege_zone(&mut world, 3, 0, 1000, -1000, 1000);
    let mut siege = Siege::new(3);
    siege.in_progress = true;
    world.sieges.insert(3, siege);
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(24_190_001, DoorOpenMethod::None),
    );
    world.comp_mut::<Door>(door).current_hp = 100_000;
    let mut rx = ingame_caster(&mut world, 1, 3001, 150, 0);

    handle_action(&mut world, 1, &action_body(door, 0));
    drain(&mut rx);
    assert_cast_starts(&mut world, 1177, true, "the door is a valid enemy target");
    advance_ticks(&mut world, 45);

    assert!(
        world.comp::<Door>(door).current_hp < 100_000,
        "the nuke damaged the gate"
    );
    let pkts = drain(&mut rx);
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

#[test]
fn moving_mob_death_broadcasts_stop_move() {
    use crate::game_loop::npc;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 9;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 40, 0, 0);
    set_walking(&mut world, npc_oid, 40, 400, 100);
    drain(&mut a_rx);

    npc::death::npc_do_die(&mut world, npc_oid, 3001);

    let packets = drain(&mut a_rx);
    let stop_idx = packets
        .iter()
        .position(|p| is_for(p, server_packets::opcodes::STOP_MOVE, npc_oid))
        .expect("StopMove broadcast for the dying mob");
    let stop = &packets[stop_idx];
    assert_eq!(
        i32s(&stop[5..13]),
        [40, 0],
        "StopMove at the death spot, not the move destination (400, 0)"
    );
    let die_idx = packets
        .iter()
        .position(|p| is_for(p, server_packets::opcodes::DIE, npc_oid))
        .expect("Die broadcast");
    assert!(stop_idx < die_idx, "StopMove is sent before Die");
}

#[test]
fn nuke_kills_monster_and_rewards() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 11;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 100, 0, 0);

    world.player_mut(3001).exp = 4000;
    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    drain(&mut a_rx);

    let exp_before = world.player(3001).exp;
    assert_cast_starts(&mut world, 1177, false, "cast accepted without force-use");
    // Roll order at cast finish: magic crit d1000, magic success d100, then the
    // drop roll at death.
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

#[test]
fn a_nuke_is_resisted_only_by_a_far_higher_level_monster() {
    for (level, npc_id, resisted) in [(60, 40099, true), (5, 40098, false)] {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        zero_random_damage(&mut world, 3001);
        world.player_mut(3001).exp = 4000;

        let npc_oid = NPC_OID + 31;
        add_test_npc(&mut world, npc_oid, npc_id, "Monster", level, 100, 0, 0);
        let hp_before = nvit(&world, npc_oid).cur_hp;
        let unresisted = formulas::magic::calc_magic_dam(
            pcs(&world, 3001).m_atk,
            pcs(&world, npc_oid).m_def,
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
        // The success roll of 0 lands against 97 %; at the far level gap both
        // success rolls fail on any value.
        world.force_rolls([999, 0]);
        advance_world(&mut world, 45);

        let v = nvit(&world, npc_oid);
        assert_eq!(v.dead, !resisted, "level {level}: killed");
        if resisted {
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

fn caster_and_deep_mob() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, a_rx) = with_caster(combat_test_world().0, 3001);
    let npc_oid = NPC_OID + 16;
    add_test_npc(&mut world, npc_oid, 40001, "Monster", 5, 40, 0, 0);
    deep_pool(&mut world, npc_oid);
    (world, a_rx, npc_oid)
}

fn blow_damage(world: &mut World, npc_oid: i32, blow: &Skill) -> f64 {
    let before = hp_of(world, npc_oid);
    world.force_rolls([0, 999_999]);
    effects::apply_skill_effects(world, 3001, npc_oid, blow);
    let after = hp_of(world, npc_oid);
    world.vitals_mut(npc_oid).cur_hp = before;
    before - after
}

#[test]
fn dagger_blows_deal_damage_and_backstab_requires_flank() {
    use model::components::stats::CombatStats;

    let (mut world, mut a_rx, npc_oid) = caster_and_deep_mob();
    {
        let c = world.comp_mut::<CombatStats>(3001);
        c.crit_hit = 1000.0;
        c.random_dmg = 0;
    }
    drain(&mut a_rx);

    let mortal = skill_by_id(&world, 16, 1).expect("Mortal Blow");
    assert!(
        blow_damage(&mut world, npc_oid, &mortal) > 0.0,
        "FatalBlow dealt damage (was a no-op before)"
    );

    world.clear_forced_rolls();
    world
        .objects
        .remove_component::<model::components::space::Movement>(&npc_oid);
    world.position_mut(npc_oid).heading = 0;
    let backstab = skill_by_id(&world, 30, 1).expect("Backstab");
    assert!(
        blow_damage(&mut world, npc_oid, &backstab) > 0.0,
        "Backstab from the flank landed"
    );

    world.position_mut(npc_oid).heading = 0x8000;
    assert_eq!(
        blow_damage(&mut world, npc_oid, &backstab),
        0.0,
        "front Backstab dealt no damage"
    );
}

#[test]
fn vampiric_touch_deals_damage_and_heals_caster() {
    let (mut world, mut a_rx, npc_oid) = caster_and_deep_mob();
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

fn player_knowing(oid: i32, skill_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let mut rx = ingame_player_access(&mut world, 1, oid, 0);
    drain(&mut rx);
    world.comp_mut::<SkillBook>(oid).0.insert(skill_id, 1);
    (world, rx)
}

fn lethal_striker(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = player_knowing(oid, 344);
    arm(&mut world, oid, 11);
    world.vitals_mut(oid).cur_mp = 200.0;
    (world, rx)
}

fn lethal_striker_and_victim(
    oid: i32,
    victim: i32,
) -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, mut a_rx) = lethal_striker(oid);
    let mut b_rx = ingame_player_access(&mut world, 2, victim, 0);
    world.position_mut(victim).x = 30;
    drain(&mut a_rx);
    drain(&mut b_rx);
    (world, [a_rx, b_rx])
}

#[test]
fn heal_percent_restores_a_share_of_max_hp() {
    let (mut world, mut rx) = player_knowing(5301, 181);

    let max_hp = f64::from(pvit(&world, 5301).max_hp);
    let low = max_hp * 0.05;
    world.vitals_mut(5301).cur_hp = low;

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(181, false));
    advance_world(&mut world, 40);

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

/// Forced rolls of 0 cover all of them: the blow's land and crit rolls and any
/// AI tick draw from the same queue ahead of the half-kill roll.
#[test]
fn lethal_half_kill_sets_player_cp_to_1() {
    let (mut world, [mut a_rx, mut b_rx]) = lethal_striker_and_victim(5601, 5602);
    {
        let pv = world.comp_mut::<PlayerVitals>(5602);
        pv.max_cp = 50;
        pv.cur_cp = 50.0;
    }

    handle_action(&mut world, 1, &action_body(5602, 0));
    drain(&mut a_rx);
    world.force_rolls(std::iter::repeat_n(0, 30));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(344, true));
    advance_world(&mut world, 30);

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

#[test]
fn a_lethal_cast_counters_twice_because_java_rolls_it_from_both_sites() {
    let (mut world, [mut a_rx, mut b_rx]) = lethal_striker_and_victim(5621, 5622);
    {
        let v = world.vitals_mut(5622);
        v.max_hp = 100_000;
        v.cur_hp = 100_000.0;
    }
    if let Some(cs) = world.objects.get_component_mut::<CombatStats>(&5622) {
        cs.p_atk = 500.0;
    }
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

#[test]
fn lethal_spares_a_raid_boss() {
    let (mut world, mut a_rx) = lethal_striker(5611);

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
    advance_world(&mut world, 30);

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

#[test]
fn magic_damage_varies_with_the_casters_random_spread() {
    const HP: i32 = 100_000;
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
    skill.magic_level = 1;
    skill.effects = vec![SkillEffect::MagicalDamage {
        power: 10.0,
        debuff_modifier: 1.0,
        races: Vec::new(),
        race_modifier: 1.0,
    }];
    // Rolls: magic crit, the first success check (99 loses), the second (0
    // wins, so the hit is halved, not resisted).
    world.force_rolls([999, 99, 0]);
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);
    let out = drain(&mut a_rx);
    assert!(has_sm(&out, server_packets::sm_ids::YOUR_ATTACK_HAS_FAILED));
    assert!(!has_sm(
        &out,
        DAMAGE_IS_DECREASED_BECAUSE_C1_RESISTED_C2_S_MAGIC::ID.to_i16()
    ));
}
