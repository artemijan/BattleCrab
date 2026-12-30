//! What an abnormal does to HP, MP and CP: the regeneration and restore
//! ceilings, LimitHp, the heal pools, death link, balance life, elixirs and
//! MP vampiric.

use super::*;

/// `MpVampiricAttack` (Weapon Mastery 250) — the MP twin of the HP drain, and
/// **its config gate is shaped the opposite way**, which is the whole point of
/// this test. HP vampirism asks `skill == null || WORKS_WITH_SKILLS`: melee by
/// default. MP vampirism asks `skill != null || WORKS_WITH_MELEE`: *skills* by
/// default. Both configs are off on this dist, so Weapon Mastery drains MP on
/// skill hits and nothing at all on a melee swing.
#[test]
fn mp_vampiric_drains_on_skills_not_melee() {
    use data::model::stats::Stat;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 20, 100, 0, 0);

    // 10 % of damage, and a `sum` chosen to make the chance exactly 1.0 so the
    // test is about the *gate*, not the roll: the finalizer is
    // `min(1, sum / (percent × 100) / 100)`, so `sum = 0.1 × 100 × 100 = 1000`.
    // (Weapon Mastery's own `amount 10` with Java's default `chance` 100 gives
    // the same 1000.)
    set_add_modifier(&mut world, CASTER, Stat::AbsorbManaDamagePercent, 0.1);
    set_add_modifier(&mut world, CASTER, Stat::MpVampiricSum, 1000.0);
    // Room to drain into, and something to drain from.
    for (oid, mp) in [(CASTER, 0.0), (NPC_OID, 10_000.0)] {
        let v = world.vitals_mut(oid);
        (v.max_mp, v.cur_mp) = (10_000, mp);
    }
    set_hp_pool(&mut world, NPC_OID, 1_000_000.0, 1_000_000);

    // A melee swing (`skill_magic == None`) drains nothing on this dist.
    combat::apply_attack_damage(&mut world, CASTER, NPC_OID, 500.0, false, false, None, 0);
    assert_eq!(
        mp_of(&world, CASTER),
        0.0,
        "MpVampiricAttackWorkWithMelee is False here, so melee drains nothing"
    );

    // A skill hit does. `apply_physical_damage`'s `from_skill` is the same
    // discriminator, so drive it through the skill-damage entry point.
    combat::apply_attack_damage(
        &mut world,
        CASTER,
        NPC_OID,
        500.0,
        false,
        false,
        Some(false),
        0,
    );
    assert!(
        mp_of(&world, CASTER) > 0.0,
        "a skill hit drains 10 % of the damage into MP: {}",
        mp_of(&world, CASTER)
    );
}

/// The same `MAX_RECOVERABLE_HP` ceiling, on the **over-time** side. Java reads
/// it in `HealOverTime.onActionTime` and in `Relax.onActionTime`:
///
/// ```java
/// double hp = effected.getCurrentHp();
/// final double maxhp = effected.getMaxRecoverableHp();
/// if (_power > 0) { if (hp >= maxhp) return false; }
/// …
/// hp = Math.min(hp, maxhp);
/// ```
///
/// The port clamped both to the raw pool, so a regeneration under Noblesse
/// Harmony kept ticking past the cap that its own instant heals respected —
/// the two halves of the same skill disagreeing about the same number.
#[test]
fn a_regeneration_stops_at_the_recoverable_ceiling_too() {
    use data::model::stats::Stat;

    const HOT: i32 = 9394;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    // A plain regeneration: +50 HP a tick for a long while.
    let mut hot = cc_skill(
        HOT,
        SkillEffect::HealOverTime {
            power: 50.0,
            ticks: 1,
        },
        "HP_RECOVER",
    );
    hot.effect_point = 100;
    hot.is_debuff = false;
    hot.abnormal_time = 600;
    world.data.skill_data.insert_for_test(hot.clone());

    assert!(
        effects::apply_continuous_effects(&mut world, CASTER, CASTER, &hot, None),
        "the regeneration buff landed"
    );
    // Both of these go on **after** the buff: landing one rebuilds
    // `StatModifiers` from the live buff list (dropping a hand-placed entry)
    // and runs `recompute_max_vitals` (recomputing `max_hp` off the template).
    // Noblesse Harmony's `PER −30` on `MAX_RECOVERABLE_HP`.
    set_mul_modifier(&mut world, CASTER, Stat::MaxRecoverableHp, 0.7);
    set_hp_pool(&mut world, CASTER, 100.0, 1000);

    // Let it run well past the point where it would fill an uncapped bar.
    advance_ticks(&mut world, 400);

    let hp = hp(&world, CASTER);
    assert!(
        (hp - 700.0).abs() < 1.0,
        "the regeneration stops at the 70 % recoverable ceiling, got {hp}"
    );
}

/// `Cp.instant` reads **`getMaxRecoverableCp()`** for its headroom and bails on
/// the same three states its neighbour `CpHealPercent` does:
///
/// ```java
/// if (effected.isDead() || effected.isDoor() || effected.isHpBlocked()) return;
/// case DIFF: amount = Math.min(basicAmount, Math.max(0, effected.getMaxRecoverableCp() - effected.getCurrentCp()));
/// ```
///
/// `LimitCp`'s learnable carriers are Noblesse Harmony (1326) and Noblesse
/// Symphony (1327) at `PER −40`, so under either aura a CP restore has to stop
/// at 60 % — which the *percent* variant already did and the flat one did not.
#[test]
fn a_flat_cp_restore_stops_at_the_recoverable_ceiling() {
    use data::model::components::stats::PlayerVitals;
    use data::model::stats::Stat;

    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    let set_pools = |world: &mut World| {
        let pv = world.comp_mut::<PlayerVitals>(CASTER);
        (pv.max_cp, pv.cur_cp) = (1000, 100.0);
    };
    let cur_cp = |world: &World| world.comp::<PlayerVitals>(CASTER).cur_cp;

    // Uncapped: a huge flat restore fills the pool.
    set_pools(&mut world);
    effects::vitals::cp(&mut world, CASTER, CASTER, 100_000.0, false);
    assert_eq!(cur_cp(&world), 1000.0, "no cap → restore to full");

    // Noblesse Harmony's `PER −40` on `MAX_RECOVERABLE_CP`.
    set_mul_modifier(&mut world, CASTER, Stat::MaxRecoverableCp, 0.6);

    set_pools(&mut world);
    effects::vitals::cp(&mut world, CASTER, CASTER, 100_000.0, false);
    assert_eq!(
        cur_cp(&world),
        600.0,
        "the same restore now stops at 60 % — the cap is the point of the aura"
    );

    // And the three-way bail: an HP-blocked target takes no CP either (Java
    // reads `isHpBlocked` on the *CP* effect, which is not a typo on its part).
    set_pools(&mut world);
    let mut blocker = cc_skill(
        9396,
        SkillEffect::DamageBlock {
            block_hp: true,
            block_mp: false,
        },
        "DAMAGE_BLOCK",
    );
    blocker.effect_point = 100;
    blocker.is_debuff = false;
    blocker.abnormal_time = 600;
    world.data.skill_data.insert_for_test(blocker.clone());
    effects::apply_continuous_effects(&mut world, CASTER, CASTER, &blocker, None);
    set_pools(&mut world);
    effects::vitals::cp(&mut world, CASTER, CASTER, 100_000.0, false);
    assert_eq!(cur_cp(&world), 100.0, "HP-blocked, so no CP is restored");
}

/// G34 S4 sub-slice 8 — `LimitHp`/`LimitCp` (`MAX_RECOVERABLE_HP`/`_CP`), the
/// ceiling a **heal** may restore to.
///
/// The learnable sources are *restrictions*: Noblesse Harmony (1326) and
/// Symphony (1327) grant them `PER −30` / `−40`, so under those auras you can
/// only be healed back to 70 % HP and 60 % CP. A port that clamps heals to the
/// raw pool — as this one did — behaves identically until someone casts them.
#[test]
fn limit_hp_caps_how_far_a_heal_can_restore() {
    use data::model::stats::Stat;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut heal = cc_skill(9391, SkillEffect::Heal { power: 10_000.0 }, "NONE");
    heal.effect_point = 100;
    heal.is_debuff = false;
    world.data.skill_data.insert_for_test(heal);

    // Unlimited: a huge heal fills the pool.
    set_hp_pool(&mut world, CASTER, 100.0, 1000);
    land(&mut world, CASTER, CASTER, 9391);
    assert_eq!(hp_of(&world, CASTER), 1000.0, "no cap → heal to full");

    // Noblesse Harmony's `PER −30` → `mul` 0.7 on MAX_RECOVERABLE_HP.
    set_mul_modifier(&mut world, CASTER, Stat::MaxRecoverableHp, 0.7);
    set_hp_pool(&mut world, CASTER, 100.0, 1000);
    land(&mut world, CASTER, CASTER, 9391);
    assert_eq!(
        hp_of(&world, CASTER),
        700.0,
        "the same heal now stops at 70 % — the cap is the point of the skill"
    );

    // Already above the cap: the heal restores nothing rather than draining.
    set_hp_pool(&mut world, CASTER, 900.0, 1000);
    land(&mut world, CASTER, CASTER, 9391);
    assert_eq!(
        hp_of(&world, CASTER),
        900.0,
        "over the cap, a heal is a no-op"
    );
}

/// `CpHealPercent` (Victories of Pa'agrio 1414 at 20 %) restores a share of
/// the target's **max CP** and honours `MAX_RECOVERABLE_CP`.
#[test]
fn a_percent_cp_heal_stops_at_the_recoverable_ceiling() {
    let (mut world, _db, _l) = cc2_world();
    let _rx = caster_and_victim(&mut world);
    let heal = static_skill(9392, SkillEffect::CpHealPercent { power: 20.0 });
    let healed_from = |world: &mut World, cur: f64| {
        let v = world.comp_mut::<PlayerVitals>(VICTIM);
        (v.max_cp, v.cur_cp) = (1000, cur);
        effects::apply_skill_effects(world, CASTER, VICTIM, &heal);
        world.comp::<PlayerVitals>(VICTIM).cur_cp
    };
    assert_eq!(healed_from(&mut world, 0.0), 200.0, "20 % of max CP");
    assert_eq!(healed_from(&mut world, 500.0), 700.0, "no cap");
    set_mul_modifier(&mut world, VICTIM, Stat::MaxRecoverableCp, 0.6);
    assert_eq!(
        healed_from(&mut world, 500.0),
        600.0,
        "60 % is the most it restores to"
    );
}

/// `HpByLevel` (Life Scavenge 46, Corpse Life Drain 1151) heals the
/// **effector** — the caster, not the target. Every other heal in the family
/// reads `effected`, and pointing this one at the target would heal the corpse
/// you are draining. At full HP it still sends `S1_HP_HAS_BEEN_RESTORED` with
/// 0, as Java does; the port used to stay silent.
#[test]
fn hp_by_level_heals_the_caster_and_reports_even_nothing() {
    let (mut world, _db, _l) = cc2_world();
    let (mut caster_rx, _v) = caster_and_victim(&mut world);
    let scavenge = static_skill(9808, SkillEffect::HpByLevel { power: 260.0 });
    set_hp_pool(&mut world, VICTIM, 1000.0, 10_000);
    for (before, after) in [(500.0, 760.0), (1000.0, 1000.0)] {
        set_hp_pool(&mut world, CASTER, before, 1000);
        drain(&mut caster_rx);
        effects::apply_skill_effects(&mut world, CASTER, VICTIM, &scavenge);
        assert_eq!(hp(&world, CASTER), after, "the caster from {before}");
        assert_eq!(hp(&world, VICTIM), 1000.0, "not the drained target");
        assert!(
            has_sm(
                &drain(&mut caster_rx),
                server_packets::sm_ids::S1_HP_HAS_BEEN_RESTORED
            ),
            "reported from {before}"
        );
    }
}

/// G34 S4 sub-slice 9 — `DeathLink` (Curse Death Link 1159). The power scales
/// with how close the **caster** is to death: `power × (2 − 2·curHp/maxHp)`,
/// so it is ×2 at 0 HP and **×0 at full**. Cast healthy it deals only
/// Salvation's 1-damage `calcMagicDam` floor, which is the reason to assert the
/// full-HP case explicitly.
#[test]
fn death_link_scales_with_the_casters_missing_hp() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 20, 100, 0, 0);
    let mut link = cc_skill(9401, SkillEffect::DeathLink { power: 100.0 }, "NONE");
    link.magic_type = 1;
    // The magic-failure roll floors a failed cast at 1 damage regardless of
    // power, which would swamp the multiplier we are measuring here.
    world.cfg.character.magic_failures = false;
    world.data.skill_data.insert_for_test(link);

    let damage_at = |world: &mut World, hp_fraction: f64| -> f64 {
        set_hp_pool(world, CASTER, 1000.0 * hp_fraction, 1000);
        set_hp_pool(world, NPC_OID, 1_000_000.0, 1_000_000);
        world.clear_forced_rolls();
        world.force_rolls([50; 12]);
        land(world, CASTER, NPC_OID, 9401);
        1_000_000.0 - hp_of(world, NPC_OID)
    };

    let at_full = damage_at(&mut world, 1.0);
    let at_half = damage_at(&mut world, 0.5);
    let at_death = damage_at(&mut world, 0.01);

    // At full HP the multiplier is 0, so the power is 0 and only
    // `calcMagicDam`'s `Math.max(1, damage)` floor lands.
    assert_eq!(
        at_full, 1.0,
        "at full HP the multiplier is 0 — the 1-damage floor"
    );
    assert!(at_half > 0.0, "half HP: {at_half}");
    assert!(
        at_death > at_half * 1.5,
        "the closer to death the harder it hits ({at_half} → {at_death})"
    );
}

/// **`RebalanceHP`** (Balance Life 1043) — pool the party's HP and set everyone
/// to the party average *percentage*. It is a redistribution, not a heal: the
/// total is unchanged, so the healthy pay for the dying. That is the half a
/// "heal the party" implementation would get wrong in the most visible way —
/// the caster at full HP is supposed to come out of it *worse*.
///
/// Java guards the whole effect with `if (party != null)`, so an unpartied
/// Balance Life is simply wasted — it does **not** fall back to the "party of
/// one" reading every other party-scoped effect uses. The caster alone cannot
/// show this, being their own average; the **pet**, which shares in the pool,
/// makes the difference observable.
#[test]
fn balance_life_averages_the_party_with_its_pets_and_needs_a_party() {
    const ALLY: i32 = CASTER + 1;
    const PET: i32 = NPC_OID;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _ally_out = ingame_player(&mut world, CID + 1, ALLY, 50, 0, 0);
    let mut skill = cc_skill(9406, SkillEffect::RebalanceHp, "NONE");
    skill.affect_range = 900;
    world.data.skill_data.insert_for_test(skill);
    add_test_npc(&mut world, PET, 20001, "Monster", 20, 60, 0, 0);
    world.objects.add_components(
        &CASTER,
        model::components::summons::SummonRef {
            servitors: Vec::new(),
            pet: Some(PET),
        },
    );
    // Same pool, wildly different fills: 1500 of 3000, a 50 % average.
    let before = [(CASTER, 1000.0), (ALLY, 200.0), (PET, 300.0)];
    for (oid, cur) in before {
        set_hp_pool(&mut world, oid, cur, 1000);
    }

    land(&mut world, CASTER, CASTER, 9406);
    for (oid, cur) in before {
        assert_eq!(hp(&world, oid), cur, "{oid}: no party, no rebalance");
    }

    make_party(&mut world, &[CASTER, ALLY], LootRule::Random);
    land(&mut world, CASTER, CASTER, 9406);
    for (oid, _) in before {
        assert_eq!(hp(&world, oid), 500.0, "{oid}: up or *down*, not a heal");
    }
}

/// **`Hp`** — the raw instant HP change behind Elixir of Life (2287) and the
/// food items, which parsed to *nothing* before. It is not a `Heal`: no
/// `calcHeal`, no healing-stat scaling. Java's guard list is dead / door /
/// HP-blocked / **raid**, that last one being the clause the `Heal` family
/// does not have. The gain is clamped to the **recoverable** headroom, so an
/// aura that caps how far you can be healed caps an elixir too.
#[test]
fn an_elixir_restores_hp_to_the_recoverable_ceiling_but_never_a_raid_bosss() {
    const ELIXIR: i32 = 9441;
    const BOSS: i32 = NPC_OID;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let effect = SkillEffect::Hp {
        amount: 250.0,
        percent: false,
    };
    world
        .data
        .skill_data
        .insert_for_test(cc_skill(ELIXIR, effect, "NONE"));
    add_test_npc(&mut world, BOSS, 90301, "RaidBoss", 40, 100, 0, 0);
    let mut drink = |target: i32, before: f64, ceiling: f64| {
        set_mul_modifier(&mut world, target, Stat::MaxRecoverableHp, ceiling);
        set_hp_pool(&mut world, target, before, 1000);
        land(&mut world, CASTER, target, ELIXIR);
        hp(&world, target)
    };

    assert_eq!(drink(CASTER, 100.0, 1.0), 350.0, "a flat 250 restored");
    assert_eq!(drink(BOSS, 100.0, 1.0), 100.0, "a raid boss is exempt");
    // Noblesse Harmony's shape: heals may only reach 70 % of the pool.
    assert_eq!(drink(CASTER, 600.0, 0.7), 700.0, "clamped to the ceiling");
}

/// `CpHeal` restores a flat `power` of CP to the target, which hears
/// `S2_CP_HAS_BEEN_RESTORED_BY_C1`. On oneself, at full CP, nothing moves and
/// `S1_CP_HAS_BEEN_RESTORED` still reports the 0.
#[test]
fn a_flat_cp_heal_restores_power_and_says_so() {
    let (mut world, _db, _l) = cc2_world();
    let mut caster_rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = 5971;
    let mut victim_rx = ingame_player_access(&mut world, 2, victim, 0);
    let mut heal = cc_skill(9394, SkillEffect::CpHeal { power: 300.0 }, "NONE");
    heal.effect_point = 100;
    heal.is_debuff = false;
    world.data.skill_data.insert_for_test(heal);
    for (oid, cur) in [(victim, 100.0), (CASTER, 1000.0)] {
        let v = world.comp_mut::<PlayerVitals>(oid);
        (v.max_cp, v.cur_cp) = (1000, cur);
    }
    drain(&mut victim_rx);
    drain(&mut caster_rx);

    land(&mut world, CASTER, victim, 9394);
    assert_eq!(world.comp::<PlayerVitals>(victim).cur_cp, 400.0);
    assert!(has_sm(
        &drain(&mut victim_rx),
        server_packets::sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1
    ));

    land(&mut world, CASTER, CASTER, 9394);
    assert_eq!(world.comp::<PlayerVitals>(CASTER).cur_cp, 1000.0);
    assert!(has_sm(
        &drain(&mut caster_rx),
        server_packets::sm_ids::S1_CP_HAS_BEEN_RESTORED
    ));
}

/// A static (`magicType 2`) heal-family skill: no m.atk, shot or crit terms.
fn static_skill(id: i32, effect: SkillEffect) -> Skill {
    let mut s = cc_skill(id, effect, "NONE");
    s.magic_type = 2;
    s.effect_point = 100;
    s.is_debuff = false;
    s
}

/// Round 8: `Heal` names the effector only when it is a player. An NPC's
/// heal reads as the plain `S1_HP_HAS_BEEN_RESTORED`, and Cubic Heal (4051)
/// says `REJUVENATING_HP` instead of a count.
#[test]
fn an_npc_heal_reads_as_a_plain_restore_and_cubic_heal_rejuvenates() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = 5971;
    let mut victim_rx = ingame_player_access(&mut world, 2, victim, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 20, 100, 0, 0);
    let set_hp = |world: &mut World| {
        let v = world.vitals_mut(victim);
        (v.max_hp, v.cur_hp) = (1000, 500.0);
    };

    set_hp(&mut world);
    drain(&mut victim_rx);
    let heal = static_skill(9801, SkillEffect::Heal { power: 100.0 });
    effects::apply_skill_effects(&mut world, NPC_OID, victim, &heal);
    assert_eq!(hp_of(&world, victim), 600.0);
    let out = drain(&mut victim_rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::S1_HP_HAS_BEEN_RESTORED
    ));
    assert!(!has_sm(
        &out,
        server_packets::sm_ids::S2_HP_HAS_BEEN_RESTORED_BY_C1
    ));

    set_hp(&mut world);
    let cubic_heal = static_skill(4051, SkillEffect::Heal { power: 100.0 });
    effects::apply_skill_effects(&mut world, CASTER, victim, &cubic_heal);
    assert_eq!(hp_of(&world, victim), 600.0);
    let out = drain(&mut victim_rx);
    assert!(has_sm(&out, server_packets::sm_ids::REJUVENATING_HP));
    assert!(!has_sm(
        &out,
        server_packets::sm_ids::S2_HP_HAS_BEEN_RESTORED_BY_C1
    ));
}

/// Round 8: `Heal` opens with `isDead() || isDoor() || isHpBlocked()`; a dead
/// player was healed back above 0 HP.
#[test]
fn a_dead_target_takes_no_heal() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = 5971;
    let _v = ingame_player_access(&mut world, 2, victim, 0);
    {
        let v = world.vitals_mut(victim);
        (v.max_hp, v.cur_hp, v.dead) = (1000, 0.0, true);
    }
    let heal = static_skill(9802, SkillEffect::Heal { power: 100.0 });
    effects::apply_skill_effects(&mut world, CASTER, victim, &heal);
    assert_eq!(hp_of(&world, victim), 0.0);
}

/// Round 8: `Cp` reports a gain (`S2_CP_HAS_BEEN_RESTORED_BY_C1` from
/// someone else) and is silent on a loss; `PER` is Java's int arithmetic,
/// `999 × −50 / 100 = −499`, not −499.5.
#[test]
fn a_cp_change_reports_a_gain_and_truncates_a_percent() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = 5971;
    let mut victim_rx = ingame_player_access(&mut world, 2, victim, 0);
    let set_cp = |world: &mut World, cur: f64| {
        let p = world.comp_mut::<PlayerVitals>(victim);
        (p.max_cp, p.cur_cp) = (999, cur);
    };
    let cur_cp = |world: &World| world.comp::<PlayerVitals>(victim).cur_cp;

    set_cp(&mut world, 0.0);
    drain(&mut victim_rx);
    let gain = static_skill(
        9803,
        SkillEffect::Cp {
            amount: 100.0,
            percent: false,
        },
    );
    effects::apply_skill_effects(&mut world, CASTER, victim, &gain);
    assert_eq!(cur_cp(&world), 100.0);
    assert!(has_sm(
        &drain(&mut victim_rx),
        server_packets::sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1
    ));

    set_cp(&mut world, 999.0);
    let loss = static_skill(
        9804,
        SkillEffect::Cp {
            amount: -50.0,
            percent: true,
        },
    );
    effects::apply_skill_effects(&mut world, CASTER, victim, &loss);
    assert_eq!(cur_cp(&world), 500.0);
    let out = drain(&mut victim_rx);
    assert!(!has_sm(
        &out,
        server_packets::sm_ids::S1_CP_HAS_BEEN_RESTORED
    ));
    assert!(!has_sm(
        &out,
        server_packets::sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1
    ));
}

/// Round 8: a negative `Mp` amount (Drain 4218's `-274`) takes MP away
/// through `reduceCurrentMp`, without a "restored" line; it used to restore
/// 0 and say so.
#[test]
fn a_negative_mp_amount_drains_mp() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = 5971;
    let mut victim_rx = ingame_player_access(&mut world, 2, victim, 0);
    {
        let v = world.vitals_mut(victim);
        (v.max_mp, v.cur_mp) = (1000, 1000.0);
    }
    drain(&mut victim_rx);
    let drain_mp = static_skill(
        9805,
        SkillEffect::MpRestore {
            amount: -274.0,
            percent: false,
        },
    );
    effects::apply_skill_effects(&mut world, CASTER, victim, &drain_mp);
    assert_eq!(world.vitals(victim).cur_mp, 726.0);
    let out = drain(&mut victim_rx);
    assert!(!has_sm(
        &out,
        server_packets::sm_ids::S1_MP_HAS_BEEN_RESTORED
    ));
    assert!(!has_sm(
        &out,
        server_packets::sm_ids::S2_MP_HAS_BEEN_RESTORED_BY_C1
    ));
}

/// Round 8: `ManaHeal` applies the recipient's `MANA_CHARGE` only when the
/// skill is not static — the Mana Potion (26030) is, so Higher Mana Gain's
/// flat bonus does not ride on it.
#[test]
fn a_static_mana_heal_skips_mana_charge() {
    use data::model::stats::Stat;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    set_add_modifier(&mut world, CASTER, Stat::ManaCharge, 50.0);
    let set_mp = |world: &mut World| {
        let v = world.vitals_mut(CASTER);
        (v.max_mp, v.cur_mp) = (1000, 0.0);
    };
    let cur_mp = |world: &World| world.vitals(CASTER).cur_mp;

    set_mp(&mut world);
    let potion = static_skill(9806, SkillEffect::ManaHeal { power: 100.0 });
    effects::apply_skill_effects(&mut world, CASTER, CASTER, &potion);
    assert_eq!(cur_mp(&world), 100.0, "static: no MANA_CHARGE");

    set_mp(&mut world);
    let mut recharge = static_skill(9807, SkillEffect::ManaHeal { power: 100.0 });
    recharge.magic_type = 1;
    // The magic-crit roll `apply_skill_effects` takes first; a miss.
    world.force_roll(999);
    effects::apply_skill_effects(&mut world, CASTER, CASTER, &recharge);
    assert_eq!(cur_mp(&world), 150.0, "magic: + MANA_CHARGE");
}
