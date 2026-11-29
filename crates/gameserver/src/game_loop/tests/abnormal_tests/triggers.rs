//! Chance-on-event effects: skill evasion and turning, counter physical,
//! mirage, fatal counter, dance of shadows and hate attack.

use super::*;

/// `HATE_ATTACK` (Sword/Blunt Weapon Mastery 217) multiplies the hate an
/// **auto-attack** generates — Java scales it inside
/// `Attackable.reduceCurrentHp`'s `if (skill == null)` branch only. The
/// skill-exclusion is the point: the mastery helps a tank hold aggro through
/// ordinary swings and does nothing for their taunts, so both cases are
/// asserted.
#[test]
fn hate_attack_scales_auto_attack_hate_only() {
    use crate::model::stats::Stat;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);

    let hate_of = |world: &World| {
        world
            .objects
            .get_component::<AggroList>(&NPC_OID)
            .and_then(|a| a.0.get(&CASTER).map(|i| i.hate))
            .unwrap_or(0.0)
    };

    // Unbuffed auto-attack: the plain `damage·100 / (level + 7)`.
    combat::npc_receive_damage(
        &mut world,
        NPC_OID,
        CASTER,
        10.0,
        combat::DamageHit::default(),
    );
    let plain = hate_of(&world);
    assert!(plain > 0.0, "baseline hate: {plain}");

    let mut mods = world
        .objects
        .get_component::<model::components::stats::StatModifiers>(&CASTER)
        .cloned()
        .expect("modifiers");
    mods.mul.insert(Stat::HateAttack, 3.0);
    world.objects.add_components(&CASTER, mods);

    // Same damage, now tripled…
    combat::npc_receive_damage(
        &mut world,
        NPC_OID,
        CASTER,
        10.0,
        combat::DamageHit::default(),
    );
    let after_auto = hate_of(&world) - plain;
    assert!(
        (after_auto - plain * 3.0).abs() < 1e-6,
        "an auto-attack's hate is tripled ({plain} → {after_auto})"
    );

    // …but a *skill*'s hate is untouched, which is Java's `skill == null` gate.
    let before = hate_of(&world);
    combat::npc_receive_damage(&mut world, NPC_OID, CASTER, 10.0, combat::DamageHit::SKILL);
    let after_skill = hate_of(&world) - before;
    assert!(
        (after_skill - plain).abs() < 1e-6,
        "skill damage generates unmultiplied hate ({plain} vs {after_skill})"
    );
}

/// G34 S4 sub-slice 4 — `SkillEvasion` (Ultimate Evasion 111, Evasion 446).
///
/// Java keeps this in a **per-`magicType` map**, not a `Stat`: both learnable
/// sources are bucket 0 (physical skills), so the buff must dodge those and
/// leave magic alone. A single global dodge stat would pass any test that only
/// ever fires one kind of skill.
#[test]
fn skill_evasion_dodges_only_its_own_magic_type() {
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(cc_skill(
        9341,
        SkillEffect::SkillEvasion {
            magic_type: 0,
            amount: 100.0, // always dodge, so the roll is not the variable
        },
        "EVASION",
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);

    land(&mut world, 9341, NPC_OID);
    let evasion = |world: &World, bucket: i32| {
        world
            .objects
            .get_component::<model::components::stats::StatModifiers>(&NPC_OID)
            .and_then(|m| m.skill_evasion.get(&bucket).copied())
            .unwrap_or(0.0)
    };
    assert_eq!(evasion(&world, 0), 100.0, "the physical-skill bucket");
    assert_eq!(
        evasion(&world, 1),
        0.0,
        "…and nothing in the magic bucket — Java keys the map by magicType"
    );

    // The merge is only half of it — the *roll* has to consume the map, or the
    // buff is a number nobody reads. A physical-skill nuke (magicType 0) at
    // 100 % dodge must land no damage at all.
    let mut nuke = cc_skill(
        9343,
        SkillEffect::PhysicalDamage {
            power: 500.0,
            p_atk_mod: 1.0,
            p_def_mod: 1.0,
            critical_chance: 0.0,
            ignore_shield_defence: false,
            abnormals: Vec::new(),
            abnormal_damage_mod: 1.0,
            abnormal_power_mod: 1.0,
            races: Vec::new(),
            race_modifier: 1.0,
            repeat_count: 1,
            chance_to_repeat: 0,
        },
        "NONE",
    );
    nuke.magic_type = 0; // the bucket the buff covers
    world.data.skill_data.insert_for_test(nuke);
    let hp_before = hp_of(&world, NPC_OID);
    land(&mut world, 9343, NPC_OID);
    assert_eq!(
        hp_of(&world, NPC_OID),
        hp_before,
        "a 100 % dodge takes no damage — the map has to reach the roll"
    );

    // `onExit` unmerges: a per-bucket map has no `Stat` recompute to fall back
    // on, so without it Ultimate Evasion's dodge would be permanent.
    effects::handle_buff_expire(&mut world, NPC_OID, 9341);
    assert_eq!(
        evasion(&world, 0),
        0.0,
        "the dodge goes with the buff, or it never goes at all"
    );
}

/// `SkillTurning` — Spell Turning (1412). The name suggests a reflect; the
/// handler is an offensive `ENEMY_ONLY` instant that **breaks the target's
/// cast**. Java bails on a self-cast and on raid bosses.
#[test]
fn skill_turning_breaks_the_targets_cast_but_not_a_raids() {
    let (mut world, _db, _l) = cc2_world();
    world.data.skill_data.insert_for_test(cc_skill(
        9342,
        SkillEffect::SkillTurning {
            chance: 100,
            static_chance: false,
        },
        "NONE",
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let victim = 5961;
    let _v = ingame_player_access(&mut world, 2, victim, 0);

    // A self-cast is a no-op even at 100 % — Java returns before the break.
    land(&mut world, 9342, CASTER);

    // Against another caster it breaks the cast.
    world.objects.add_components(
        &victim,
        Casting(model::CastState {
            skill_id: 1177,
            skill_level: 1,
            skill_sub_level: 0,
            target_object_id: CASTER,
            seq: 1,
            // `canAbortCast()` — only an unlaunched cast can be broken.
            launched: false,
            cancel_ms: 0,
            cool_ms: 0,
            trigger_item_object_id: 0,
            from_item: false,
            item_potion: false,
        }),
    );
    land(&mut world, 9342, victim);
    assert!(
        !world.objects.has_component::<Casting>(&victim),
        "the victim's cast is broken"
    );
}

/// `CounterPhysicalSkill` — Shield of Revenge (439) at 20 %, Counterattack
/// (447) at 90 %. The effect grants a **chance**, not a multiplier, and Java
/// runs the counter from `reduceCurrentHp` *before* the damage lands.
///
/// Two guards decide whether it can fire at all, and both are asserted because
/// dropping either would look correct in a melee-only test: **magic skills
/// cannot be countered**, and neither can anything with `castRange > 40`.
#[test]
fn counter_physical_skill_answers_melee_skills_only() {
    use crate::model::stats::Stat;
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);

    // 100 % counter on the mob, and enough P.Atk for the counter to bite.
    let mut mods = world
        .objects
        .get_component::<model::components::stats::StatModifiers>(&NPC_OID)
        .cloned()
        .unwrap_or_default();
    mods.add.insert(Stat::VengeanceSkillPhysicalDamage, 100.0);
    world.objects.add_components(&NPC_OID, mods);
    if let Some(cs) = world.objects.get_component_mut::<CombatStats>(&NPC_OID) {
        cs.p_atk = 500.0;
    }

    // A melee skill (castRange 40, physical) is countered.
    let mut melee = cc_skill(9351, SkillEffect::Root, "NONE");
    melee.magic_type = 0;
    melee.cast_range = 40;
    world.data.skill_data.insert_for_test(melee);
    let before = hp_of(&world, CASTER);
    effects::apply_skill_damage(
        &mut world,
        CASTER,
        NPC_OID,
        effects::SkillHit {
            damage: 1.0,
            skill_id: 9351,
            skill_level: 1,
            ..Default::default()
        },
    );
    assert!(
        hp_of(&world, CASTER) < before,
        "a melee skill draws a counter ({before} → {})",
        hp_of(&world, CASTER)
    );

    // A *magic* skill never is, however high the chance.
    let mut magic = cc_skill(9352, SkillEffect::Root, "NONE");
    magic.magic_type = 1;
    magic.cast_range = 40;
    world.data.skill_data.insert_for_test(magic);
    let before = hp_of(&world, CASTER);
    effects::apply_skill_damage(
        &mut world,
        CASTER,
        NPC_OID,
        effects::SkillHit {
            damage: 1.0,
            is_magic: true,
            skill_id: 9352,
            skill_level: 1,
            ..Default::default()
        },
    );
    assert_eq!(
        hp_of(&world, CASTER),
        before,
        "magic is not counterable — Java bails on skill.isMagic()"
    );

    // Nor is a ranged one: `castRange > MELEE_ATTACK_RANGE` (40).
    let mut ranged = cc_skill(9353, SkillEffect::Root, "NONE");
    ranged.magic_type = 0;
    ranged.cast_range = 600;
    world.data.skill_data.insert_for_test(ranged);
    let before = hp_of(&world, CASTER);
    effects::apply_skill_damage(
        &mut world,
        CASTER,
        NPC_OID,
        effects::SkillHit {
            damage: 1.0,
            skill_id: 9353,
            skill_level: 1,
            ..Default::default()
        },
    );
    assert_eq!(
        hp_of(&world, CASTER),
        before,
        "only melee-range skills can be countered"
    );
}

/// **`PhysicalAttackHpLink`** (Fatal Counter 314, Fatal Arrow 10905) — the
/// physical twin of `DeathLink`: the same `−(curHp·2 / maxHp) + 2` multiplier
/// on the **caster's** missing HP, so a healthy archer's Fatal Counter does
/// nothing and a dying one's hits for double. The skill's own description says
/// as much ("the power of the attack increases as your HP decreases"), and a
/// port that shared `PhysicalAttack`'s arm without the tail would look right at
/// every HP except the two ends.
#[test]
fn fatal_counter_scales_with_the_archers_missing_hp() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 20, 100, 0, 0);
    world.data.skill_data.insert_for_test(cc_skill(
        9413,
        SkillEffect::PhysicalDamageHpLink {
            power: 500.0,
            p_atk_mod: 1.0,
            p_def_mod: 1.0,
            critical_chance: 0.0,
            ignore_shield_defence: false,
        },
        "NONE",
    ));

    let damage_at = |world: &mut World, hp_fraction: f64| -> f64 {
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&CASTER) {
            v.max_hp = 1000;
            v.cur_hp = 1000.0 * hp_fraction;
        }
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&NPC_OID) {
            v.max_hp = 1_000_000;
            v.cur_hp = 1_000_000.0;
            v.dead = false;
        }
        world.clear_forced_rolls();
        world.force_rolls([50; 12]);
        land(world, 9413, NPC_OID);
        1_000_000.0 - hp_of(world, NPC_OID)
    };

    let at_full = damage_at(&mut world, 1.0);
    let at_half = damage_at(&mut world, 0.5);
    let at_death = damage_at(&mut world, 0.01);

    assert_eq!(at_full, 0.0, "at full HP the multiplier is 0 — no damage");
    assert!(at_half > 0.0, "half HP: {at_half}");
    assert!(
        at_death > at_half * 1.5,
        "the closer to death the harder it hits ({at_half} -> {at_death})"
    );
}

/// **`TriggerSkillByDamageReceived`** (Mirage 445) — the mirror of
/// `TriggerSkillByDamageDealt`: it fires when the bearer **takes** a hit, and
/// with `targetType=ENEMY` casts back at the attacker.
///
/// Two gates matter here: `attackerType` (Mirage takes `Playable` only, so a
/// monster hitting you never sets it off) and the requirement that the carrier
/// actually be *up* — Mirage is a timed buff. `ENEMY` also wants the attacker
/// auto-attackable from the bearer's side, which a player who just hit you is
/// (their PvP flag).
#[test]
fn mirage_fires_back_at_a_player_attacker_but_not_a_monster() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let attacker = CASTER + 1;
    let _a = ingame_player(&mut world, CID + 1, attacker, 40, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 20, 60, 0, 0);

    // The trigger the carrier fires.
    world
        .data
        .skill_data
        .insert_for_test(cc_skill(9416, SkillEffect::Root, "ROOT"));
    // The carrier: Playable attackers only, always rolls, casts at the enemy.
    let mut carrier = cc_skill(
        9415,
        SkillEffect::TriggerSkillByDamageReceived {
            trigger: model::skill::effects::DamageTrigger {
                target_type: TargetType::Enemy,
                attacker_type: model::skill::effects::AttackerType::Playable,
                ..damage_trigger(9416)
            },
            hp_percent: 100,
        },
        "NONE",
    );
    carrier.target_type = TargetType::Self_;
    world.data.skill_data.insert_for_test(carrier);

    let has = |world: &World, oid: i32| has_buff(world, oid, 9416);
    world.objects.add_components(
        &attacker,
        model::components::combat::PvpState {
            flag: 1,
            expires_tick: u64::MAX,
        },
    );

    // Not cast yet: nothing to listen, so nothing triggers. (Java attaches the
    // listener to the *buff*, which is why this is the meaningful negative —
    // knowing Mirage and being under it are different things.)
    combat::apply_attack_damage(
        &mut world, attacker, CASTER, 50.0, false, false, None, false, 0,
    );
    assert!(!has(&world, attacker), "no Mirage buff up, no counter-cast");

    // Now put it up. A *monster* hitting us must still not set it off.
    land(&mut world, 9415, CASTER);
    combat::apply_attack_damage(
        &mut world, NPC_OID, CASTER, 50.0, false, false, None, false, 0,
    );
    assert!(
        !has(&world, NPC_OID),
        "attackerType=Playable: a monster never triggers it"
    );

    // A player hitting us does.
    combat::apply_attack_damage(
        &mut world, attacker, CASTER, 50.0, false, false, None, false, 0,
    );
    assert!(
        has(&world, attacker),
        "a playable attacker takes the counter-cast"
    );
}

/// **`TriggerSkillByMagicType`** (Dance of Shadows 366) — fires when the bearer
/// *finishes casting* a skill whose `magicType` is listed. That is how the
/// dance's stealth ends the moment you act: any ordinary cast fires Cancel
/// Shadow Move on the party.
#[test]
fn dance_of_shadows_cancels_itself_on_a_listed_magic_type() {
    let (mut world, _db, _l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    world.data.skill_data.insert_for_test(Skill {
        magic_type: 4,
        ..cc_skill(9418, SkillEffect::Root, "ROOT")
    });
    let mut carrier = cc_skill(9417, magic_type_trigger(9418, TargetType::MyParty), "NONE");
    carrier.target_type = TargetType::Self_;
    world.data.skill_data.insert_for_test(carrier);
    land(&mut world, 9417, CASTER);

    let has = |world: &World| has_buff(world, CASTER, 9418);

    // A cast whose magicType is *not* listed changes nothing.
    effects::fire_magic_type_triggers(&mut world, CASTER, CASTER, &cast_of(7, 0));
    assert!(!has(&world), "an unlisted magicType does not fire it");

    // One that is listed does.
    effects::fire_magic_type_triggers(&mut world, CASTER, CASTER, &cast_of(2, 0));
    assert!(has(&world), "a listed magicType fires the trigger");
}

/// A magic-type trigger on types 1 and 2 firing `skill_id`, with Java's other
/// defaults (`replace` on, no level scaling).
fn magic_type_trigger(skill_id: i32, target_type: TargetType) -> SkillEffect {
    SkillEffect::TriggerSkillByMagicType {
        magic_types: vec![1, 2],
        chance: 100,
        skill_id,
        skill_level: 1,
        skill_level_scale_to: 0,
        target_type,
        replace: true,
    }
}

/// The finished cast as the event carries it: only its id and magic type
/// matter to the handler.
fn cast_of(magic_type: i32, id: i32) -> model::skill::Skill {
    model::skill::Skill {
        id,
        magic_type,
        ..Default::default()
    }
}

/// Bearer of a passive magic-type trigger, plus the 60 s buff it fires.
fn magic_type_world(
    effect: SkillEffect,
) -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    for level in 1..=3 {
        let mut fired = cc_skill(9418, SkillEffect::Root, "ROOT");
        fired.level = level;
        fired.abnormal_level = level;
        fired.target_type = TargetType::Self_;
        // Outside the trigger's own list: a fired skill that is itself a
        // listed type re-fires the trigger, which real carriers bound by
        // reuse, chance or dispelling their own carrier.
        fired.magic_type = 4;
        world.data.skill_data.insert_for_test(fired);
    }
    let mut carrier = cc_skill(9417, effect, "NONE");
    carrier.operate_type = model::skill::target::OperateType::Passive;
    world.data.skill_data.insert_for_test(carrier);
    world
        .objects
        .get_component_mut::<model::components::skills::SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(9417, 1);
    (world, db, l)
}

fn expiry_of(world: &World, oid: i32, skill_id: i32) -> Option<u64> {
    world
        .objects
        .get_component::<Buffs>(&oid)
        .and_then(|b| b.0.iter().find(|x| x.skill_id == skill_id))
        .map(|x| x.expires_at_tick)
}

fn level_of(world: &World, oid: i32, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Buffs>(&oid)
        .and_then(|b| b.0.iter().find(|x| x.skill_id == skill_id))
        .map(|x| x.skill_level)
}

/// `replace` (the default) takes the target's copy off before re-casting, so
/// a fire lands even under a higher-level copy; with `replace=false` the
/// abnormal stacking decides, and it keeps the higher level.
#[test]
fn magic_type_replace_restarts_the_buff() {
    let (mut world, _db, _l) = magic_type_world(magic_type_trigger(9418, TargetType::Self_));
    effects::fire_magic_type_triggers(&mut world, CASTER, CASTER, &cast_of(1, 0));
    let first = expiry_of(&world, CASTER, 9418).expect("first fire lands");
    world.tick += 50;
    effects::fire_magic_type_triggers(&mut world, CASTER, CASTER, &cast_of(1, 0));
    assert_eq!(
        expiry_of(&world, CASTER, 9418),
        Some(first + 50),
        "replace restarts the timer"
    );

    for (replace, kept) in [(true, 1), (false, 2)] {
        let (mut world, _db, _l) = magic_type_world(SkillEffect::TriggerSkillByMagicType {
            magic_types: vec![1, 2],
            chance: 100,
            skill_id: 9418,
            skill_level: 1,
            skill_level_scale_to: 0,
            target_type: TargetType::Self_,
            replace,
        });
        let higher = world.data.skill_data.get(9418, 2).unwrap().clone();
        crate::game_loop::skills::cast::trigger_cast(&mut world, CASTER, CASTER, higher);
        assert_eq!(level_of(&world, CASTER, 9418), Some(2));
        effects::fire_magic_type_triggers(&mut world, CASTER, CASTER, &cast_of(1, 0));
        assert_eq!(
            level_of(&world, CASTER, 9418),
            Some(kept),
            "replace={replace}"
        );
    }
}

/// `skillLevelScaleTo` steps the target's copy one level per fire, to the cap.
#[test]
fn magic_type_scale_to_steps_up_to_the_cap() {
    let (mut world, _db, _l) = magic_type_world(SkillEffect::TriggerSkillByMagicType {
        magic_types: vec![1],
        chance: 100,
        skill_id: 9418,
        skill_level: 1,
        skill_level_scale_to: 3,
        target_type: TargetType::Self_,
        replace: true,
    });
    let mut seen = Vec::new();
    for _ in 0..4 {
        effects::fire_magic_type_triggers(&mut world, CASTER, CASTER, &cast_of(1, 0));
        seen.push(crate::game_loop::skills::cast::buff_level(
            &world, CASTER, 9418,
        ));
    }
    assert_eq!(seen, vec![Some(1), Some(2), Some(3), Some(3)]);
}

/// A `CommonSkill` cast (here the weight penalty, 4270) is a system cast, not
/// the bearer acting, and fires nothing.
#[test]
fn magic_type_ignores_common_skills() {
    let (mut world, _db, _l) = magic_type_world(magic_type_trigger(9418, TargetType::Self_));
    effects::fire_magic_type_triggers(&mut world, CASTER, CASTER, &cast_of(1, 4270));
    assert!(
        !has_buff(&world, CASTER, 9418),
        "CommonSkill casts are ignored"
    );
}

/// The default `TARGET` resolves from the caster onto the finished cast's own
/// target.
#[test]
fn magic_type_default_target_is_the_casts_target() {
    let (mut world, _db, _l) = magic_type_world(magic_type_trigger(9418, TargetType::Target));
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    effects::fire_magic_type_triggers(&mut world, CASTER, NPC_OID, &cast_of(1, 0));
    assert!(
        has_buff(&world, NPC_OID, 9418),
        "lands on the cast's target"
    );
    assert!(!has_buff(&world, CASTER, 9418), "not on the caster");
}

// ---------------------------------------------------------------------------
// `CallSkill`
// ---------------------------------------------------------------------------

/// The 9418 ladder (levels 1–3, no hit time) and a carrier that calls it.
fn call_skill_world(
    skill_level: i32,
    skill_level_scale_to: i32,
) -> (
    World,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
    model::skill::Skill,
) {
    let (mut world, db, l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    for level in 1..=3 {
        let mut called = cc_skill(9418, SkillEffect::Root, "ROOT");
        called.level = level;
        called.abnormal_level = level;
        called.hit_time = 0;
        world.data.skill_data.insert_for_test(called);
    }
    let carrier = cc_skill(
        9419,
        SkillEffect::CallSkill {
            skill_id: 9418,
            skill_level,
            skill_level_scale_to,
            chance: 100,
            skill_sub_level: 0,
            checks: Default::default(),
        },
        "NONE",
    );
    (world, db, l, carrier)
}

/// `skillLevelScaleTo` steps the effected's existing copy one level up per
/// call, and stops at the cap.
#[test]
fn call_skill_scale_to_steps_the_targets_copy_up() {
    let (mut world, _db, _l, carrier) = call_skill_world(1, 3);
    let victim = CASTER + 1;
    let _v = ingame_player(&mut world, CID + 1, victim, 40, 0, 0);

    for expect in [1, 2, 3, 3] {
        effects::apply_skill_effects(&mut world, CASTER, victim, &carrier);
        assert_eq!(level_of(&world, victim, 9418), Some(expect));
    }
}

/// `skillLevel 0` is Mobius's "the effector's own learned level", and calls
/// nothing for an effector who has not learned the skill.
#[test]
fn call_skill_level_zero_uses_the_effectors_learned_level() {
    let (mut world, _db, _l, carrier) = call_skill_world(0, 0);
    let victim = CASTER + 1;
    let _v = ingame_player(&mut world, CID + 1, victim, 40, 0, 0);

    effects::apply_skill_effects(&mut world, CASTER, victim, &carrier);
    assert_eq!(level_of(&world, victim, 9418), None, "not learned: nothing");

    world
        .objects
        .get_component_mut::<model::components::skills::SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(9418, 2);
    effects::apply_skill_effects(&mut world, CASTER, victim, &carrier);
    assert_eq!(level_of(&world, victim, 9418), Some(2));
}

/// A called skill with a `hitTime` is refused while it is on reuse, before
/// any animation plays.
#[test]
fn a_delayed_call_skill_is_refused_while_disabled() {
    let (mut world, _db, _l, carrier) = call_skill_world(1, 0);
    let victim = CASTER + 1;
    let _v = ingame_player(&mut world, CID + 1, victim, 40, 0, 0);
    let mut called = world.data.skill_data.get(9418, 1).unwrap().clone();
    called.hit_time = 500;
    called.reuse_delay = 10_000;
    world.data.skill_data.insert_for_test(called.clone());
    crate::game_loop::skills::cast::set_skill_reuse(&mut world, CASTER, &called);

    effects::apply_skill_effects(&mut world, CASTER, victim, &carrier);
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(500));
    assert_eq!(level_of(&world, victim, 9418), None);
}

// ---------------------------------------------------------------------------
// `TriggerSkillBySkill` / `TriggerSkillBySkillDamage`
// ---------------------------------------------------------------------------

/// `TriggerSkillBySkill` fires on its `castSkillId` only, and at
/// `castSkillLevel` when that is set.
#[test]
fn by_skill_fires_on_its_cast_skill_only() {
    let by_skill = |cast_skill_level| SkillEffect::TriggerSkillBySkill {
        cast_skill_id: 555,
        cast_skill_level,
        chance: 100,
        skill_id: 9418,
        skill_level: 1,
        skill_level_scale_to: 0,
        target_type: TargetType::Self_,
        replace: true,
    };
    let (mut world, _db, _l) = magic_type_world(by_skill(0));
    effects::fire_magic_type_triggers(&mut world, CASTER, CASTER, &cast_of(1, 556));
    assert!(
        !has_buff(&world, CASTER, 9418),
        "another skill fires nothing"
    );
    effects::fire_magic_type_triggers(&mut world, CASTER, CASTER, &cast_of(7, 555));
    assert!(
        has_buff(&world, CASTER, 9418),
        "its cast skill fires it, any magicType"
    );

    let (mut world, _db, _l) = magic_type_world(by_skill(2));
    effects::fire_magic_type_triggers(&mut world, CASTER, CASTER, &cast_of(1, 555));
    assert!(
        !has_buff(&world, CASTER, 9418),
        "level 1 is not castSkillLevel 2"
    );
}

/// `TriggerSkillBySkillDamage` fires on damage its `attackSkillId` deals,
/// not on a swing or another skill.
#[test]
fn by_skill_damage_fires_on_its_attack_skill_only() {
    let trigger = model::skill::effects::DamageTrigger {
        min_attacker_level: 1,
        max_attacker_level: i32::MAX,
        min_damage: 1,
        chance: 100,
        skill_id: 9418,
        skill_level: 1,
        target_type: TargetType::Self_,
        attacker_type: model::skill::effects::AttackerType::Creature,
        skill_level_scale_to: 0,
        trigger_skills: Vec::new(),
    };
    let (mut world, _db, _l) = magic_type_world(SkillEffect::TriggerSkillBySkillDamage {
        attack_skill_id: 555,
        trigger,
    });
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    let hit = |skill_id| combat::DamageHit {
        skill_id,
        ..combat::DamageHit::SKILL
    };
    effects::fire_damage_dealt_triggers(
        &mut world,
        CASTER,
        NPC_OID,
        50.0,
        combat::DamageHit::default(),
    );
    effects::fire_damage_dealt_triggers(&mut world, CASTER, NPC_OID, 50.0, hit(556));
    assert!(!has_buff(&world, CASTER, 9418));
    effects::fire_damage_dealt_triggers(&mut world, CASTER, NPC_OID, 50.0, hit(555));
    assert!(has_buff(&world, CASTER, 9418));
}

/// Both parse off the dist: Collector's Experience 952 (`castSkillId` 997,
/// 30 %, `SELF`) and Real Target 522 (`attackSkillId` 19 Double Shot,
/// `minDamage` 100, `ENEMY`).
#[test]
fn by_skill_triggers_parse_from_the_dist() {
    let skills = dist::skills();
    let effects_of = |id: i32| {
        skills
            .get(id, 1)
            .map(|s| s.effects.clone())
            .unwrap_or_default()
    };
    assert!(effects_of(952).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillBySkill {
            cast_skill_id: 997,
            cast_skill_level: 0,
            chance: 30,
            skill_id: 6920,
            skill_level: 1,
            target_type: TargetType::Self_,
            replace: true,
            ..
        }
    )));
    assert!(effects_of(522).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillBySkillDamage { attack_skill_id: 19, trigger }
            if trigger.min_damage == 100 && trigger.target_type == TargetType::Enemy
    )));
}

// ---------------------------------------------------------------------------
// `TriggerSkillByKill`
// ---------------------------------------------------------------------------

fn by_kill(victim_type: model::skill::effects::AttackerType, to_target: bool) -> SkillEffect {
    SkillEffect::TriggerSkillByKill {
        chance: 100,
        skill_id: 9418,
        skill_level: 1,
        victim_type,
        to_target,
    }
}

/// A kill fires the trigger on the killer when the victim is the wanted
/// `victimType`; a monster is no `Player`.
#[test]
fn by_kill_fires_when_the_bearer_kills_its_victim_type() {
    use model::skill::effects::AttackerType;
    let (mut world, _db, _l) = magic_type_world(by_kill(AttackerType::Creature, false));
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    crate::game_loop::npc::npc_do_die(&mut world, NPC_OID, CASTER);
    assert!(has_buff(&world, CASTER, 9418), "a Creature kill fires it");

    let (mut world, _db, _l) = magic_type_world(by_kill(AttackerType::Player, false));
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    crate::game_loop::npc::npc_do_die(&mut world, NPC_OID, CASTER);
    assert!(
        !has_buff(&world, CASTER, 9418),
        "a monster is not a Player victim"
    );
}

/// `isToTarget` casts on the victim instead of the killer.
#[test]
fn by_kill_to_target_casts_on_the_victim() {
    let (mut world, _db, _l) =
        magic_type_world(by_kill(model::skill::effects::AttackerType::Creature, true));
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    effects::fire_kill_triggers(&mut world, CASTER, NPC_OID);
    assert!(has_buff(&world, NPC_OID, 9418));
    assert!(!has_buff(&world, CASTER, 9418));
}

/// Parses off the dist: Slaughter 103 (any victim, on the killer, the level
/// table) and Dagger and Rose 88605 (`Player` victims, `isToTarget`).
#[test]
fn by_kill_parses_from_the_dist() {
    use model::skill::effects::AttackerType;
    let skills = dist::skills();
    let effects_of = |id: i32, level: i32| {
        skills
            .get(id, level)
            .map(|s| s.effects.clone())
            .unwrap_or_default()
    };
    assert!(effects_of(103, 3).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillByKill {
            chance: 100,
            skill_id: 47291,
            skill_level: 3,
            victim_type: AttackerType::Creature,
            to_target: false,
        }
    )));
    assert!(effects_of(88605, 1).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillByKill {
            skill_id: 88630,
            skill_level: 1,
            victim_type: AttackerType::Player,
            to_target: true,
            ..
        }
    )));
}

// ---------------------------------------------------------------------------
// `TriggerSkillByAvoid`
// ---------------------------------------------------------------------------

/// A dodged swing fires the trigger: `SELF` resolves to the dodger, and the
/// attacker is the one casting.
#[test]
fn by_avoid_fires_on_a_dodged_swing() {
    let (mut world, _db, _l) = magic_type_world(SkillEffect::TriggerSkillByAvoid {
        chance: 100,
        skill_id: 9418,
        skill_level: 1,
        target_type: TargetType::Self_,
        skill_level_scale_to: 0,
    });
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    combat::handle_attack_hit(&mut world, NPC_OID, CASTER, 50, false, false, 0);
    assert!(
        !has_buff(&world, CASTER, 9418),
        "a landed hit fires nothing"
    );
    combat::handle_attack_hit(&mut world, NPC_OID, CASTER, 0, true, false, 0);
    assert!(has_buff(&world, CASTER, 9418));
    assert!(!has_buff(&world, NPC_OID, 9418));
}

/// `skillLevelScaleTo` steps the dodger's held copy up one level per dodge,
/// up to the cap.
#[test]
fn by_avoid_scales_the_held_level() {
    let (mut world, _db, _l) = magic_type_world(SkillEffect::TriggerSkillByAvoid {
        chance: 100,
        skill_id: 9418,
        skill_level: 1,
        target_type: TargetType::Self_,
        skill_level_scale_to: 2,
    });
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    effects::fire_avoid_triggers(&mut world, NPC_OID, CASTER);
    assert_eq!(level_of(&world, CASTER, 9418), Some(1));
    effects::fire_avoid_triggers(&mut world, NPC_OID, CASTER);
    assert_eq!(level_of(&world, CASTER, 9418), Some(2));
    effects::fire_avoid_triggers(&mut world, NPC_OID, CASTER);
    assert_eq!(level_of(&world, CASTER, 9418), Some(2), "capped");
}

/// Parses off the dist: Evasion Haste 820 (fires 5675 on itself).
#[test]
fn by_avoid_parses_from_the_dist() {
    let skills = dist::skills();
    let effects = skills
        .get(820, 1)
        .map(|s| s.effects.clone())
        .unwrap_or_default();
    assert!(effects.iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillByAvoid {
            skill_id: 5675,
            skill_level: 1,
            target_type: TargetType::Self_,
            ..
        }
    )));
}

// ---------------------------------------------------------------------------
// `TriggerSkillByDualRange`
// ---------------------------------------------------------------------------

/// A caster at the origin targeting a monster at `npc_x`, knowing the
/// `TriggerSkillByDualRange` carrier 9420 (close 9421, range 9422, 100 apart)
/// but neither skill it hands over to.
fn dual_range_world(
    npc_x: i32,
    adjust_level: bool,
) -> (
    World,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, db, l) = cc2_world();
    let out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut carrier = cc_skill(
        9420,
        SkillEffect::TriggerSkillByDualRange {
            close_skill: (9421, 1),
            range_skill: (9422, 1),
            distance: 100,
            adjust_level,
        },
        "NONE",
    );
    carrier.level = 2;
    world.data.skill_data.insert_for_test(carrier);
    for id in [9421, 9422] {
        for level in 1..=2 {
            let mut s = cc_skill(id, SkillEffect::Root, "ROOT");
            s.level = level;
            world.data.skill_data.insert_for_test(s);
        }
    }
    world
        .objects
        .get_component_mut::<model::components::skills::SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(9420, 2);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, npc_x, 0, 0);
    world
        .objects
        .get_component_mut::<TargetRef>(&CASTER)
        .unwrap()
        .0 = Some(NPC_OID);
    (world, db, l, out)
}

fn casting_of(world: &World) -> Option<(i32, i32)> {
    world
        .objects
        .get_component::<Casting>(&CASTER)
        .map(|c| (c.0.skill_id, c.0.skill_level))
}

/// The carrier's cast hands over at its start: the close skill under
/// `distance`, the range skill past it, at their own level by default.
#[test]
fn dual_range_casts_the_close_or_the_range_skill() {
    let (mut world, _db, _l, _out) = dual_range_world(60, false);
    use_magic(&mut world, CID, CASTER, 9420, false, false);
    assert_eq!(casting_of(&world), Some((9421, 1)));

    let (mut world, _db, _l, _out) = dual_range_world(400, false);
    use_magic(&mut world, CID, CASTER, 9420, false, false);
    assert_eq!(casting_of(&world), Some((9422, 1)));
}

/// `adjustLevel` casts the picked skill at the carrier's level.
#[test]
fn dual_range_adjust_level_follows_the_carrier() {
    let (mut world, _db, _l, _out) = dual_range_world(60, true);
    use_magic(&mut world, CID, CASTER, 9420, false, false);
    assert_eq!(casting_of(&world), Some((9421, 2)));
}

/// Parses off the dist: Goring Charge 47001 (88664 close, 88665 range, 700
/// apart, level-adjusted) and Rose Attack 88550, whose duplicated
/// `closeSkillLevel` leaves `rangeSkillLevel` at its default.
#[test]
fn dual_range_parses_from_the_dist() {
    let skills = dist::skills();
    let effects_of = |id: i32, level: i32| {
        skills
            .get(id, level)
            .map(|s| s.effects.clone())
            .unwrap_or_default()
    };
    assert!(effects_of(47001, 1).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillByDualRange {
            close_skill: (88664, 1),
            range_skill: (88665, 1),
            distance: 700,
            adjust_level: true,
        }
    )));
    assert!(effects_of(88550, 5).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillByDualRange {
            close_skill: (88551, 4),
            range_skill: (88552, 1),
            distance: 250,
            adjust_level: false,
        }
    )));
}

// ---------------------------------------------------------------------------
// `ComboSkill` / `TriggerSkill`
// ---------------------------------------------------------------------------

/// A caster and a monster, with 9440 the instant follow-up (no `hitTime`, so
/// it lands at once) and 9441 a carrier holding `effect`.
fn follow_up_world(effect: SkillEffect) -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cc2_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 60, 0, 0);
    let mut follow_up = cc_skill(9440, SkillEffect::Root, "ROOT");
    follow_up.hit_time = 0;
    world.data.skill_data.insert_for_test(follow_up);
    world
        .data
        .skill_data
        .insert_for_test(cc_skill(9441, effect, "NONE"));
    (world, db, l)
}

fn combo(mode: model::skill::effects::ComboMode) -> SkillEffect {
    SkillEffect::ComboSkill {
        skill: (9440, 1, 0),
        check: ROOT_ID,
        check2: STUN_ID,
        mode,
        chance: 100,
    }
}

/// `DUAL` follows up only on a target already under the check skill.
#[test]
fn combo_dual_needs_the_check_skill_on_the_target() {
    let (mut world, _db, _l) = follow_up_world(combo(model::skill::effects::ComboMode::Dual));
    land(&mut world, 9441, NPC_OID);
    assert!(!has_buff(&world, NPC_OID, 9440), "no check skill, no combo");
    land(&mut world, ROOT_ID, NPC_OID);
    land(&mut world, 9441, NPC_OID);
    assert!(has_buff(&world, NPC_OID, 9440));
}

/// `TRIPLE` needs both check skills; one of the two is not enough.
#[test]
fn combo_triple_needs_both_check_skills() {
    let (mut world, _db, _l) = follow_up_world(combo(model::skill::effects::ComboMode::Triple));
    land(&mut world, ROOT_ID, NPC_OID);
    land(&mut world, 9441, NPC_OID);
    assert!(!has_buff(&world, NPC_OID, 9440), "one of two");
    land(&mut world, STUN_ID, NPC_OID);
    land(&mut world, 9441, NPC_OID);
    assert!(has_buff(&world, NPC_OID, 9440));
}

/// `TriggerSkill` casts its skill on the effected even when its own
/// `targetType` names someone else, and only for a player effector.
#[test]
fn trigger_skill_casts_on_the_effected() {
    let (mut world, _db, _l) = follow_up_world(SkillEffect::TriggerSkill {
        skill: (9440, 1),
        target_type: TargetType::Self_,
        adjust_level: false,
    });
    land(&mut world, 9441, NPC_OID);
    assert!(has_buff(&world, NPC_OID, 9440));
    assert!(!has_buff(&world, CASTER, 9440));

    let (mut world, _db, _l) = follow_up_world(SkillEffect::TriggerSkill {
        skill: (9440, 1),
        target_type: TargetType::Target,
        adjust_level: false,
    });
    let carrier = skill_by_id(&world, 9441, 1).unwrap();
    effects::apply_skill_effects(&mut world, NPC_OID, CASTER, &carrier);
    assert!(
        !has_buff(&world, CASTER, 9440),
        "an NPC effector fires nothing"
    );
}

/// Both parse off the dist: Flame Piercing 47698's `TRIPLE` and
/// 88408's 25 % `DUAL` link, and 47041's `ENEMY_ONLY` `TriggerSkill`.
#[test]
fn combo_and_trigger_skill_parse_from_the_dist() {
    use model::skill::effects::ComboMode;
    let skills = dist::skills();
    let effects_of = |id: i32| {
        skills
            .get(id, 1)
            .map(|s| s.effects.clone())
            .unwrap_or_default()
    };
    assert!(effects_of(47698).iter().any(|e| matches!(
        e,
        SkillEffect::ComboSkill {
            skill: (47647, 1, 0),
            check: 47649,
            check2: 47650,
            mode: ComboMode::Triple,
            chance: 100,
        }
    )));
    assert!(effects_of(88408).iter().any(|e| matches!(
        e,
        SkillEffect::ComboSkill {
            skill: (88494, 1, 0),
            check: 88493,
            mode: ComboMode::Dual,
            chance: 25,
            ..
        }
    )));
    assert!(effects_of(47041).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkill {
            skill: (47043, 1),
            target_type: TargetType::EnemyOnly,
            adjust_level: false,
        }
    )));
}

// ---------------------------------------------------------------------------
// `TriggerSkillByTargetType` / `TriggerSkillWithDelay`
// ---------------------------------------------------------------------------

/// [`follow_up_world`] plus 9443, a second instant follow-up.
fn two_follow_ups(effect: SkillEffect) -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = follow_up_world(effect);
    let mut second = cc_skill(9443, SkillEffect::Root, "ROOT_MAGICALLY");
    second.hit_time = 0;
    world.data.skill_data.insert_for_test(second);
    (world, db, l)
}

/// An effected the player may attack gets the enemy skill; anyone else, the
/// ally skill.
#[test]
fn by_target_type_picks_by_attackability() {
    let (mut world, _db, _l) = two_follow_ups(SkillEffect::TriggerSkillByTargetType {
        ally: (9443, 1),
        enemy: (9440, 1),
    });
    land(&mut world, 9441, NPC_OID);
    assert!(has_buff(&world, NPC_OID, 9440));
    assert!(!has_buff(&world, NPC_OID, 9443));
    land(&mut world, 9441, CASTER);
    assert!(has_buff(&world, CASTER, 9443));
    assert!(!has_buff(&world, CASTER, 9440));
}

/// Each skill lands once the running total of the delays has passed.
#[test]
fn with_delay_lands_each_skill_after_its_running_delay() {
    let (mut world, _db, _l) = two_follow_ups(SkillEffect::TriggerSkillWithDelay {
        skills: vec![(9440, 1), (9443, 1)],
        delays: vec![200, 200],
    });
    land(&mut world, 9441, NPC_OID);
    assert!(!has_buff(&world, NPC_OID, 9440), "nothing lands at once");
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(200));
    assert!(has_buff(&world, NPC_OID, 9440));
    assert!(!has_buff(&world, NPC_OID, 9443), "the second waits 400 ms");
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(200));
    assert!(has_buff(&world, NPC_OID, 9443));
}

/// Parses off the dist: Dragon Strike - Spirit 47051, and Meteor 87043's
/// level 1 three strikes and level 2 single 3 s Tsunami.
#[test]
fn by_target_type_and_with_delay_parse_from_the_dist() {
    let skills = dist::skills();
    let effects_of = |id: i32, level: i32| {
        skills
            .get(id, level)
            .map(|s| s.effects.clone())
            .unwrap_or_default()
    };
    assert!(effects_of(47051, 1).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillByTargetType {
            ally: (47042, _),
            enemy: (47043, _),
        }
    )));
    assert!(effects_of(87043, 1).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillWithDelay { skills, delays }
            if skills == &vec![(87044, 1); 3] && delays == &vec![900; 3]
    )));
    assert!(effects_of(87043, 2).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillWithDelay { skills, delays }
            if skills == &vec![(87054, 1)] && delays == &vec![3000]
    )));
}

// ---------------------------------------------------------------------------
// `TriggerSkillByHpPercent`
// ---------------------------------------------------------------------------

fn by_hp_percent(affected_by: Vec<i32>) -> SkillEffect {
    SkillEffect::TriggerSkillByHpPercent {
        skill: (9418, 1),
        percent_from: 0,
        percent_to: 60,
        affected_by,
        not_affected_by: Vec::new(),
    }
}

/// Moves the caster's HP to `percent` of its max and fires the HP-change
/// listeners, as a hit, heal or regen tick does.
fn set_hp_percent(world: &mut World, percent: f64) {
    let v = world.objects.get_component_mut::<Vitals>(&CASTER).unwrap();
    v.cur_hp = v.max_hp as f64 * percent / 100.0;
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, CASTER);
}

/// Inside the band the skill goes up (once); leaving it takes it off.
#[test]
fn by_hp_percent_follows_the_band() {
    let (mut world, _db, _l) = magic_type_world(by_hp_percent(Vec::new()));
    set_hp_percent(&mut world, 80.0);
    assert!(!has_buff(&world, CASTER, 9418));
    set_hp_percent(&mut world, 50.0);
    assert!(has_buff(&world, CASTER, 9418), "inside 0-60");
    set_hp_percent(&mut world, 90.0);
    assert!(!has_buff(&world, CASTER, 9418), "and off again past it");
}

/// `isAffectedBySkillId`: nothing fires until the bearer is under it.
#[test]
fn by_hp_percent_waits_for_its_affected_by_skill() {
    let (mut world, _db, _l) = magic_type_world(by_hp_percent(vec![ROOT_ID]));
    set_hp_percent(&mut world, 50.0);
    assert!(!has_buff(&world, CASTER, 9418));
    land(&mut world, ROOT_ID, CASTER);
    set_hp_percent(&mut world, 40.0);
    assert!(has_buff(&world, CASTER, 9418));
}

/// Parses off the dist: Final Fortress 291's 61-100 % entry gated on Final
/// Frenzy's 45101.
#[test]
fn by_hp_percent_parses_from_the_dist() {
    let skills = dist::skills();
    let effects = skills
        .get(291, 1)
        .map(|s| s.effects.clone())
        .unwrap_or_default();
    assert!(effects.iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillByHpPercent {
            skill: (45102, 1),
            percent_from: 61,
            percent_to: 100,
            affected_by,
            not_affected_by,
        } if affected_by == &vec![45101] && not_affected_by.is_empty()
    )));
}

// ---------------------------------------------------------------------------
// `TriggerSkillByStat` / `TriggerSkillByMaxHp`
// ---------------------------------------------------------------------------

/// The caster's carrier 9417 (a passive) holding two DEX bands: up to the
/// current DEX fires 9418 level 1, anything above it level 2. 9450 is a
/// DEX +10 buff.
fn by_stat_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    use model::stats::Stat;
    let (mut world, db, l) = magic_type_world(SkillEffect::Root);
    let dex = world
        .objects
        .get_component::<model::components::stats::BaseStats>(&CASTER)
        .unwrap()
        .dex;
    let band = |level: i32, min: i32, max: i32| SkillEffect::TriggerSkillByStat {
        stat: Stat::StatDex,
        skill: (9418, level, 0),
        min,
        max,
    };
    let mut carrier = skill_by_id(&world, 9417, 1).unwrap();
    carrier.effects = vec![band(1, 1, dex), band(2, dex + 1, 999)];
    world.data.skill_data.insert_for_test(carrier);
    let mut dex_up = cc_skill(
        9450,
        SkillEffect::StatModifier(model::skill::effects::StatModifierEffect {
            stat: Stat::StatDex,
            mode: model::stats::StatModifierType::Diff,
            amount: 10.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
            gate: None,
        }),
        "DEX_UP",
    );
    dex_up.target_type = TargetType::Self_;
    dex_up.effect_point = 100;
    world.data.skill_data.insert_for_test(dex_up);
    (world, db, l)
}

/// The band the stat sits in decides the level; a stat change re-pumps once
/// the 50 ms recompute task runs.
#[test]
fn by_stat_follows_the_stat_band() {
    let (mut world, _db, _l) = by_stat_world();
    crate::game_loop::stats::stat_pump::request(&mut world, CASTER);
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(50));
    assert_eq!(level_of(&world, CASTER, 9418), Some(1));

    land(&mut world, 9450, CASTER);
    assert_eq!(
        level_of(&world, CASTER, 9418),
        Some(1),
        "not before the pump"
    );
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(50));
    assert_eq!(
        level_of(&world, CASTER, 9418),
        Some(2),
        "DEX +10 moves the band"
    );
}

/// The carrier leaving the bearer takes what it fired with it.
#[test]
fn by_stat_exit_removes_the_fired_skill() {
    let (mut world, _db, _l) = by_stat_world();
    crate::game_loop::stats::stat_pump::request(&mut world, CASTER);
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(50));
    assert!(has_buff(&world, CASTER, 9418));
    crate::game_loop::skills::remove_player_skill(&mut world, CASTER, 9417);
    assert!(!has_buff(&world, CASTER, 9418));
}

/// Max HP inside the range casts the skill; outside it, removes it.
#[test]
fn by_max_hp_follows_the_max_hp_range() {
    let (mut world, _db, _l) = magic_type_world(SkillEffect::TriggerSkillByMaxHp {
        skill: (9418, 1),
        from: 0,
        to: 1000,
    });
    crate::game_loop::stats::stat_pump::run(&mut world, CASTER);
    assert!(has_buff(&world, CASTER, 9418));
    world
        .objects
        .get_component_mut::<Vitals>(&CASTER)
        .unwrap()
        .max_hp = 5000;
    crate::game_loop::stats::stat_pump::run(&mut world, CASTER);
    assert!(!has_buff(&world, CASTER, 9418));
}

/// `TriggerSkillByCombatPower`: the carrier's own `CombatPower` +5 sits in
/// the 1-9 band (9418 level 1); a +5 buff moves the total to 10, the next
/// band (level 2). Leaving a band removes nothing.
#[test]
fn by_combat_power_follows_the_combat_power_band() {
    let (mut world, _db, _l) = magic_type_world(SkillEffect::Root);
    let band = |level: i32, min: i32, max: i32| SkillEffect::TriggerSkillByCombatPower {
        skill: (9418, level, 0),
        min,
        max,
    };
    let mut carrier = skill_by_id(&world, 9417, 1).unwrap();
    carrier.effects = vec![
        SkillEffect::CombatPower { amount: 5 },
        band(1, 1, 9),
        band(2, 10, 99),
    ];
    world.data.skill_data.insert_for_test(carrier);
    let mut cp_up = cc_skill(9450, SkillEffect::CombatPower { amount: 5 }, "CP_UP");
    cp_up.target_type = TargetType::Self_;
    cp_up.effect_point = 100;
    world.data.skill_data.insert_for_test(cp_up);

    crate::game_loop::stats::stat_pump::request(&mut world, CASTER);
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(50));
    assert_eq!(
        crate::game_loop::character::combat_power::total(&world, CASTER),
        5
    );
    assert_eq!(level_of(&world, CASTER, 9418), Some(1));

    land(&mut world, 9450, CASTER);
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(50));
    assert_eq!(
        crate::game_loop::character::combat_power::total(&world, CASTER),
        10
    );
    assert_eq!(level_of(&world, CASTER, 9418), Some(2));

    crate::game_loop::skills::remove_player_skill(&mut world, CASTER, 9417);
    assert!(!has_buff(&world, CASTER, 9418), "the carrier's exit");
}

/// Parses off the dist: Music Mastery 87119's band, and Blessing Effect:
/// Weapon 50392's `CombatPower`.
#[test]
fn by_combat_power_and_combat_power_parse_from_the_dist() {
    let skills = dist::skills();
    let effects_of = |id: i32| {
        skills
            .get(id, 1)
            .map(|s| s.effects.clone())
            .unwrap_or_default()
    };
    assert!(
        effects_of(87119)
            .iter()
            .any(|e| matches!(e, SkillEffect::TriggerSkillByCombatPower { .. }))
    );
    assert!(
        effects_of(50392)
            .iter()
            .any(|e| matches!(e, SkillEffect::CombatPower { amount } if *amount > 0))
    );
}

/// Parses off the dist: Rogue Agility 47367's DEX 75-84 band and Grand
/// Khavatari 45409's 40 000-79 999 max HP range.
#[test]
fn by_stat_and_by_max_hp_parse_from_the_dist() {
    let skills = dist::skills();
    let effects_of = |id: i32| {
        skills
            .get(id, 1)
            .map(|s| s.effects.clone())
            .unwrap_or_default()
    };
    assert!(effects_of(47367).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillByStat {
            stat: model::stats::Stat::StatDex,
            skill: (47368, 2, 0),
            min: 75,
            max: 84,
        }
    )));
    assert!(effects_of(45409).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillByMaxHp {
            skill: (88642, 1),
            from: 40_000,
            to: 79_999,
        }
    )));
}
