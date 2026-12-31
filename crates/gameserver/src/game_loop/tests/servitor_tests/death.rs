use super::*;
use commons::number::ToNumber;

#[test]
fn the_death_penalty_can_delevel_a_pet_and_reviving_restores_it() {
    let (mut world, _rx, pet_oid) = owner_with_pet();
    add_pet_exp(&mut world, OWNER, 5_000.0, 0.0);
    assert_eq!(pet_level(&world, pet_oid), 2, "exactly at the threshold");

    crate::game_loop::npc::death::npc_do_die(&mut world, pet_oid, OWNER);
    let pet = *world.comp::<PetOf>(pet_oid);
    // (20000 - 5000) × (6.5 - 0.07 × 2) % = 954.
    assert_eq!(pet.exp, 4_046);
    assert_eq!(pet.level, 1, "below level 2's floor, so level 1");
    assert_eq!(pet.max_fed, 248, "with level 1's food capacity");

    pet_restore_exp(&mut world, pet_oid, 100.0);
    let pet = *world.comp::<PetOf>(pet_oid);
    assert_eq!((pet.level, pet.exp), (2, 5_000));
}

#[test]
fn resurrection_restores_a_share_of_the_lost_experience_once() {
    for (power, share) in [(100.0, 1.0), (50.0, 0.5)] {
        let (mut world, _rx, pet_oid) = owner_with_pet();
        add_pet_exp(&mut world, OWNER, 6_000.0, 0.0);
        let before_death = pet_exp(&world, pet_oid);

        crate::game_loop::npc::death::npc_do_die(&mut world, pet_oid, OWNER);
        let after_death = pet_exp(&world, pet_oid);
        let lost = before_death - after_death;
        assert!(lost > 0);

        for revive in ["first", "second"] {
            pet_restore_exp(&mut world, pet_oid, power);
            assert_eq!(
                pet_exp(&world, pet_oid) - after_death,
                (lost.to_f64() * share).round().to_i64(),
                "{power} %, {revive} revive"
            );
        }
    }
}

/// A pet at the cap still has a band above it, topped by the `MAX_PET_LEVEL`
/// row: 80,000 - 20,000, at 6.5 - 0.07 × 3 = 6.29 %, is 3,774.
#[test]
fn a_pet_at_the_cap_loses_its_share_on_death() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    add_pet_exp(&mut world, OWNER, 10_000_000.0, 0.0);
    let pet = *world.comp::<PetOf>(pet_oid);
    assert_eq!(pet.level, 3, "at the cap");
    assert_eq!(pet.exp, 79_999, "one short of the MAX_PET_LEVEL row");

    crate::game_loop::npc::death::npc_do_die(&mut world, pet_oid, OWNER);
    assert_eq!(pet_exp(&world, pet_oid), 79_999 - 3_774);
}

#[test]
fn reviving_a_dead_pet_asks_its_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);

    offer_pet_revival(&mut world, pet_oid);
    assert!(
        world.player(OWNER).revive_request.is_none(),
        "the pet lives"
    );

    crate::game_loop::npc::death::npc_do_die(&mut world, pet_oid, OWNER);
    offer_pet_revival(&mut world, pet_oid);
    let req = world.player(OWNER).revive_request;
    let req = req.expect("the owner holds the proposal, not the pet");
    assert!(req.is_pet, "and it is flagged as a pet revival");

    assert!(crate::game_loop::death::handle_revive_answer(
        &mut world, OWNER, false
    ));
    assert!(world.vitals(pet_oid).dead, "still dead");
    assert!(
        world.player(OWNER).revive_request.is_none(),
        "the proposal was consumed either way"
    );
}

#[test]
fn a_pet_revival_does_not_revive_the_owner() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    crate::game_loop::npc::death::npc_do_die(&mut world, pet_oid, OWNER);
    world.vitals_mut(OWNER).dead = true;

    offer_pet_revival(&mut world, pet_oid);
    crate::game_loop::death::handle_revive_answer(&mut world, OWNER, true);

    assert!(!world.vitals(pet_oid).dead, "the pet came back");
    assert!(world.vitals(OWNER).dead, "the owner did not");
}

#[test]
fn a_decayed_pet_loses_its_collar_and_hands_its_bag_back() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    register_food(&mut world, 100);
    let pet_oid = summoned_pet(&mut world);
    let collar = world.comp::<PetOf>(pet_oid).collar_object_id;
    put_food_in_pet(&mut world, 4);
    let armour = give_pet_item(&mut world, 7_200_050, 3891, 1);
    world
        .comp_mut::<PetInventory>(OWNER)
        .0
        .set_item_enchant(armour, 4);
    crate::game_loop::servitor::sync_pet_row(&mut world, OWNER);
    assert!(world.comp::<PlayerPets>(OWNER).0.contains_key(&collar));
    assert_eq!(item_count(&world, OWNER, WOLF_COLLAR), 1);
    assert_eq!(
        item_count(&world, OWNER, WOLF_FOOD),
        0,
        "the food is in the pet's bag, not the owner's"
    );

    crate::game_loop::npc::death::npc_do_die(&mut world, pet_oid, OWNER);
    drain(&mut rx);
    crate::game_loop::npc::death::handle_npc_decay(&mut world, pet_oid);

    assert_eq!(
        item_count(&world, OWNER, WOLF_COLLAR),
        0,
        "the collar was consumed"
    );
    let expected = server_packets::system_message_with(
        server_packets::sm_ids::S1_DISAPPEARED,
        &[server_packets::SmParam::ItemName(WOLF_COLLAR)],
    );
    assert!(drain(&mut rx).contains(&expected), "S1_DISAPPEARED(collar)");
    assert!(
        !world.comp::<PlayerPets>(OWNER).0.contains_key(&collar),
        "and the saved row went with it"
    );
    assert!(pet_of(&world, OWNER).is_none(), "the owner has no pet");

    assert_eq!(item_count(&world, OWNER, WOLF_FOOD), 4, "the cargo is back");
    let back = world
        .bag(OWNER)
        .first_of_item(3891)
        .expect("the armour is with the owner");
    assert_eq!(back.enchant_level, 4, "enchant intact");
    assert_eq!(
        world.comp::<PetInventory>(OWNER).0.items().len(),
        0,
        "and the pet's bag is empty"
    );
}

#[test]
fn resurrecting_before_decay_saves_the_pet() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    crate::game_loop::npc::death::npc_do_die(&mut world, pet_oid, OWNER);

    offer_pet_revival(&mut world, pet_oid);
    crate::game_loop::death::handle_revive_answer(&mut world, OWNER, true);

    crate::game_loop::npc::death::handle_npc_decay(&mut world, pet_oid);

    assert_eq!(
        item_count(&world, OWNER, WOLF_COLLAR),
        1,
        "the collar survived"
    );
    assert!(pet_of(&world, OWNER).is_some(), "and so did the pet");
}

#[test]
fn a_decayed_servitor_does_not_take_the_pet_path() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    give_collar(&mut world);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();

    crate::game_loop::npc::death::npc_do_die(&mut world, servitor, OWNER);
    crate::game_loop::npc::death::handle_npc_decay(&mut world, servitor);

    assert_eq!(
        item_count(&world, OWNER, WOLF_COLLAR),
        1,
        "an unrelated collar is untouched"
    );
}

fn exp_lost_to_owner(by_summon: bool, at_war: bool, academy: Option<i32>) -> i64 {
    use data::model::clan::{ClanWar, ClanWarState};

    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let _rx2 = ingame_caster(&mut world, CID + 7, VICTIM, 60, 0);
    let killer = if by_summon {
        summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap()
    } else {
        OWNER
    };
    // The exp has to sit above level 20's threshold: without delevelling the
    // loss is capped at what was earned since it.
    let exp = world.data.experience.exp_for_level(20) + 50_000;
    for (oid, clan_id) in [(OWNER, 701), (VICTIM, 702)] {
        world.clans.insert(clan_id, test_clan(clan_id, oid));
        let p = world.player_mut(oid);
        p.level = 20;
        p.exp = exp;
        p.clan_id = clan_id;
        if academy == Some(oid) {
            p.lvl_joined_academy = 10;
        }
    }
    if at_war {
        world
            .clan_wars
            .push(ClanWar::new(701, 702, ClanWarState::Mutual, 0));
    }

    crate::game_loop::death::player_do_die(&mut world, VICTIM, killer);
    exp - world.player(VICTIM).exp
}

const VICTIM: i32 = OWNER + 7;

/// The fixture's level 20 is 100,000 exp wide and costs 1 %.
#[test]
fn dying_to_a_war_enemy_quarters_the_penalty() {
    assert_eq!(exp_lost_to_owner(false, false, None), 1000);
    assert_eq!(exp_lost_to_owner(false, true, None), 250);
}

#[test]
fn dying_to_a_war_enemys_summon_still_quarters_the_penalty() {
    assert_eq!(exp_lost_to_owner(true, false, None), 1000);
    assert_eq!(exp_lost_to_owner(true, true, None), 250);
}

#[test]
fn an_academy_member_gets_no_war_discount_on_the_penalty() {
    assert_eq!(exp_lost_to_owner(false, true, Some(VICTIM)), 1000);
    assert_eq!(exp_lost_to_owner(false, true, Some(OWNER)), 1000);
}

#[test]
fn a_dead_servitor_can_be_resurrected_but_a_live_one_cannot() {
    use crate::game_loop::skills::conditions::check_cast;

    let skills = dist::skills();
    let res = skills.get(1016, 2).expect("Resurrection loads");

    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 100, 200);
    let pet = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).expect("summoned");

    assert!(
        check_cast(&world, OWNER, res, pet).is_err(),
        "a living servitor is not a resurrection target"
    );

    world.vitals_mut(pet).dead = true;
    assert!(
        check_cast(&world, OWNER, res, pet).is_ok(),
        "a dead servitor is one — the leg the port was missing"
    );

    let mut buffs = Buffs::default();
    buffs.0.push(model::skill::active_buff::ActiveBuff {
        skill_id: 1,
        slot: model::skill::BuffSlot::Uncapped,
        effect_flags: model::skill::effect_flag::BLOCK_RESURRECTION,
        ..test_buff()
    });
    world.objects.add_components(&pet, buffs);
    assert_eq!(
        refusal_sms(&check_cast(&world, OWNER, res, pet)),
        [server_packets::sm_ids::REJECT_RESURRECTION],
        "a resurrection-blocked servitor stays down"
    );
    world.objects.add_components(&pet, Buffs::default());

    let mut propose = |is_pet: bool| {
        world.player_mut(OWNER).revive_request = Some(data::model::ReviveRequest {
            reviver: OWNER,
            restore_percent: 0.0,
            hp_percent: 0,
            mp_percent: 0,
            cp_percent: 0,
            is_pet,
        });
        check_cast(&world, OWNER, res, pet)
    };
    assert_eq!(
        refusal_sms(&propose(true)),
        [server_packets::sm_ids::RESURRECTION_HAS_ALREADY_BEEN_PROPOSED]
    );
    assert!(propose(false).is_ok(), "a prompt for the owner themselves");
}
