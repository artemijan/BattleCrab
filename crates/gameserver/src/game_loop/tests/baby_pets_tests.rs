//! `ai/areas/BeastFarm/BabyPets` and `ai/others/OlyBuffer/OlyBuffer` — the two
//! AI scripts row 13 of the measured-gaps audit found unported.
//!
//! Both were invisible from inside the suite: the baby pets summon and feed and
//! level correctly, they simply never healed anyone, and the Olympiad buffer
//! spawns in every arena instance and did nothing when talked to.

use super::*;

use crate::scripts::ai::areas::beast_farm::baby_pets;
use data::model::components::stats::Vitals;
use data::model::components::summons::PetOf;

const OWNER: i32 = 9901;
const CID: u32 = 1;
/// Baby Buffalo — one of the three `BABY_PETS`.
const BABY_BUFFALO: i32 = 12780;
const BUFFALO_COLLAR: i32 = 6648;

fn baby_pet_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.skill_data = dist::skills_owned();
    world.id_pool = 0x5000_0000..0x5000_0200;
    register_pet(&mut world, BABY_BUFFALO);
    let rx = ingame_player(&mut world, CID, OWNER, 0, 0, 0);
    (world, rx)
}

/// A level-55 pet of species `npc_id`, summoned by the Buffalo's collar.
fn register_pet(world: &mut World, npc_id: i32) {
    let mut t = data::npc_data::default_template(npc_id);
    t.type_name = "Pet".into();
    t.name = format!("Pet {npc_id}");
    t.level = 55;
    t.base_hp_max = 800.0;
    t.base_mp_max = 800.0;
    world.data.npc_data.insert_for_test(t);
    world
        .data
        .pet_data
        .insert_for_test(data::pet_data::PetTemplate {
            npc_id,
            item_id: BUFFALO_COLLAR,
            food: vec![2515],
            hungry_limit: 55,
            load: 54_510,
            levels: [(
                55,
                data::pet_data::PetLevel {
                    max_meal: 300,
                    ..Default::default()
                },
            )]
            .into_iter()
            .collect(),
            sync_level: false,
            skills: vec![
                data::pet_data::PetSkillLearn {
                    skill_id: 4717,
                    skill_level: 0,
                    min_level: 1,
                },
                data::pet_data::PetSkillLearn {
                    skill_id: 4718,
                    skill_level: 0,
                    min_level: 1,
                },
            ],
        });
}

/// Put a baby buffalo out beside its owner and return its object id.
fn summon_baby(world: &mut World) -> i32 {
    let World { data, objects, .. } = world;
    objects
        .get_component_mut::<Inventory>(&OWNER)
        .unwrap()
        .add_item(&data.item_data, 7_100_050, BUFFALO_COLLAR, 1);
    let collar = world
        .objects
        .get_component::<Inventory>(&OWNER)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == BUFFALO_COLLAR)
        .unwrap()
        .object_id;
    world
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .pending_pet_collar = Some(collar);
    crate::game_loop::servitor::summon_pet(world, OWNER).expect("summoned")
}

/// The heal amount is `sqrt(2 · mAtk)` plus the effect's `power` — and every
/// `Heal` skill on this dist declares `<item>power</item>` with no value, which
/// Java parses into a *list* rather than a parameter, so `getDouble("power")`
/// is 0 there too. The caster's M.Atk is therefore the whole heal, and a
/// fixture pet with none heals nothing.
fn give_pet_magic_attack(world: &mut World, pet: i32) {
    if let Some(cs) = world.objects.get_component_mut::<CombatStats>(&pet) {
        cs.m_atk = 200.0;
        cs.m_atk_spd = 333;
    }
}

fn set_owner_hp(world: &mut World, hp: f64) {
    let v = world.objects.get_component_mut::<Vitals>(&OWNER).unwrap();
    v.max_hp = 1000;
    v.cur_hp = hp;
    v.dead = false;
}

fn owner_hp(world: &World) -> f64 {
    world
        .objects
        .get_component::<Vitals>(&OWNER)
        .unwrap()
        .cur_hp
}

/// **The auto-heal.** A wounded owner gets a heal ordered at them without
/// asking. The assertion is on the *cast the script starts* — its skill, its
/// level and its target — rather than on the HP that lands, because the timer
/// reschedules and a later tick's random rolls would mask the gate under test.
#[test]
fn a_baby_pet_heals_its_wounded_owner() {
    let (mut world, _rx) = baby_pet_world();
    let pet = summon_baby(&mut world);
    give_pet_magic_attack(&mut world, pet);
    set_owner_hp(&mut world, 100.0); // 10 % — under both thresholds
    // Both rolls succeed (`<= 25` and `<= 75`).
    world.force_rolls([0, 0]);

    baby_pets::handle_heal_tick(&mut world, pet);

    let cast = world
        .objects
        .get_component::<Casting>(&pet)
        .expect("the pet started a heal");
    // At 10 % both are ordered, but `checkUseConditions` refuses a pet that is
    // casting already: the first stands.
    assert_eq!(cast.0.skill_id, 4717, "Heal Trick");
    assert_eq!(cast.0.target_object_id, OWNER, "aimed at the owner");
    // `getHealLv(55)` = 5.
    assert_eq!(cast.0.skill_level, 5, "scaled off the pet's level");
}

/// And the cast really does restore HP once it lands — the script's half is
/// ordering it, but a heal that heals nothing would be no fix at all.
#[test]
fn the_ordered_heal_restores_hp_when_it_lands() {
    let (mut world, _rx) = baby_pet_world();
    let pet = summon_baby(&mut world);
    give_pet_magic_attack(&mut world, pet);
    set_owner_hp(&mut world, 100.0);
    world.force_rolls([0, 0]);

    baby_pets::handle_heal_tick(&mut world, pet);
    advance_world(&mut world, 400);

    assert!(
        owner_hp(&world) > 100.0,
        "the owner was healed, got {}",
        owner_hp(&world)
    );
}

/// The two skills have different HP gates: Heal Trick tops up under 80 %,
/// Greater Heal Trick is held for under 15 %. At 50 % only the first can fire,
/// so failing *its* roll means no heal at all even though the second's roll
/// succeeds.
#[test]
fn the_greater_heal_is_held_back_for_an_emergency() {
    let (mut world, _rx) = baby_pet_world();
    let pet = summon_baby(&mut world);
    give_pet_magic_attack(&mut world, pet);
    set_owner_hp(&mut world, 500.0); // 50 %
    // Heal Trick's roll fails (> 25), Greater Heal Trick's succeeds (<= 75).
    world.force_rolls([90, 0]);

    baby_pets::handle_heal_tick(&mut world, pet);

    // Observed on the tick itself: the timer reschedules, so waiting for HP
    // would let a *later* tick's random rolls heal and hide the gate.
    assert!(
        !world.objects.has_component::<Casting>(&pet),
        "no cast started — the emergency heal is held back at half health"
    );
}

/// `!summon.isHungry()` — a starving pet does not heal.
#[test]
fn a_hungry_baby_pet_does_not_heal() {
    let (mut world, _rx) = baby_pet_world();
    let pet = summon_baby(&mut world);
    give_pet_magic_attack(&mut world, pet);
    set_owner_hp(&mut world, 100.0);
    world.objects.get_component_mut::<PetOf>(&pet).unwrap().fed = 0;
    world.force_rolls([0, 0]);

    baby_pets::handle_heal_tick(&mut world, pet);

    assert!(
        !world.objects.has_component::<Casting>(&pet),
        "a starving pet starts no cast"
    );
}

/// `getHealLv` — the auto-scaling curve, clamped to the skills' twelve levels.
#[test]
fn the_heal_level_follows_the_pets_level() {
    // Below 70: lvl/10, floored at 1.
    assert_eq!(baby_pets::heal_level_for_test(5), 1);
    assert_eq!(baby_pets::heal_level_for_test(40), 4);
    // From 70: 7 + (lvl-70)/5.
    assert_eq!(baby_pets::heal_level_for_test(70), 7);
    assert_eq!(baby_pets::heal_level_for_test(80), 9);
    // And clamped at the skills' top level.
    assert_eq!(baby_pets::heal_level_for_test(99), 12);
}

/// Summoning one of the three baby species arms its heal for five seconds
/// later; every other pet comes out without one.
#[test]
fn only_baby_pets_get_the_heal_timer() {
    use crate::game_loop::scheduler::ScheduledTask;
    const WOLF: i32 = 12077;
    // Baby Buffalo, Baby Kookaburra, Baby Cougar.
    for (npc_id, heals) in [(12780, true), (12781, true), (12782, true), (WOLF, false)] {
        let (mut world, ..) = test_world();
        world.id_pool = 0x5000_0000..0x5000_0200;
        register_pet(&mut world, npc_id);
        let _rx = ingame_player(&mut world, CID, OWNER, 0, 0, 0);
        let pet = summon_baby(&mut world);
        let timers: Vec<u64> = world
            .scheduler
            .pending_for_test()
            .into_iter()
            .filter(|(_, task)| {
                matches!(task, ScheduledTask::BabyPetHealTick { pet_oid } if *pet_oid == pet)
            })
            .map(|(at, _)| at - world.tick)
            .collect();
        let expected: &[u64] = if heals { &[50] } else { &[] };
        assert_eq!(timers, expected, "pet {npc_id}");
    }
}

// ---------------------------------------------------------------------------
// `ai/others/OlyBuffer` — the arena's buff vendor
// ---------------------------------------------------------------------------

const BUFFER_NPC: i32 = 36402;
const BUFFER_OID: i32 = 5401;

fn buffer_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.skill_data = dist::skills_owned();
    world.data.root = data::DIST_GAME.to_string();
    let mut t = data::npc_data::default_template(BUFFER_NPC);
    t.type_name = "Npc".into();
    t.name = "Olympiad Buffer".into();
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, BUFFER_OID, BUFFER_NPC, "Npc", 70, 0, 0, 0);
    let rx = ingame_player(&mut world, CID, OWNER, 0, 0, 0);
    (world, rx)
}

fn ask_buffer(world: &mut World, event: &str) {
    handle_request_bypass_to_server(
        world,
        CID,
        &bypass_body(&format!("npc_{BUFFER_OID}_Script OlyBuffer {event}")),
    );
}

fn has_buff(world: &World, skill_id: i32) -> bool {
    abnormal::has_buff(world, OWNER, skill_id)
}

/// The four melodies and the harmony picked, and the buffer leaves.
#[test]
fn the_olympiad_buffer_plays_once() {
    let (mut world, _rx) = buffer_world();
    ask_buffer(&mut world, "berserker");
    for melody in 14738..=14741 {
        assert!(has_buff(&world, melody), "{melody}");
    }
    assert!(has_buff(&world, 14745), "Warrior's Harmony");
    assert!(!has_buff(&world, 14744) && !has_buff(&world, 14746));
    advance_ticks(&mut world, 49);
    assert!(world.objects.has_component::<model::npc::Npc>(&BUFFER_OID));
    advance_ticks(&mut world, 3);
    assert!(
        !world.objects.has_component::<model::npc::Npc>(&BUFFER_OID),
        "gone after 5 s"
    );
}

/// F259: a bypass that names no harmony leaves the buffer be.
#[test]
fn a_forged_harmony_grants_nothing() {
    let (mut world, _rx) = buffer_world();
    ask_buffer(&mut world, "everything");
    assert!(!has_buff(&world, 14738));
    advance_ticks(&mut world, 60);
    assert!(world.objects.has_component::<model::npc::Npc>(&BUFFER_OID));
}
