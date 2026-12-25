//! `TriggerSkillByDeathBlow`, `TeleportToPlayer`, `CallTargetParty`,
//! `GiveItemByExp`, `CreateItem` and `CreateCommonItem`, from Salvation's Java
//! (Essence has none of them).

use super::*;
use crate::game_loop::skills::effects::summoning;
use crate::model::components::space::Position;
use crate::model::components::stats::Vitals;
use crate::model::skill::effects::SkillEffect;

const A: i32 = 3001;
const B: i32 = 3002;
const C: i32 = 3003;

fn effects_of(id: i32, level: i32) -> Vec<SkillEffect> {
    dist::skills().get(id, level).unwrap().effects.clone()
}

fn insert(world: &mut World, ids: &[i32]) {
    for &id in ids {
        let skill = dist::skills().get(id, 1).unwrap().clone();
        world.data.skill_data.insert_for_test(skill);
    }
}

fn pos(world: &World, oid: i32) -> (i32, i32) {
    world
        .objects
        .get_component::<Position>(&oid)
        .map(|p| (p.x, p.y))
        .unwrap()
}

#[test]
fn the_carriers_parse() {
    assert!(effects_of(28009, 1).iter().any(|e| matches!(
        e,
        SkillEffect::TriggerSkillByDeathBlow { trigger } if trigger.skill_id == 19221
    )));
    assert!(
        effects_of(19223, 1)
            .iter()
            .any(|e| matches!(e, SkillEffect::TeleportToPlayer))
    );
    assert!(
        effects_of(23249, 1)
            .iter()
            .any(|e| matches!(e, SkillEffect::CallTargetParty))
    );
    assert!(effects_of(18797, 1).iter().any(|e| matches!(
        e,
        SkillEffect::GiveItemByExp {
            exp: 5_000_000_000,
            item_id: 47919
        }
    )));
    // The craft level is the skill level at every level, which is what
    // `crafting` reads.
    for level in 1..=15 {
        assert!(effects_of(172, level).iter().any(|e| matches!(
            e,
            SkillEffect::CreateItem { recipe_level } if *recipe_level == level
        )));
    }
    for level in 1..=10 {
        assert!(effects_of(1320, level).iter().any(|e| matches!(
            e,
            SkillEffect::CreateCommonItem { recipe_level } if *recipe_level == level
        )));
    }
}

/// A killing blow on the cloak's bearer casts Power of Darkness, which heals
/// them full and takes the cloak buff off; a lesser hit does nothing.
#[test]
fn a_death_blow_fires_power_of_darkness() {
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, A, 0, 0);
    let _b = ingame_caster(&mut world, 2, B, 50, 0);
    insert(&mut world, &[28009, 19221]);
    land_skill_on_target(&mut world, 28009, A);
    let max = {
        let v = world.objects.get_component_mut::<Vitals>(&A).unwrap();
        v.cur_hp = 100.0;
        v.max_hp
    };
    let hit = crate::game_loop::combat::DamageHit::default();
    crate::game_loop::combat::fire_damage_events(&mut world, B, A, 99.0, hit);
    advance_ticks(&mut world, 30);
    assert!(
        crate::game_loop::skills::abnormal::has_buff(&world, A, 28009),
        "not a death blow"
    );

    crate::game_loop::combat::fire_damage_events(&mut world, B, A, 100.0, hit);
    advance_ticks(&mut world, 30);
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, A, 28009
    ));
    assert_eq!(
        world.objects.get_component::<Vitals>(&A).unwrap().cur_hp,
        f64::from(max)
    );
}

/// Belief of the Exalted: the caster jumps to its selected player, unless the
/// player is dead, which the caster is told.
#[test]
fn teleport_to_player_goes_to_the_selection() {
    let (mut world, ..) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, A, 0, 0);
    let _b = ingame_caster(&mut world, 2, B, 1500, 700);
    crate::game_loop::combat::target::set_ref(&mut world, A, Some(B));

    world.objects.get_component_mut::<Vitals>(&B).unwrap().dead = true;
    drain(&mut a_rx);
    summoning::teleport_to_player(&mut world, A);
    assert_eq!(pos(&world, A), (0, 0));
    assert!(drain(&mut a_rx).iter().any(|p| p.first() == Some(&0x62)
        && sm_id(p) == server_packets::sm_ids::C1_IS_DEAD_AT_THE_MOMENT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED));

    world.objects.get_component_mut::<Vitals>(&B).unwrap().dead = false;
    summoning::teleport_to_player(&mut world, A);
    assert_eq!(pos(&world, A), (1500, 700));
}

/// F40: a player on an event can't be jumped to; Java left that check out.
#[test]
fn teleport_to_player_refuses_an_event_participant() {
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, A, 0, 0);
    let _b = ingame_caster(&mut world, 2, B, 1500, 700);
    crate::game_loop::combat::target::set_ref(&mut world, A, Some(B));
    world
        .objects
        .get_component_mut::<crate::model::Player>(&B)
        .unwrap()
        .on_event = true;
    summoning::teleport_to_player(&mut world, A);
    assert_eq!(pos(&world, A), (0, 0));
}

/// Master's Call: the target's other members come to the target; the caster,
/// in that party too, stays where it is.
#[test]
fn call_target_party_gathers_at_the_target() {
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, A, 0, 0);
    let _b = ingame_caster(&mut world, 2, B, 2000, 0);
    let _c = ingame_caster(&mut world, 3, C, 0, 500);
    make_party(&mut world, &[A, B, C], LootRule::Random);
    summoning::call_target_party(&mut world, A, B);
    // Scattered within the teleport offset (`teleToLocation(target, true)`).
    let (x, y) = pos(&world, C);
    let offset = world.cfg.character.teleport_offset();
    assert!((x - 2000).abs() <= offset && y.abs() <= offset);
    assert_eq!(pos(&world, A), (0, 0));
    assert_eq!(pos(&world, B), (2000, 0));
}

/// Nevit's Gold Hourglass: exp adds up across gains, pays one scroll per
/// 5 billion, and the tally goes with the buff.
#[test]
fn the_hourglass_pays_per_five_billion_exp() {
    use crate::game_loop::skills::effects::support::on_exp_gained;
    use crate::model::components::skills::GiveItemByExpProgress;
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, A, 0, 0);
    insert(&mut world, &[18797]);
    land_skill_on_target(&mut world, 18797, A);
    let scrolls = |world: &World| {
        world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&A)
            .map_or(0, |inv| inv.count_of(47919))
    };
    on_exp_gained(&mut world, A, 3_000_000_000);
    assert_eq!(scrolls(&world), 0);
    on_exp_gained(&mut world, A, 2_500_000_000);
    assert_eq!(scrolls(&world), 1);
    assert!(!world.objects.has_component::<GiveItemByExpProgress>(&A));

    on_exp_gained(&mut world, A, 1_000);
    assert!(world.objects.has_component::<GiveItemByExpProgress>(&A));
    effects::handle_buff_expire(&mut world, A, 18797);
    assert!(!world.objects.has_component::<GiveItemByExpProgress>(&A));
    on_exp_gained(&mut world, A, 6_000_000_000);
    assert_eq!(scrolls(&world), 1, "no buff, no scroll");
}
