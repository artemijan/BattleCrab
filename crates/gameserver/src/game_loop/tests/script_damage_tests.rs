//! A script's `npc.reduceCurrentHp(amount, attacker, null)` runs the whole
//! three-argument `Creature.reduceCurrentHp`: the attacker's damage message, the
//! `Summon`/`Doppelganger` received-damage line, a blow each way in the quests
//! that open a fight with one, and an `onAttack` with its own null skill. The
//! Golem Generator's vaccine asks for the caster's target, and `//kill` clears
//! and restores an NPC's invul flag around its blow while `//kill_menu` does
//! not. Deterministic: rolls are seeded, no wall clock is read.

use super::frintezza_tests::invul;
use super::*;
use crate::game_loop::combat::target;
use crate::game_loop::quests::QuestCtx;
use crate::game_loop::testutils::story::{PLAYER, kill, npc_here, ti_world};
use data::model::components::player::AdminFlags;
use data::model::components::social::Quests;
use data::model::npc::{AggroList, NpcAi, NpcIntention};
use network::server_packets::sm_ids;

const Q10709: &str = "Q10709_TheStolenSeed";
const Q10791: &str = "Q10791_TheManOfMystery";
const CONTROL_DEVICE: i32 = 33961;
const REMEMBERED_AKUM: i32 = 27524;
const REMEMBERED_EMBRYO: i32 = 27525;
const SUSPICIOUS_COCOON: i32 = 27536;
const NEEDLE_STAKATO_CAPTAIN: i32 = 27542;
const KAIN: i32 = 33993;
const GOLEM_GENERATOR: i32 = 19296;
const VACCINE: i32 = 9584;
const RATEL: i32 = 27527;
const ATTACKER: i32 = 5201;
const GM: i32 = 5301;
const MOB: i32 = NPC_OID + 5_301;

fn start(world: &mut World, quest: &str, vars: &[(&str, &str)]) {
    let mut quests = Quests::default();
    let qs = quests.0.entry(quest.to_string()).or_default();
    qs.state = model::quest::state::STARTED;
    qs.vars.insert("cond".into(), "1".into());
    for (k, v) in vars {
        qs.vars.insert((*k).into(), (*v).into());
    }
    world.objects.add_components(&PLAYER, quests);
}

fn max_hp(world: &World, oid: i32) -> f64 {
    f64::from(pvit(world, oid).max_hp)
}

fn damage_on(world: &World, npc: i32, from: i32) -> f64 {
    world
        .objects
        .get_component::<AggroList>(&npc)
        .and_then(|a| a.0.get(&from))
        .map_or(0.0, |i| i.damage)
}

/// 10709: Akum and the Embryo open with a point of damage each way — a real
/// blow, so each loses a point of HP before the invul flags go on, and each
/// holds the other's point on its list.
#[test]
fn q10709_the_memory_opens_with_a_blow_each_way() {
    let (mut world, _rx) = ti_world(58);
    start(&mut world, Q10709, &[]);
    give_item(&mut world, PLAYER, 990_001, 39510, 1);
    let device = npc_here(&mut world, CONTROL_DEVICE);
    event(&mut world, device, Q10709, "action");
    let akum = npcs_of(&mut world, REMEMBERED_AKUM)[0];
    let embryo = npcs_of(&mut world, REMEMBERED_EMBRYO)[0];
    assert_eq!(hp(&world, akum), max_hp(&world, akum) - 1.0);
    assert_eq!(hp(&world, embryo), max_hp(&world, embryo) - 1.0);
    assert_eq!(damage_on(&world, akum, embryo), 1.0);
    assert_eq!(damage_on(&world, embryo, akum), 1.0);
    assert!(hate_on(&world, akum, embryo) > 0.0);
    assert!(hate_on(&world, embryo, akum) > 0.0);
}

/// 10791: Kain lands invulnerable and takes the captain's point of damage —
/// no HP lost, the captain on his list — and goes for it once his
/// calm-after-spawn has run out (`FriendlyNpcAI` hears nothing of the blow).
#[test]
fn q10791_kain_takes_the_captains_blow_and_goes_for_it() {
    let (mut world, _rx) = ti_world(65);
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    start(&mut world, Q10791, &[(&SUSPICIOUS_COCOON.to_string(), "4")]);
    kill(&mut world, SUSPICIOUS_COCOON);
    let captain = npcs_of(&mut world, NEEDLE_STAKATO_CAPTAIN)[0];
    let kain = npcs_of(&mut world, KAIN)[0];
    assert_eq!(hp(&world, kain), max_hp(&world, kain));
    assert_eq!(damage_on(&world, kain, captain), 1.0);
    assert!(hate_on(&world, kain, captain) > 0.0);
    let on_captain = |world: &World| {
        world
            .objects
            .get_component::<NpcAi>(&kain)
            .is_some_and(|ai| ai.intention == NpcIntention::Attack && ai.target == captain)
    };
    assert!(!on_captain(&world), "not before his first think");
    let mut went = false;
    for _ in 0..20 {
        // The whole tick: `advance_ticks` runs only due tasks, not the AI.
        advance_world(&mut world, 10);
        if on_captain(&world) {
            went = true;
            break;
        }
    }
    assert!(went, "Kain goes for the captain");
}

/// 753: the vaccine takes half the generator's HP when the generator is the
/// caster's target, whatever the skill struck; not when it is not.
#[test]
fn q753_the_vaccine_asks_for_the_casters_target() {
    let (mut world, _rx) = ti_world(93);
    let generator = npc_here(&mut world, GOLEM_GENERATOR);
    let other = npc_here(&mut world, GOLEM_GENERATOR);
    let full = max_hp(&world, generator);
    target::set_target(&mut world, 1, PLAYER, Some(other));
    game_loop::quests::notify_skill_see(
        &mut world,
        PLAYER,
        generator,
        GOLEM_GENERATOR,
        VACCINE,
        1,
        &[generator],
        false,
    );
    assert_eq!(hp(&world, generator), full);
    target::set_target(&mut world, 1, PLAYER, Some(generator));
    game_loop::quests::notify_skill_see(
        &mut world,
        PLAYER,
        generator,
        GOLEM_GENERATOR,
        VACCINE,
        1,
        &[other],
        false,
    );
    assert!((hp(&world, generator) - full * 0.5).abs() < 1.0);
}

fn ctx(world: &mut World, player: i32) -> QuestCtx<'_> {
    QuestCtx::outside_event(
        world,
        1,
        player,
        Arc::new(crate::scripts::ai::others::combat_npcs::Gordon),
    )
}

/// `attacker.sendDamageMessage(this, null, (int) amount, false, false)`: a
/// player credited with a script's blow hears "$c1 has inflicted $s3 damage
/// on $c2", as from any other hit.
#[test]
fn a_script_hit_tells_the_attacking_player_the_damage() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ATTACKER, 0, 0);
    add_test_npc(&mut world, MOB, 20001, "Monster", 40, 100, 0, 0);
    let start = hp(&world, MOB);
    drain(&mut rx);
    ctx(&mut world, ATTACKER).npc_reduce_current_hp(MOB, 10.0, ATTACKER);
    assert_eq!(hp(&world, MOB), start - 10.0);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::C1_HAS_INFLICTED_S3_DAMAGE_ON_C2
    ));
}

/// `Doppelganger.reduceCurrentHp(damage, attacker, skill)`: a script's blow
/// on a clone tells its summoner what the clone took.
#[test]
fn a_script_hit_on_a_clone_tells_its_summoner() {
    let (mut world, mut owner, _stranger) = super::doppelganger_tests::world();
    let clones = super::doppelganger_tests::clone_attack(&mut world);
    let clone = clones[0];
    drain(&mut owner);
    ctx(&mut world, super::doppelganger_tests::OWNER).npc_reduce_current_hp(
        clone,
        1.0,
        super::doppelganger_tests::MOB,
    );
    assert!(has_sm(
        &drain(&mut owner),
        sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2
    ));
}

/// The call's `onAttack` sees its own null skill, not the skill of the hit a
/// script is answering: `FaeronTrainingGrounds` halves a Ratel only on a skill
/// hit, so a script blow dealt while a skill hit is in flight leaves the
/// Ratel standing. The outer hit's skill is back afterwards.
#[test]
fn a_script_hit_queues_an_on_attack_without_a_skill() {
    let (mut world, _rx) = super::ertheia_newbie_tests::ertheia_world(5, 183);
    let player = super::ertheia_newbie_tests::PLAYER;
    let ratel = super::ertheia_newbie_tests::npc_here(&mut world, RATEL);
    let max = ctx(&mut world, player).npc_max_hp(ratel);
    world.quest_attack_skill = Some(1177);
    ctx(&mut world, player).npc_reduce_current_hp(ratel, max * 0.25, player);
    assert_eq!(world.quest_attack_skill, Some(1177));
    assert!(!game_loop::helpers::is_dead(&world, ratel));
    assert!((hp(&world, ratel) - max * 0.75).abs() < 1e-6);
}

/// `AdminKill`: an invulnerable NPC loses the flag for the blow, dies, and has
/// it back afterwards. `AdminMenu.handleKill` has no such clear: it stands.
#[test]
fn kill_lifts_an_npcs_invul_for_the_blow_and_kill_menu_does_not() {
    for (command, killed) in [("kill", true), ("kill_menu", false)] {
        let (mut world, ..) = admin_world();
        world.data.root = data::DIST_GAME.to_string();
        let _rx = ingame_player_access(&mut world, 1, GM, 100);
        add_test_npc(&mut world, MOB, 20001, "Monster", 40, 1, 2, 3);
        world.objects.add_components(
            &MOB,
            AdminFlags {
                invul: true,
                ..Default::default()
            },
        );
        target::set_target(&mut world, 1, GM, Some(MOB));

        gm(&mut world, 1, command);

        assert_eq!(
            game_loop::helpers::is_dead(&world, MOB),
            killed,
            "//{command}"
        );
        assert!(invul(&world, MOB), "//{command}: the flag afterwards");
    }
}
