//! Round 12's summoning, gathering and aggro effects: the hate effects'
//! `isAttackable` gate, `GetAgro`'s clan call, the `AddHate` sign fix,
//! `TargetCancel`'s raid immunity and NPC tail, `Unsummon`'s message,
//! `ConsumeBody`'s own-target check, the SWEEP "earned" message, the
//! instance gate on recalls and `SummonNpc`'s count and `singleInstance`.

use super::*;
use crate::model::npc::{AggroList, NpcAi, NpcIntention};
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::TargetType;
use crate::network::server_packets::sm_ids;

const CASTER: i32 = 3001;
const CID: u32 = 1;
const MOB: i32 = NPC_OID + 40;
const MATE: i32 = NPC_OID + 41;
const FAR_MATE: i32 = NPC_OID + 42;
const ORC_ID: i32 = 47301;

fn skill(id: i32, effect: SkillEffect) -> Skill {
    Skill {
        id,
        level: 1,
        name: format!("R12 {id}"),
        target_type: TargetType::Enemy,
        magic_level: 80,
        effects: vec![effect],
        ..Default::default()
    }
}

fn hate_on(world: &World, npc: i32, target: i32) -> f64 {
    world
        .objects
        .get_component::<AggroList>(&npc)
        .and_then(|a| a.0.get(&target).map(|i| i.hate))
        .unwrap_or(0.0)
}

fn set_hate(world: &mut World, npc: i32, target: i32, hate: f64) {
    world
        .objects
        .get_component_mut::<AggroList>(&npc)
        .unwrap()
        .0
        .entry(target)
        .or_default()
        .hate = hate;
}

fn register(world: &mut World, id: i32, type_name: &str, clans: &[&str], help_range: i32) {
    let mut t = crate::data::npc_data::default_template(id);
    t.type_name = type_name.into();
    t.name = format!("Npc {id}");
    t.level = 5;
    t.base_hp_max = 500.0;
    t.collision_radius = 10.0;
    t.clans = clans.iter().map(|s| s.to_string()).collect();
    t.clan_help_range = help_range;
    world.data.npc_data.insert_for_test(t);
}

/// `AddHate` is `if (!effected.isAttackable()) return`: a Folk NPC keeps an
/// empty aggro list. The port used to write hate onto any NPC.
#[test]
fn add_hate_skips_a_non_attackable_npc() {
    let (mut world, ..) = combat_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    register(&mut world, 47300, "Folk", &[], 0);
    add_test_npc(&mut world, MOB, 47300, "Folk", 5, 100, 0, 0);

    let charm = skill(15, SkillEffect::AddHate { power: 500.0 });
    effects::apply_skill_effects(&mut world, CASTER, MOB, &charm);
    assert_eq!(hate_on(&world, MOB, CASTER), 0.0);
}

/// A negative `AddHate` lowers the caster's hate (Java's double negation
/// raised it — J, fixed), and `reduceHate`'s tail runs: with nobody left to
/// hate, the mob clears its list and goes calm.
#[test]
fn a_negative_add_hate_lowers_the_hate_and_calms_the_mob() {
    let (mut world, ..) = combat_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    register(&mut world, ORC_ID, "Monster", &[], 0);
    add_test_npc(&mut world, MOB, ORC_ID, "Monster", 5, 100, 0, 0);
    set_hate(&mut world, MOB, CASTER, 300.0);
    world
        .objects
        .get_component_mut::<NpcAi>(&MOB)
        .unwrap()
        .intention = NpcIntention::Attack;

    let erase = skill(15, SkillEffect::AddHate { power: -300.0 });
    effects::apply_skill_effects(&mut world, CASTER, MOB, &erase);

    assert!(
        world
            .objects
            .get_component::<AggroList>(&MOB)
            .unwrap()
            .0
            .is_empty(),
        "the list is cleared"
    );
    assert_ne!(
        world
            .objects
            .get_component::<NpcAi>(&MOB)
            .unwrap()
            .intention,
        NpcIntention::Attack,
        "and the mob stops attacking"
    );
}

/// `GetAgro` calls the target's clan: every clan-mate inside the target's
/// `clanHelpRange` takes 200 hate on the caster and attacks; one outside it
/// does not.
#[test]
fn get_agro_calls_clan_mates_in_help_range() {
    let (mut world, ..) = combat_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    register(&mut world, ORC_ID, "Monster", &["ORC"], 300);
    add_test_npc(&mut world, MOB, ORC_ID, "Monster", 5, 100, 0, 0);
    add_test_npc(&mut world, MATE, ORC_ID, "Monster", 5, 250, 0, 0);
    add_test_npc(&mut world, FAR_MATE, ORC_ID, "Monster", 5, 1500, 0, 0);

    let aggression = skill(28, SkillEffect::GetAgro);
    effects::apply_skill_effects(&mut world, CASTER, MOB, &aggression);

    assert!(hate_on(&world, MOB, CASTER) > 0.0, "the target is taunted");
    assert!(hate_on(&world, MATE, CASTER) >= 200.0, "the mate is called");
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&MATE)
            .unwrap()
            .intention,
        NpcIntention::Attack
    );
    assert_eq!(
        hate_on(&world, FAR_MATE, CASTER),
        0.0,
        "one outside the help range is not"
    );
}

/// `TargetCancel` on a monster is `Attackable.setTarget(null)`: the AI
/// target's entry is dropped, and with the list empty the mob goes calm.
#[test]
fn target_cancel_drops_a_mobs_top_hate() {
    let (mut world, ..) = combat_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    register(&mut world, ORC_ID, "Monster", &[], 0);
    add_test_npc(&mut world, MOB, ORC_ID, "Monster", 5, 100, 0, 0);
    set_hate(&mut world, MOB, CASTER, 300.0);
    // The mob is fighting the caster: its AI target.
    world
        .objects
        .get_component_mut::<crate::model::npc::NpcAi>(&MOB)
        .unwrap()
        .target = CASTER;

    let bash = skill(352, SkillEffect::TargetCancel { chance: 100 });
    effects::apply_skill_effects(&mut world, CASTER, MOB, &bash);
    assert_eq!(hate_on(&world, MOB, CASTER), 0.0);
    assert!(
        world
            .objects
            .get_component::<AggroList>(&MOB)
            .unwrap()
            .0
            .is_empty()
    );
}

/// `if (effected.isRaid()) return;` — a raid boss is never shaken off.
#[test]
fn target_cancel_leaves_a_raid_boss_alone() {
    let (mut world, ..) = combat_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    register(&mut world, ORC_ID, "RaidBoss", &[], 0);
    add_test_npc(&mut world, MOB, ORC_ID, "RaidBoss", 5, 100, 0, 0);
    set_hate(&mut world, MOB, CASTER, 300.0);

    let bash = skill(352, SkillEffect::TargetCancel { chance: 100 });
    effects::apply_skill_effects(&mut world, CASTER, MOB, &bash);
    assert_eq!(hate_on(&world, MOB, CASTER), 300.0);
}

const OWNER: i32 = 3002;

/// A servitor out for [`OWNER`].
fn summon_bear(world: &mut World) -> i32 {
    const BEAR: i32 = 47310;
    let mut t = crate::data::npc_data::default_template(BEAR);
    t.type_name = "Servitor".into();
    t.level = 5;
    t.base_hp_max = 400.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    crate::game_loop::servitor::summon_servitor(world, OWNER, BEAR, 1, 1200, 0, 0)
        .expect("summoned")
}

/// `Unsummon` (Erase) on a servitor sends it home and tells the owner
/// "Your servitor has vanished".
#[test]
fn unsummon_tells_the_owner_their_servitor_vanished() {
    let (mut world, ..) = combat_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut owner_rx = ingame_caster(&mut world, 2, OWNER, 50, 0);
    let bear = summon_bear(&mut world);
    drain(&mut owner_rx);

    let erase = skill(1356, SkillEffect::Unsummon { chance: -1 });
    effects::apply_skill_effects(&mut world, CASTER, bear, &erase);

    assert!(crate::game_loop::servitor::servitors_of(&world, OWNER).is_empty());
    assert!(has_sm(
        &drain(&mut owner_rx),
        sm_ids::YOUR_SERVITOR_HAS_VANISHED_YOU_LL_NEED_TO_SUMMON_A_NEW_ONE
    ));
}

/// The hate effects stop at a servitor: it carries an aggro list, but it is
/// no `Attackable`.
#[test]
fn add_hate_skips_a_servitor() {
    let (mut world, ..) = combat_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _o = ingame_caster(&mut world, 2, OWNER, 50, 0);
    let bear = summon_bear(&mut world);

    let charm = skill(15, SkillEffect::AddHate { power: 500.0 });
    effects::apply_skill_effects(&mut world, CASTER, bear, &charm);
    assert_eq!(hate_on(&world, bear, CASTER), 0.0);
}

fn dead_spoiled_mob(world: &mut World) {
    add_test_npc(world, MOB, 40778, "Monster", 5, 50, 0, 0);
    world
        .objects
        .get_component_mut::<Vitals>(&MOB)
        .unwrap()
        .dead = true;
    let npc = world
        .objects
        .get_component_mut::<model::npc::Npc>(&MOB)
        .unwrap();
    npc.spoiler_object_id = CASTER;
    npc.sweep_items = Some(vec![(57, 1)]);
}

/// A solo sweep is `addItem(SWEEP, …)`: "You have earned", not "obtained".
#[test]
fn a_solo_sweep_says_earned() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    dead_spoiled_mob(&mut world);
    drain(&mut rx);

    let sweeper = Skill {
        target_type: TargetType::NpcBody,
        ..skill(42, SkillEffect::Sweeper)
    };
    effects::apply_skill_effects(&mut world, CASTER, MOB, &sweeper);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1));
    assert!(!has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S1_ADENA));
}

/// `ConsumeBody`'s `onStart` takes only the corpse the casting player has
/// selected (Sweeper Festival 444 hits every corpse around, but eats only
/// the targeted one).
#[test]
fn consume_body_takes_only_the_selected_corpse() {
    let (mut world, ..) = combat_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    dead_spoiled_mob(&mut world);

    let eat = Skill {
        target_type: TargetType::NpcBody,
        ..skill(444, SkillEffect::ConsumeBody)
    };
    effects::apply_skill_effects(&mut world, CASTER, MOB, &eat);
    assert!(
        world.objects.has_component::<model::npc::Npc>(&MOB),
        "an unselected corpse stays"
    );

    world
        .objects
        .add_components(&CASTER, model::components::combat::TargetRef(Some(MOB)));
    effects::apply_skill_effects(&mut world, CASTER, MOB, &eat);
    assert!(
        !world.objects.has_component::<model::npc::Npc>(&MOB),
        "the selected one is consumed"
    );
}

/// No dist instance allows player summons, so Summon Friend cast from inside
/// one is refused with "You may not summon from your current location".
#[test]
fn summon_friend_is_refused_from_inside_an_instance() {
    use crate::game_loop::skills::effects::call_pc_player;
    const TARGET: i32 = 3002;
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut trx = ingame_caster(&mut world, 2, TARGET, 3000, 0);
    world
        .objects
        .add_components(&CASTER, model::components::space::InstanceId(7));
    drain(&mut rx);
    drain(&mut trx);

    call_pc_player(&mut world, CASTER, TARGET, 0, 0);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_MAY_NOT_SUMMON_FROM_YOUR_CURRENT_LOCATION
    ));
    assert!(
        drain(&mut trx)
            .iter()
            .all(|p| p[0] != server_packets::opcodes::CONFIRM_DLG),
        "the target is never asked"
    );
}

/// `SummonNpc`: a zero count is refused, and `singleInstance` sends the
/// earlier copy of the same NPC away before the new one spawns.
#[test]
fn summon_npc_refuses_zero_and_keeps_a_single_instance() {
    use crate::game_loop::skills::effects::summon_npc;
    const TOTEM: i32 = 47320;
    let (mut world, ..) = combat_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    register(&mut world, TOTEM, "Npc", &[], 0);
    let cast = skill(9900, SkillEffect::GetAgro);
    let summoned = |world: &World| {
        world
            .objects
            .get_component::<model::components::summons::SummonedNpcs>(&CASTER)
            .map(|s| {
                s.0.iter()
                    .copied()
                    .filter(|o| world.objects.has_component::<model::npc::Npc>(o))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };

    summon_npc(&mut world, CASTER, &cast, TOTEM, 0, 0, false, false);
    assert!(summoned(&world).is_empty(), "a zero count spawns nothing");

    summon_npc(&mut world, CASTER, &cast, TOTEM, 1, 0, true, false);
    let first = summoned(&world);
    assert_eq!(first.len(), 1);
    summon_npc(&mut world, CASTER, &cast, TOTEM, 1, 0, true, false);
    let second = summoned(&world);
    assert_eq!(second.len(), 1, "the earlier copy is gone");
    assert_ne!(first, second);
}
