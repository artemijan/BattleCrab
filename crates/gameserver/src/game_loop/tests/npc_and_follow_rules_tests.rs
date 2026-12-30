//! Following a player, who the monster AI and its targets take in (`Doorman`,
//! `FriendlyMob`), a raid's loot claim and a clone's flag.

use super::*;
use data::model::PlayerIntent;
use data::model::command_channel::CommandChannel;
use data::model::components::commerce::RaidLootRights;
use data::model::party::LootRule;

/// `PlayerClick`: the second click on a player who can't be attacked is
/// `setIntention(FOLLOW, target)`.
#[test]
fn a_second_click_on_a_peaceful_player_follows_him() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, 8901, 0, 0, 0);
    let _rx2 = ingame_player(&mut world, 2, 8902, 400, 0, 0);
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);

    handle_action(&mut world, 1, &action_body(8902, 0));
    assert!(
        world.objects.get_component::<Intent>(&8901).is_none(),
        "the first click only selects"
    );
    drain(&mut rx);
    handle_action(&mut world, 1, &action_body(8902, 0));

    assert_eq!(
        world.objects.get_component::<Intent>(&8901).map(|i| i.0),
        Some(PlayerIntent::Follow {
            target_object_id: 8902
        })
    );
}

/// A follower whose target walks off past 3000 gives up (`IDLE`).
#[test]
fn a_follower_gives_up_past_three_thousand() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, 8903, 0, 0, 0);
    let _rx2 = ingame_player(&mut world, 2, 8904, 400, 0, 0);
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    combat::start_follow_intent(&mut world, 8903, 8904);
    assert!(world.objects.get_component::<Intent>(&8903).is_some());

    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::components::space::Position>(&8904)
    {
        p.x = 5000;
    }
    world.tick = combat::NORMAL_FOLLOW_PERIOD_MS / 100 * 7;
    combat::player_combat_tick(&mut world);

    assert!(world.objects.get_component::<Intent>(&8903).is_none());
}

/// `Doorman.isAutoAttackable`: open to a monster, as the merchants are.
#[test]
fn a_doorman_is_fair_game_for_a_monster() {
    const DOORMAN: i32 = 99_201;
    const MONSTER: i32 = 99_202;
    let (mut world, _db, _l) = combat_test_world();
    add_test_npc(&mut world, 9201, DOORMAN, "Doorman", 40, 0, 0, 0);
    add_test_npc(&mut world, 9202, MONSTER, "Monster", 40, 100, 0, 0);

    assert!(combat::target::attackable::is_auto_attackable(
        &world, 9202, 9201
    ));
}

/// `FriendlyMob extends Attackable`: it runs `AttackableAI`, so a struck
/// pixie hits back at an attacker within its reach. A `Folk` does not.
#[test]
fn a_friendly_mob_runs_the_attackable_ai() {
    let hits_back = |npc_id: i32, type_name: &str| {
        let (mut world, _db, _l) = combat_test_world();
        let _rx = ingame_player(&mut world, 1, 8906, 0, 0, 0);
        add_test_npc(&mut world, 9203, npc_id, type_name, 5, 20, 0, 0);
        combat::npc_receive_damage(&mut world, 9203, 8906, 5.0, combat::DamageHit::default());
        advance_world(&mut world, 30);
        world
            .objects
            .get_component::<data::model::components::combat::AttackState>(&9203)
            .is_some_and(|st| st.attack_end_tick > 0)
    };
    assert!(hits_back(99_203, "FriendlyMob"), "the pixie swings");
    assert!(!hits_back(99_205, "Folk"), "a folk NPC has no such AI");
}

/// `CommandChannelTimer` looks at the claim 10 s after it was made and every
/// 10 s after that: a claim lasts until the first look that finds more than
/// the interval since the last hit, not to the interval exactly.
#[test]
fn the_loot_claim_lapses_on_the_ten_second_poll() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 8905, 0, 0, 0);
    let party = make_party(&mut world, &[8905], LootRule::FindersKeepers);
    world
        .command_channels
        .insert(1, CommandChannel::new(8905, party, 1));
    add_test_npc(&mut world, 9204, 99_204, "RaidBoss", 80, 0, 0, 0);
    world.cfg.character.raid_loot_rights_interval = 60;
    // Claimed at tick 100 and last struck at 150: the polls run at 200, 300,
    // ...; 150 + 600 = 750 is passed at the poll at 800.
    world.objects.add_components(
        &9204,
        RaidLootRights {
            cc_id: 1,
            last_attack_tick: 150,
            claim_tick: 100,
        },
    );
    world.tick = 760;
    assert_eq!(
        crate::game_loop::party::command_channel::loot_rights_cc(&world, 9204),
        Some(1),
        "past the interval, before the poll"
    );
    world.tick = 799;
    assert_eq!(
        crate::game_loop::party::command_channel::loot_rights_cc(&world, 9204),
        Some(1)
    );
    world.tick = 800;
    assert_eq!(
        crate::game_loop::party::command_channel::loot_rights_cc(&world, 9204),
        None
    );
}

/// `Doppelganger.getPvpFlag()` is the summoner's, read live: a clone carries
/// the flag its summoner takes after the spawn.
#[test]
fn a_clone_carries_its_summoners_new_flag() {
    use data::model::components::summons::{Doppelganger, SummonedNpcs};
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, 8906, 0, 0, 0);
    add_test_npc(&mut world, 9205, 99_205, "Doppelganger", 40, 50, 0, 0);
    world.objects.add_components(
        &9205,
        Doppelganger {
            owner: 8906,
            target: None,
            expires_tick: 1000,
            hunting: None,
        },
    );
    world
        .objects
        .add_components(&8906, SummonedNpcs(vec![9205]));

    combat::pvp::update_pvp_flag(&mut world, 8906, 1);

    assert_eq!(
        world
            .objects
            .get_component::<model::npc::Npc>(&9205)
            .map(|n| n.pvp_flag),
        Some(1)
    );
}
