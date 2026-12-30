//! Skills around a summon: targeting one, buffing it and keeping those buffs
//! across a relog, sharing the owner's buffs, the action buttons a servitor
//! casts from, NPC reuse, fear, and the community-board pet buffer.

use super::*;

// ---------------------------------------------------------------------------
// Follow / attack (slice 2)
// ---------------------------------------------------------------------------

/// `targethandlers/Summon.java` through a whole cast: Servitor Heal reaches
/// the caster's own servitor whatever is selected, and never the caster.
#[test]
fn a_summon_target_skill_reaches_the_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let _bystander = ingame_caster(&mut world, 2, OWNER + 1, 50, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    for oid in [OWNER, OWNER + 1, servitor] {
        world
            .objects
            .get_component_mut::<Vitals>(&oid)
            .unwrap()
            .cur_hp = 10.0;
    }
    let skill = Skill {
        id: 1127,
        level: 1,
        operate_type: data::model::skill::target::OperateType::Active,
        target_type: TargetType::Summon,
        effect_point: 100,
        cast_range: 400,
        effect_range: 900,
        effects: vec![SkillEffect::Heal { power: 100.0 }],
        ..Default::default()
    };
    learn_skill(&mut world, OWNER, &skill);
    world
        .objects
        .add_components(&OWNER, TargetRef(Some(OWNER + 1)));

    handle_request_magic_skill_use(&mut world, CID, &magic_skill_use_body(1127, false));
    advance_ticks(&mut world, 30);

    // Regeneration may add a little to either player; the heal is worth 100.
    assert!(hp(&world, servitor) > 50.0, "the servitor was healed");
    assert!(hp(&world, OWNER) < 50.0, "not the caster");
    assert!(hp(&world, OWNER + 1) < 50.0, "nor the selected player");
}

/// Target resolution picks the caster's own servitor without needing it
/// selected — Java's handler ignores the current target entirely.
#[test]
fn summon_targeting_finds_the_casters_own_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    add_test_npc(&mut world, FOE, 20001, "Monster", 5, 50, 0, 0);
    let skill = Skill {
        id: 1127,
        level: 1,
        target_type: TargetType::Summon,
        ..Default::default()
    };

    let caster = world.objects.get_component::<Player>(&OWNER).unwrap();
    let pos = *world.objects.get_component::<Position>(&OWNER).unwrap();
    for selected in [None, Some(FOE), Some(OWNER)] {
        assert_eq!(
            crate::game_loop::skills::cast::resolve_cast_target(
                &world, caster, &pos, selected, &skill, false, false
            ),
            Ok(servitor),
            "with {selected:?} selected"
        );
    }
}

// ---------------------------------------------------------------------------
// Summon buff visibility (slice 20)
// ---------------------------------------------------------------------------

/// Buffing a servitor must change its stats server-side. This is the
/// end-to-end check slice 19 did not make: it proved a *heal* lands, not that
/// a **stat buff** actually moves the servitor's numbers.
#[test]
fn a_stat_buff_on_a_servitor_changes_its_stats() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    let before = world
        .objects
        .get_component::<Speeds>(&servitor)
        .unwrap()
        .run_spd;

    let skill = servitor_wind_walk(1200);
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_continuous_effects(&mut world, OWNER, servitor, &skill, None);

    let after = world
        .objects
        .get_component::<Speeds>(&servitor)
        .unwrap()
        .run_spd;
    assert!(
        after > before,
        "the servitor actually got faster ({before} → {after})"
    );
}

/// The buff's stat change must reach the **client**, not just the server:
/// `PetInfo` carries the summon's speeds, so the owner gets a fresh one.
/// Without this Servitor Haste and Wind Walk look like no-ops.
#[test]
fn buffing_a_servitor_refreshes_its_client_info() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    while rx.try_recv().is_ok() {} // drain the summon packets

    let skill = servitor_wind_walk(1200);
    effects::apply_continuous_effects(&mut world, OWNER, servitor, &skill, None);

    // `PetInfo` is 0xB2 — the packet that carries the summon's speeds.
    let mut saw_pet_info = false;
    while let Ok(pkt) = rx.try_recv() {
        if pkt.first() == Some(&0xB2) {
            saw_pet_info = true;
        }
    }
    assert!(
        saw_pet_info,
        "the owner was told its servitor's stats changed"
    );
}

// ---------------------------------------------------------------------------
// Summon PvP flagging (slice 21)
// ---------------------------------------------------------------------------

/// NPC skill cooldowns must actually apply: recorded, and then **blocking** the
/// re-cast. `set_skill_reuse` writes through `if let Some(Reuses)` — a **silent
/// no-op** when the component is absent — and the check in `npc_cast` treats
/// absence as "ready", so an NPC never given the component would re-cast as
/// fast as its AI loop allows.
#[test]
fn an_npc_skill_on_cooldown_cannot_be_recast() {
    let (mut world, _db, _l) = servitor_world();
    add_test_npc(&mut world, FOE, PANTHER + 1, "Monster", 20, 60, 0, 0);
    // Enough MP that the cooldown is the only thing that can refuse it.
    {
        let v = world.objects.get_component_mut::<Vitals>(&FOE).unwrap();
        v.max_mp = 1000;
        v.cur_mp = 1000.0;
    }
    let skill = Skill {
        id: 4049,
        level: 1,
        reuse_delay: 10_000,
        ..Default::default()
    };

    assert!(
        crate::game_loop::npc::cast::check_use_conditions_for_test(&world, FOE, &skill),
        "ready before the first cast"
    );
    set_skill_reuse(&mut world, FOE, &skill);
    assert!(
        !crate::game_loop::npc::cast::check_use_conditions_for_test(&world, FOE, &skill),
        "refused while on cooldown"
    );

    world.tick += 10_000 / 100 + 1; // past the 10 s reuse
    assert!(
        crate::game_loop::npc::cast::check_use_conditions_for_test(&world, FOE, &skill),
        "ready again once it expires"
    );
}

// ---------------------------------------------------------------------------
// Pet equipment (slice 25)
// ---------------------------------------------------------------------------

/// A skill the player no longer knows (a subclass change between sessions)
/// restores nothing, and the row is consumed so it is not retried every login.
#[test]
fn an_unlearned_summon_skill_restores_nothing_and_is_not_retried() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    on_owner_leave_world(&mut world, OWNER);
    // The owner never had the skill in their book.

    crate::game_loop::servitor::restore_servitor_on_login(&mut world, OWNER);
    assert!(first_servitor(&world, OWNER).is_none(), "nothing restored");
    assert!(
        world
            .objects
            .get_component::<model::components::summons::PlayerSummons>(&OWNER)
            .unwrap()
            .0
            .is_empty(),
        "and the row was consumed rather than retried forever"
    );
}

/// A Summoner's investment in buffing their servitor survives a relog — Java
/// keeps `character_summon_skills_save` for exactly this. Slice 27 brought the
/// servitor back but dropped everything cast on it.
#[test]
fn a_servitors_buffs_survive_a_relog() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let summon_skill = 1111;
    teach_summon_skill(&mut world, summon_skill);

    let buff = servitor_wind_walk(1200);
    world.data.skill_data.insert_for_test(buff.clone());

    let servitor = summon_servitor(&mut world, OWNER, PANTHER, summon_skill, 1200, 0, 0).unwrap();
    effects::apply_continuous_effects(&mut world, OWNER, servitor, &buff, None);
    let buffed_speed = world
        .objects
        .get_component::<Speeds>(&servitor)
        .unwrap()
        .run_spd;

    on_owner_leave_world(&mut world, OWNER);
    // `storeEffect(true)` at the logout unsummon, keyed by the owner's class
    // index and the summoning skill.
    let saved = world
        .objects
        .get_component::<model::components::summons::StoredSummonEffects>(&OWNER)
        .unwrap()
        .0
        .servitors
        .get(&(0, summon_skill))
        .cloned()
        .unwrap();
    assert_eq!(saved.len(), 1, "the servitor's buff was captured");
    assert!(saved[0].remaining_time_secs > 0, "with time left on it");

    crate::game_loop::servitor::restore_servitor_on_login(&mut world, OWNER);
    let back = first_servitor(&world, OWNER).expect("servitor restored");
    assert_eq!(
        world
            .objects
            .get_component::<Speeds>(&back)
            .unwrap()
            .run_spd,
        buffed_speed,
        "and it came back still buffed"
    );
}

/// The owner presses one of the summon's action-bar buttons and the
/// **servitor** casts it. 105 `ServitorSkillUse` rows ship in `ActionData.xml`;
/// the port handled only hold/attack/stop, so every one of them was dead.
#[test]
fn a_servitor_casts_the_skill_its_action_button_names() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    const ACTION: i32 = 1000;
    const SKILL: i32 = 4079;
    world
        .data
        .action_data
        .insert_servitor_skill_for_test(ACTION, SKILL);

    // Give the servitor template the skill, and register it.
    give_panther_skill(&mut world, SKILL);
    world.data.skill_data.insert_for_test(Skill {
        id: SKILL,
        effects: vec![SkillEffect::Heal { power: 100.0 }],
        ..Default::default()
    });

    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    world
        .objects
        .get_component_mut::<Vitals>(&servitor)
        .unwrap()
        .cur_hp = 10.0;

    let s = first_servitor(&world, OWNER).unwrap();
    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, false);
    // `start_cast` schedules the finish; run the scheduler out to land it.
    for _ in 0..40 {
        advance_ticks(&mut world, 1);
    }

    assert!(
        world
            .objects
            .get_component::<Vitals>(&servitor)
            .unwrap()
            .cur_hp
            > 10.0,
        "the servitor cast its own heal"
    );
}

/// `OWNER_PET` aims at the **owner**, whatever they have selected.
///
/// Java writes this out by hand ahead of target resolution (`Summon.useMagic`:
/// `if (targetType == OWNER_PET) target = _owner`). The port collapsed the type
/// into `TargetType::Other`, which took the owner's *current selection*
/// instead — so Master Recharge (4025), the skill every Baby Kookaburra
/// carries, recharged whatever mob its owner had clicked, and refused with
/// "invalid target" when they had clicked nothing.
#[test]
fn an_owner_pet_skill_targets_the_owner_not_their_selection() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    const SKILL: i32 = 4025;
    give_panther_skill(&mut world, SKILL);
    world.data.skill_data.insert_for_test(Skill {
        id: SKILL,
        level: 1,
        name: "Master Recharge".into(),
        target_type: TargetType::OwnerPet,
        cast_range: 400,
        effect_range: 900,
        effects: vec![SkillEffect::ManaHeal { power: 50.0 }],
        ..Default::default()
    });
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();

    // The owner is short on MP and — the part that used to break it — has
    // something else entirely selected.
    world
        .objects
        .get_component_mut::<Vitals>(&OWNER)
        .unwrap()
        .cur_mp = 1.0;
    let before = world
        .objects
        .get_component::<Vitals>(&OWNER)
        .unwrap()
        .cur_mp;
    world
        .objects
        .add_components(&OWNER, TargetRef(Some(servitor)));

    let s = first_servitor(&world, OWNER).unwrap();
    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, false);
    for _ in 0..40 {
        advance_ticks(&mut world, 1);
    }

    assert!(
        world
            .objects
            .get_component::<Vitals>(&OWNER)
            .unwrap()
            .cur_mp
            > before,
        "the owner was recharged, not the selected target"
    );
}

/// **A summon may only use skills it actually has.** `ActionData.xml` binds
/// buttons for every summon in the game, so most rows name a skill this
/// particular servitor has never had — casting one anyway would let any summon
/// borrow another's abilities.
#[test]
fn a_servitor_refuses_a_skill_it_does_not_have() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    const SKILL: i32 = 4079;
    world.data.skill_data.insert_for_test(Skill {
        id: SKILL,
        effects: vec![SkillEffect::Heal { power: 100.0 }],
        ..Default::default()
    });
    // The Panther template is left without the skill.
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    world
        .objects
        .get_component_mut::<Vitals>(&servitor)
        .unwrap()
        .cur_hp = 10.0;

    let s = first_servitor(&world, OWNER).unwrap();
    crate::game_loop::servitor::use_servitor_skill(&mut world, OWNER, s, SKILL, false, false);
    for _ in 0..40 {
        advance_ticks(&mut world, 1);
    }

    assert_eq!(
        world
            .objects
            .get_component::<Vitals>(&servitor)
            .unwrap()
            .cur_hp,
        10.0,
        "nothing was cast"
    );
}

/// `ActionData.xml`'s `handler`/`option` pair binds an action button to a
/// servitor's skill or to a pet's, never to both; the skill leads back to its
/// button (`getSkillActionId`), `-1` for one no button casts.
#[test]
fn an_action_row_binds_the_skill_its_handler_names() {
    let rows = r#"<list>
        <action id="70" handler="ServitorSkillUse" option="9701" />
        <action id="71" handler="PetSkillUse" option="9702" />
        <action id="72" handler="SocialAction" option="9703" />
        <action id="73" handler="ServitorSkillUse" />
    </list>"#;
    let data = crate::game_loop::tests::starting_gear_tests::with_datapack_files(
        &[(data::action_data::ACTION_DATA_FILE, rows)],
        data::ActionData::load_from,
    );
    let bound = |action| (data.servitor_skill(action), data.pet_skill(action));
    assert_eq!(bound(70), (Some(9701), None));
    assert_eq!(bound(71), (None, Some(9702)));
    assert_eq!(bound(72), (None, None), "another handler's option");
    assert_eq!(bound(73), (Some(0), None), "a missing option is 0");
    assert_eq!(bound(74), (None, None), "no such row");
    let buttons = [9701, 9702, 9703].map(|skill| data.skill_action_id(skill));
    assert_eq!(buttons, [70, 71, -1]);
}

// ---------------------------------------------------------------------------
// Summon spiritshots (slice 30)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Fear on a summon (Java Fear.canStart's isSummon leg)
// ---------------------------------------------------------------------------

/// **A servitor can be feared** (Java `Fear.canStart`'s `isSummon()` leg) even
/// though its NPC type isn't Attackable; a plain non-attackable NPC is not.
#[test]
fn a_servitor_can_be_feared() {
    use data::model::components::space::{Movement, Position};
    use data::model::skill::effects::SkillEffect;
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 100, 200);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).expect("summoned");
    // Put the servitor east of the owner so the fear shove has a clear bearing.
    if let Some(p) = world.objects.get_component_mut::<Position>(&servitor) {
        p.x = 500;
    }
    // A non-summon, non-attackable NPC (Folk) as the control.
    add_test_npc(&mut world, 8888, 15000, "Folk", 20, 900, 0, 0);

    // A Fear-only skill (built off the synthetic Might template).
    let mut fear = world.data.skill_data.get(1068, 1).unwrap().clone();
    fear.id = 9600;
    fear.effects = vec![SkillEffect::Fear { ticks: 5 }];
    world.data.skill_data.insert_for_test(fear.clone());

    // The servitor is shoved (fear ran → a Movement order was set).
    effects::apply_skill_effects(&mut world, OWNER, servitor, &fear);
    assert!(
        world.objects.get_component::<Movement>(&servitor).is_some(),
        "the servitor is feared and shoved"
    );

    // The plain non-attackable NPC is not feared.
    effects::apply_skill_effects(&mut world, OWNER, 8888, &fear);
    assert!(
        world.objects.get_component::<Movement>(&8888).is_none(),
        "a non-summon non-attackable NPC is not feared"
    );
}

// --- Pet evolution / exchange / restore (PetManager + Evolve) --------------

/// A buff the owner receives is re-applied to their servitor by
/// `Skill.applyEffects`' sharing branch. Every clause below is Java's.
const SHARED_BUFF: i32 = 9501;

const PRIVATE_BUFF: i32 = 9502;

const SHARED_DEBUFF: i32 = 9503;

fn sharing_skill(id: i32, shared: bool, is_debuff: bool) -> Skill {
    Skill {
        id,
        level: 1,
        name: format!("Share {id}"),
        is_continuous: true,
        abnormal_time: 3600,
        abnormal_level: 1,
        abnormal_type: format!("SHARE_{id}"),
        shared_with_summon: shared,
        is_debuff,
        // A stat pump so the buff is a real continuous entry, not a bare flag.
        effects: vec![SkillEffect::StatModifier(
            model::skill::effects::StatModifierEffect {
                stat: Stat::PhysicalAttack,
                mode: model::stats::StatModifierType::Per,
                amount: 8.0,
                armor_condition: 0,
                weapon_condition: 0,
                qualifier: None,
                two_handed: false,
                hp_percent: 0,
            },
        )],
        ..Default::default()
    }
}

fn sharing_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = servitor_world();
    for (id, shared, debuff) in [
        (SHARED_BUFF, true, false),
        (PRIVATE_BUFF, false, false),
        (SHARED_DEBUFF, true, true),
    ] {
        world
            .data
            .skill_data
            .insert_for_test(sharing_skill(id, shared, debuff));
    }
    (world, db, l)
}

fn land_on(world: &mut World, skill_id: i32, target: i32) {
    let skill = skill_by_id(world, skill_id, 1).unwrap();
    effects::apply_skill_effects(world, target, target, &skill);
}

/// The headline: buffing yourself also buffs your servitor. Without this every
/// summoner's pet fought permanently unbuffed.
#[test]
fn a_buff_on_the_owner_is_shared_with_their_servitor() {
    let (mut world, _db, _l) = sharing_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();

    land_on(&mut world, SHARED_BUFF, OWNER);

    assert_eq!(
        live_buffs(&world, OWNER),
        vec![SHARED_BUFF],
        "owner keeps it"
    );
    assert_eq!(
        live_buffs(&world, servitor),
        vec![SHARED_BUFF],
        "and the servitor receives the same buff"
    );
}

/// `<isSharedWithSummon>false</isSharedWithSummon>` stops at the player.
#[test]
fn a_non_shared_buff_stops_at_the_owner() {
    let (mut world, _db, _l) = sharing_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();

    land_on(&mut world, PRIVATE_BUFF, OWNER);

    assert_eq!(live_buffs(&world, OWNER), vec![PRIVATE_BUFF]);
    assert!(
        live_buffs(&world, servitor).is_empty(),
        "a non-shared buff must not reach the servitor"
    );
}

/// Java's guard is `!_isDebuff`: sharing is a *favour*, so a debuff landing on
/// the owner must not be copied onto their summon as a second victim.
#[test]
fn a_debuff_on_the_owner_is_never_shared() {
    let (mut world, _db, _l) = sharing_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();

    land_on(&mut world, SHARED_DEBUFF, OWNER);

    assert_eq!(live_buffs(&world, OWNER), vec![SHARED_DEBUFF]);
    assert!(
        live_buffs(&world, servitor).is_empty(),
        "a debuff is not shared even when the skill is flagged shared"
    );
}

/// "Support for buff sharing feature including healing herbs": a recovery
/// herb is instant, not a buff, and its heal still reaches the servitor —
/// `applyEffects(effector, s, _isRecoveryHerb, 0)` runs the instant part for
/// it alone.
#[test]
fn a_recovery_herb_heals_the_servitor_too() {
    let (mut world, _db, _l) = sharing_world();
    world.data.skill_data.insert_for_test(Skill {
        id: 9504,
        level: 1,
        name: "Herb 9504".into(),
        shared_with_summon: true,
        is_recovery_herb: true,
        effects: vec![SkillEffect::Heal { power: 100.0 }],
        ..Default::default()
    });
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    let hp = |world: &World| {
        world
            .objects
            .get_component::<Vitals>(&servitor)
            .unwrap()
            .cur_hp
    };
    world
        .objects
        .get_component_mut::<Vitals>(&servitor)
        .unwrap()
        .cur_hp = 1.0;

    land_on(&mut world, 9504, OWNER);
    assert!(hp(&world) > 1.0, "the herb's heal reached the servitor");
}

/// **A pet is not a servitor.** Java shares through `getServitors()`, and `_pet`
/// is a separate field, so a wolf receives nothing. Easy to get wrong here
/// because this port hangs `ServitorOf` on pets too.
#[test]
fn a_pet_does_not_receive_shared_buffs() {
    let (mut world, _db, _l) = sharing_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    let pet = summon_pet(&mut world, OWNER).expect("summoned");

    land_on(&mut world, SHARED_BUFF, OWNER);

    assert_eq!(live_buffs(&world, OWNER), vec![SHARED_BUFF]);
    assert!(
        live_buffs(&world, pet).is_empty(),
        "Java reads getServitors(), which excludes the pet"
    );
}

/// Sharing follows a buff that *landed*: the servitor is not a second roll of
/// the dice, and the chain stops at one hop (the servitor is not a player, so
/// it shares nothing onward).
#[test]
fn sharing_does_not_recurse_past_the_servitor() {
    let (mut world, _db, _l) = sharing_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();

    // Cast straight at the servitor: it is not a player, so nothing is shared
    // back to the owner.
    land_on(&mut world, SHARED_BUFF, servitor);

    assert_eq!(live_buffs(&world, servitor), vec![SHARED_BUFF]);
    assert!(
        live_buffs(&world, OWNER).is_empty(),
        "sharing runs owner → servitor only, never the reverse"
    );
}

// ---------------------------------------------------------------------------
// The active pet's collar (Java `Item.isAvailable` / `ExBuySellList`)
// ---------------------------------------------------------------------------

/// `SUMMON_EXCEPT_MASTER` — the owner's servitor, never the owner, whether the
/// cast is aimed at the owner or at the servitor itself.
#[test]
fn summon_except_master_scope_reaches_the_servitor_and_not_the_owner() {
    use crate::game_loop::skills::affect::targets_affected;
    use data::model::skill::target::AffectScope;

    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let skill = Skill {
        id: 11303,
        level: 1,
        affect_scope: AffectScope::SummonExceptMaster,
        affect_range: 1000,
        ..Default::default()
    };

    assert!(
        targets_affected(&mut world, OWNER, OWNER, &skill).is_empty(),
        "nothing summoned yet"
    );

    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    assert_eq!(
        targets_affected(&mut world, OWNER, OWNER, &skill),
        vec![servitor]
    );
    assert_eq!(
        targets_affected(&mut world, OWNER, servitor, &skill),
        vec![servitor]
    );

    world
        .objects
        .get_component_mut::<Position>(&servitor)
        .unwrap()
        .x += 5000;
    assert!(
        targets_affected(&mut world, OWNER, OWNER, &skill).is_empty(),
        "out of affect_range of the target"
    );
}

// ---------------------------------------------------------------------------
// Servitor Share (`ServitorShare`, the owner's `ABILITY_CHANGE` buff)
// ---------------------------------------------------------------------------

/// While the owner holds a `ServitorShare` its servitors add that fraction of
/// the owner's P. Atk; the owner's own stats don't move, and the share goes
/// with the buff.
#[test]
fn servitor_share_lends_the_owners_stats_to_the_servitor() {
    use data::model::stats::Stat;
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    const SHARE: i32 = 99_201;
    const FRACTION: f64 = 0.3;
    let share = Skill {
        id: SHARE,
        level: 1,
        is_continuous: true,
        abnormal_time: 60,
        abnormal_level: 1,
        // `ability_change_pump` looks the owner's buff up by this type.
        abnormal_type: "ABILITY_CHANGE".into(),
        effects: vec![SkillEffect::ServitorShare {
            shares: vec![(Stat::PhysicalAttack, FRACTION)],
        }],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(share.clone());
    let p_atk = |world: &World, oid| {
        world
            .objects
            .get_component::<data::model::components::stats::CombatStats>(&oid)
            .unwrap()
            .p_atk
    };
    let (owner_before, servitor_before) = (p_atk(&world, OWNER), p_atk(&world, servitor));

    effects::apply_continuous_effects(&mut world, OWNER, OWNER, &share, None);
    assert_eq!(p_atk(&world, OWNER), owner_before);
    let lent = p_atk(&world, servitor) - servitor_before;
    assert!(
        (lent - owner_before * FRACTION).abs() < 1.0,
        "lent {lent} of the owner's {owner_before}"
    );

    // `PlayerStat.onRecalculateStats`: the owner's next recompute carries
    // the servitor along.
    let might = data::model::skill::Skill {
        id: 99_200,
        level: 1,
        is_continuous: true,
        abnormal_time: 60,
        abnormal_level: 1,
        abnormal_type: "PA_UP".into(),
        effects: vec![SkillEffect::StatModifier(
            model::skill::effects::StatModifierEffect {
                stat: Stat::PhysicalAttack,
                mode: model::stats::StatModifierType::Diff,
                amount: 100.0,
                ..Default::default()
            },
        )],
        ..Default::default()
    };
    effects::apply_continuous_effects(&mut world, OWNER, OWNER, &might, None);
    let owner_now = p_atk(&world, OWNER);
    assert!(owner_now > owner_before);
    let lent = p_atk(&world, servitor) - servitor_before;
    assert!(
        (lent - owner_now * FRACTION).abs() < 1.0,
        "lent {lent} of {owner_now}"
    );

    effects::handle_buff_expire(&mut world, OWNER, SHARE);
    assert_eq!(p_atk(&world, servitor), servitor_before);
}
