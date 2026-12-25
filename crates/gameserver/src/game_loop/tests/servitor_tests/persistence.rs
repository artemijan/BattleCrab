//! Storing and restoring a summon: the saved row, syncing live state back,
//! unsummon round trips, coming back after a logout, and regeneration.

use super::*;

/// With no saved row the pet is brand new: template level, a full food bar and
/// full vitals — Java's two-arg `Pet` constructor.
#[test]
fn a_pet_with_no_saved_row_is_fresh() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    add_wolf_level_2(&mut world);
    park_collar(&mut world, collar);

    let pet_oid = summon_pet(&mut world, OWNER).unwrap();
    let pet = *world.objects.get_component::<PetOf>(&pet_oid).unwrap();
    assert_eq!(pet.level, 1, "fresh pet takes the template level");
    assert_eq!(pet.fed, pet.max_fed, "fresh pet starts fed");
    assert_eq!(pet.max_fed, 248, "max_meal for level 1");
    let v = world.objects.get_component::<Vitals>(&pet_oid).unwrap();
    assert_eq!(v.cur_hp, v.max_hp as f64, "fresh pet spawns at full HP");
}

/// A saved row is what the pet comes back as — the whole point of the table.
#[test]
fn a_saved_pet_is_restored_from_its_row() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    add_wolf_level_2(&mut world);
    put_saved(&mut world, saved_row(collar, 2, 6_000, 90, 42.0));
    park_collar(&mut world, collar);

    let pet_oid = summon_pet(&mut world, OWNER).unwrap();
    let pet = *world.objects.get_component::<PetOf>(&pet_oid).unwrap();
    assert_eq!(
        pet.level, 2,
        "restored at the saved level, not the template's"
    );
    assert_eq!(pet.exp, 6_000);
    assert_eq!(pet.sp, 7);
    assert_eq!(
        pet.fed, 90,
        "the food bar carries over — it does not refill on summon"
    );
    assert_eq!(pet.max_fed, 300, "max_meal follows the restored level");
    assert_eq!(
        world
            .objects
            .get_component::<Vitals>(&pet_oid)
            .unwrap()
            .cur_hp,
        42.0,
        "wounded pet stays wounded"
    );
}

/// `sync_pet_row` is what makes any of this reach the DB: it folds the live
/// pet's state back into `PlayerPets`, which the character flush reads.
#[test]
fn syncing_writes_live_pet_state_back() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    let pet_oid = summon_pet(&mut world, OWNER).unwrap();

    // The pet takes a beating and burns some food.
    world
        .objects
        .get_component_mut::<Vitals>(&pet_oid)
        .unwrap()
        .cur_hp = 33.0;
    world
        .objects
        .get_component_mut::<PetOf>(&pet_oid)
        .unwrap()
        .fed = 12;

    crate::game_loop::servitor::sync_pet_row(&mut world, OWNER);
    let row = world
        .objects
        .get_component::<PlayerPets>(&OWNER)
        .unwrap()
        .0
        .get(&collar)
        .unwrap()
        .clone();
    assert_eq!(row.cur_hp, 33.0, "the wound is what gets saved");
    assert_eq!(row.fed, 12);
    assert_eq!(
        row.collar_object_id, collar,
        "keyed by the collar, as the table is"
    );
}

/// The round trip the gate actually asks for: summon, take damage, log out,
/// summon again — the pet comes back as it was left.
#[test]
fn a_pet_survives_an_unsummon_round_trip() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    let pet_oid = summon_pet(&mut world, OWNER).unwrap();
    world
        .objects
        .get_component_mut::<Vitals>(&pet_oid)
        .unwrap()
        .cur_hp = 25.0;
    world
        .objects
        .get_component_mut::<PetOf>(&pet_oid)
        .unwrap()
        .fed = 60;

    // Owner logs out: state is captured, then the pet leaves the world.
    on_owner_leave_world(&mut world, OWNER);
    assert!(
        pet_of(&world, OWNER).is_none(),
        "the pet is gone with its owner"
    );

    park_collar(&mut world, collar);
    let pet_oid = summon_pet(&mut world, OWNER).unwrap();
    let pet = *world.objects.get_component::<PetOf>(&pet_oid).unwrap();
    assert_eq!(pet.fed, 60, "it comes back as hungry as it was left");
    assert_eq!(
        world
            .objects
            .get_component::<Vitals>(&pet_oid)
            .unwrap()
            .cur_hp,
        25.0,
        "and as wounded"
    );
}

/// The collar of a pet that is out cannot be destroyed; once the pet is
/// back in it, destroying the collar deletes the pet's row (Java's
/// `DELETE FROM pets`). Object ids are recycled, so a surviving row would
/// eventually hand a stale pet to an unrelated item.
#[test]
fn destroying_the_collar_drops_the_saved_pet() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let mut t = crate::data::item_data::template::ItemTemplate::default();
    t.item_id = WOLF_COLLAR;
    t.name = "Wolf Collar".into();
    t.kind = crate::data::item_data::kinds::ItemKind::Etc;
    world.data.item_data.insert_for_test(t);
    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    let pet_oid = summon_pet(&mut world, OWNER).unwrap();
    crate::game_loop::servitor::sync_pet_row(&mut world, OWNER);
    drain(&mut rx);

    let mut body = Vec::new();
    body.extend_from_slice(&collar.to_le_bytes());
    body.extend_from_slice(&1i64.to_le_bytes());
    items::handle_request_destroy_item(&mut world, CID, &body);
    assert!(pet_of(&world, OWNER).is_some(), "the pet stays out");
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::AS_YOUR_PET_IS_CURRENTLY_OUT_ITS_SUMMONING_ITEM_CANNOT_BE_DESTROYED
    ));

    crate::game_loop::servitor::unsummon(&mut world, pet_oid);
    world.tick += 20; // past the Transaction flood protector
    items::handle_request_destroy_item(&mut world, CID, &body);
    assert!(
        !world
            .objects
            .get_component::<PlayerPets>(&OWNER)
            .unwrap()
            .0
            .contains_key(&collar),
        "the saved row goes with the collar"
    );
}

// ---------------------------------------------------------------------------
// Pet feeding (slice 8)
// ---------------------------------------------------------------------------

/// A pet regenerates from its **per-level pet row**, not the NPC template.
/// The fixture's pet row says 2.0 HP/tick; the Wolf NPC template says nothing,
/// so a template-driven pet would not heal at all.
#[test]
fn a_pet_regenerates_from_its_pet_row() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    {
        let v = world.objects.get_component_mut::<Vitals>(&pet_oid).unwrap();
        v.cur_hp = 10.0;
        v.cur_mp = 1.0;
    }

    crate::game_loop::stats::regen::regen_all_npcs_now(&mut world);

    let v = world.objects.get_component::<Vitals>(&pet_oid).unwrap();
    assert_eq!(v.cur_hp, 12.0, "regen_hp 2.0 from the pet row");
    assert!(
        (v.cur_mp - 1.9).abs() < 1e-6,
        "regen_mp 0.9 from the pet row ({})",
        v.cur_mp
    );
}

/// Regen is capped at the maximum like any other — a nearly-full pet does not
/// overshoot.
#[test]
fn pet_regen_stops_at_full() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    let max_hp = world
        .objects
        .get_component::<Vitals>(&pet_oid)
        .unwrap()
        .max_hp;
    world
        .objects
        .get_component_mut::<Vitals>(&pet_oid)
        .unwrap()
        .cur_hp = max_hp as f64 - 0.5;

    crate::game_loop::stats::regen::regen_all_npcs_now(&mut world);
    assert_eq!(
        world
            .objects
            .get_component::<Vitals>(&pet_oid)
            .unwrap()
            .cur_hp,
        max_hp as f64,
        "clamped, not overshot"
    );
}

/// The pet multipliers are separate from the NPC ones — a server that retunes
/// monster regen must not accidentally retune pets, and vice versa.
#[test]
fn pet_regen_uses_the_pet_multiplier() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    world
        .objects
        .get_component_mut::<Vitals>(&pet_oid)
        .unwrap()
        .cur_hp = 10.0;
    // Double pets, and set the *monster* multiplier to something absurd that
    // must not apply.
    world.cfg.npc.pet_hp_regen_multiplier = 2.0;
    world.cfg.npc.hp_regen_multiplier = 100.0;

    crate::game_loop::stats::regen::regen_all_npcs_now(&mut world);
    assert_eq!(
        world
            .objects
            .get_component::<Vitals>(&pet_oid)
            .unwrap()
            .cur_hp,
        14.0,
        "2.0 regen × the pet multiplier, untouched by the monster one"
    );
}

/// A dead pet does not regenerate back to life while its corpse waits to decay.
#[test]
fn a_dead_pet_does_not_regenerate() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet_oid = summoned_pet(&mut world);
    crate::game_loop::npc::npc_do_die(&mut world, pet_oid, OWNER);

    crate::game_loop::stats::regen::regen_all_npcs_now(&mut world);
    let v = world.objects.get_component::<Vitals>(&pet_oid).unwrap();
    assert_eq!(v.cur_hp, 0.0, "a corpse stays a corpse");
    assert!(v.dead);
}

// ---------------------------------------------------------------------------
// Summon shots (slice 18)
// ---------------------------------------------------------------------------

/// A pet that was out at logout comes back on the next login —
/// `RestorePetOnReconnect` is True on this dist, so this is the normal path.
#[test]
fn a_pet_that_was_out_at_logout_comes_back() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    wolf_with_exp_curve(&mut world);
    park_collar(&mut world, collar);
    let pet_oid = summon_pet(&mut world, OWNER).unwrap();
    world
        .objects
        .get_component_mut::<PetOf>(&pet_oid)
        .unwrap()
        .fed = 42;

    // Log out with the pet out: the sync marks the row restorable.
    on_owner_leave_world(&mut world, OWNER);
    assert!(
        pet_of(&world, OWNER).is_none(),
        "the pet left with its owner"
    );
    assert!(
        world
            .objects
            .get_component::<PlayerPets>(&OWNER)
            .unwrap()
            .0
            .get(&collar)
            .unwrap()
            .restore,
        "the row is marked as 'was out'"
    );

    // Log back in.
    crate::game_loop::servitor::restore_pet_on_login(&mut world, OWNER);
    let back = pet_of(&world, OWNER).expect("the pet came back");
    assert_eq!(
        world.objects.get_component::<PetOf>(&back).unwrap().fed,
        42,
        "and it came back in the state it left in"
    );
}

/// A pet deliberately put away before logging out stays in its collar — only
/// a pet that was *out* is restored.
#[test]
fn a_pet_put_away_before_logout_stays_away() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    wolf_with_exp_curve(&mut world);
    park_collar(&mut world, collar);
    let pet = summon_pet(&mut world, OWNER).unwrap();

    // Put it away by hand first, *then* log out.
    crate::game_loop::servitor::sync_pet_row(&mut world, OWNER);
    unsummon(&mut world, pet);
    assert!(
        !world
            .objects
            .get_component::<PlayerPets>(&OWNER)
            .unwrap()
            .0
            .get(&collar)
            .unwrap()
            .restore,
        "a pet stored mid-session is not marked for restore"
    );
    on_owner_leave_world(&mut world, OWNER);

    crate::game_loop::servitor::restore_pet_on_login(&mut world, OWNER);
    assert!(pet_of(&world, OWNER).is_none(), "it stayed in its collar");
}

/// A collar traded away or destroyed between sessions leaves nothing to
/// restore — and must not leave a dangling holder behind.
#[test]
fn a_missing_collar_restores_nothing() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    wolf_with_exp_curve(&mut world);
    park_collar(&mut world, collar);
    summon_pet(&mut world, OWNER).unwrap();
    on_owner_leave_world(&mut world, OWNER);

    // The collar is gone by the time they log back in.
    world
        .objects
        .get_component_mut::<Inventory>(&OWNER)
        .unwrap()
        .remove_by_object_id(collar, 1);

    crate::game_loop::servitor::restore_pet_on_login(&mut world, OWNER);
    assert!(pet_of(&world, OWNER).is_none(), "nothing to restore");
    assert!(
        world
            .objects
            .get_component::<Player>(&OWNER)
            .unwrap()
            .pending_pet_collar
            .is_none(),
        "and no dangling collar holder was left set"
    );
}

/// With the config off, nothing is restored — the flag is honoured, not
/// assumed.
#[test]
fn the_reconnect_config_is_honoured() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    wolf_with_exp_curve(&mut world);
    park_collar(&mut world, collar);
    summon_pet(&mut world, OWNER).unwrap();
    on_owner_leave_world(&mut world, OWNER);

    world.cfg.character.restore_pet_on_reconnect = false;
    crate::game_loop::servitor::restore_pet_on_login(&mut world, OWNER);
    assert!(pet_of(&world, OWNER).is_none(), "config off, no restore");
}

/// A servitor that was out at logout comes back — rebuilt by **re-casting its
/// summoning skill**, as Java does, with the saved vitals and remaining
/// lifetime stamped back on.
#[test]
fn a_servitor_that_was_out_at_logout_comes_back() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let summon_skill = 1111;
    teach_summon_skill(&mut world, summon_skill);

    let servitor = summon_servitor(&mut world, OWNER, PANTHER, summon_skill, 1200, 0, 0).unwrap();
    world
        .objects
        .get_component_mut::<Vitals>(&servitor)
        .unwrap()
        .cur_hp = 77.0;
    world.tick += 200 * 10; // 200 s of its 1200 s spent

    on_owner_leave_world(&mut world, OWNER);
    assert!(
        first_servitor(&world, OWNER).is_none(),
        "it left with its owner"
    );

    crate::game_loop::servitor::restore_servitor_on_login(&mut world, OWNER);
    let back = first_servitor(&world, OWNER).expect("the servitor came back");
    assert_eq!(
        world.objects.get_component::<Vitals>(&back).unwrap().cur_hp,
        77.0,
        "with the HP it had"
    );
    let remaining = (world
        .objects
        .get_component::<ServitorOf>(&back)
        .unwrap()
        .expires_at_tick
        - world.tick)
        / 10;
    assert!(
        (990..=1005).contains(&remaining),
        "and roughly its remaining lifetime, not a fresh 1200 s ({remaining})"
    );
}

/// Java `Player.storeEffect` and `Servitor.storeEffect` both open with
/// `isDeleteAbnormalOnLeave()`: such a buff (6035, a TvT team transform) is
/// left out of the save, and the servitor's writes one row a skill.
#[test]
fn a_delete_on_leave_buff_is_not_saved() {
    let (mut world, _db, _l) = servitor_world();
    world.cfg.character.store_skill_cooltime = true;
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    world.data.skill_data.insert_for_test(model::skill::Skill {
        id: 6035,
        level: 1,
        delete_abnormal_on_leave: true,
        ..Default::default()
    });
    let timed = |skill_id| model::skill::active_buff::ActiveBuff {
        skill_id,
        expires_at_tick: 6_000,
        ..test_buff()
    };
    for oid in [OWNER, servitor] {
        world
            .objects
            .add_components(&oid, Buffs(vec![timed(6035), timed(1068), timed(1068)]));
    }

    let saved: Vec<i32> = build_save_data(&world, OWNER)
        .unwrap()
        .skill_buffs
        .iter()
        .map(|b| b.skill_id)
        .collect();
    assert_eq!(saved, vec![1068], "the owner's save");

    let servitor = first_servitor(&world, OWNER).unwrap();
    unsummon(&mut world, servitor);
    let saved: Vec<i32> = stored_servitor_buffs(&world, 1111)
        .unwrap()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(saved, vec![1068], "the servitor's save");
}

/// A servitor dismissed before logout stays dismissed — the row is cleared
/// when nothing is out, or it would come back anyway.
#[test]
fn a_servitor_dismissed_before_logout_stays_away() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let oid = summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    crate::game_loop::servitor::sync_summon_row(&mut world, OWNER);
    unsummon(&mut world, oid);

    on_owner_leave_world(&mut world, OWNER);
    assert!(
        world
            .objects
            .get_component::<model::components::summons::PlayerSummons>(&OWNER)
            .unwrap()
            .0
            .is_empty(),
        "the stale row was cleared"
    );
    crate::game_loop::servitor::restore_servitor_on_login(&mut world, OWNER);
    assert!(first_servitor(&world, OWNER).is_none());
}

/// Restore works off an **item**, not a live pet, and reads the pet's level out
/// of the collar's enchant — the one place it was recorded.
#[test]
fn restore_reads_the_level_off_the_collar_enchant() {
    let (mut world, ..) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    add_great_wolf(&mut world);
    // The Great Snow Wolf collar (10307) restores to the Great Wolf (9882).
    let mut t = crate::data::npc_data::default_template(GREAT_WOLF_NPC + 12);
    t.type_name = "Pet".into();
    t.name = "Great Snow Wolf".into();
    t.level = 55;
    t.base_hp_max = 900.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    world
        .data
        .pet_data
        .insert_for_test(crate::data::pet_data::PetTemplate {
            npc_id: GREAT_WOLF_NPC + 12,
            item_id: 10307,
            food: vec![2515],
            hungry_limit: 55,
            load: 54_510,
            levels: [(
                55,
                crate::data::pet_data::PetLevel {
                    max_meal: 300,
                    exp: 1_000_000,
                    ..Default::default()
                },
            )]
            .into_iter()
            .collect(),
            sync_level: false,
            skills: Vec::new(),
        });
    let World { data, objects, .. } = &mut world;
    objects
        .get_component_mut::<Inventory>(&OWNER)
        .unwrap()
        .add_item(&data.item_data, 7_100_055, 10307, 1);
    let snow = world
        .objects
        .get_component::<Inventory>(&OWNER)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == 10307)
        .unwrap()
        .object_id;
    // The collar remembers a level-56 pet.
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&OWNER) {
        inv.set_item_enchant(snow, 56);
    }

    add_test_npc(&mut world, NPC_OID + 30, 30827, "PetManager", 5, 60, 0, 0);
    evolve::handle_evolve_or_restore(&mut world, CID, OWNER, NPC_OID + 30, "restore 1");

    let inv = world.objects.get_component::<Inventory>(&OWNER).unwrap();
    assert_eq!(inv.count_of(10307), 0, "the seasonal collar is consumed");
    assert_eq!(inv.count_of(GREAT_WOLF_COLLAR), 1, "the base one is given");
    let pet = pet_of(&world, OWNER).expect("and the pet is summoned");
    assert_eq!(
        world.objects.get_component::<PetOf>(&pet).unwrap().level,
        56,
        "at the level the collar's enchant recorded, not the minimum"
    );
}

// ---------------------------------------------------------------------------
// Buff sharing (`Skill.isSharedWithSummon`)
// ---------------------------------------------------------------------------

/// Java `Summon.unSummon` → `storeEffect(true)` and `onSpawn` →
/// `restoreEffects()`: a servitor put away mid-session and summoned again
/// comes back with the buffs it left with, and their time left.
#[test]
fn a_servitor_summoned_again_comes_back_with_its_buffs() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let buff = servitor_wind_walk(1200);
    world.data.skill_data.insert_for_test(buff.clone());
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    effects::apply_continuous_effects(&mut world, OWNER, servitor, &buff, None);
    world.tick += 200 * 10;

    unsummon(&mut world, servitor);
    assert_eq!(
        stored_servitor_buffs(&world, 1111),
        Some(vec![(1144, 1000)]),
        "stored with the 1000 s it had left"
    );

    let back = summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    assert!(
        all_buff_ids(&world, back).contains(&1144),
        "and it came back buffed"
    );
    // A different summoning skill is a different entry.
    unsummon(&mut world, back);
    let other = summon_servitor(&mut world, OWNER, PANTHER, 2222, 1200, 0, 0).unwrap();
    assert!(
        !all_buff_ids(&world, other).contains(&1144),
        "another skill's servitor does not inherit it"
    );
}

/// A pet's buffs are kept by its collar (`_petEffects[controlObjectId]`).
#[test]
fn a_pet_summoned_again_comes_back_with_its_buffs() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let buff = servitor_wind_walk(1200);
    world.data.skill_data.insert_for_test(buff.clone());
    let pet = summoned_pet(&mut world);
    let collar = world
        .objects
        .get_component::<PetOf>(&pet)
        .unwrap()
        .collar_object_id;
    effects::apply_continuous_effects(&mut world, OWNER, pet, &buff, None);

    crate::game_loop::servitor::sync_pet_row(&mut world, OWNER);
    unsummon(&mut world, pet);
    assert_eq!(
        world
            .objects
            .get_component::<model::components::summons::StoredSummonEffects>(&OWNER)
            .unwrap()
            .0
            .pets
            .get(&collar)
            .map(Vec::len),
        Some(1),
        "stored under the collar"
    );

    park_collar(&mut world, collar);
    let back = summon_pet(&mut world, OWNER).unwrap();
    assert!(
        all_buff_ids(&world, back).contains(&1144),
        "and it came back buffed"
    );
}

/// `Summon.doDie` without Noblesse: `storeEffect(false)` clears the entry,
/// and `Playable.doDie` stops the buffs, so the next summon starts bare.
#[test]
fn a_servitor_that_died_comes_back_bare() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let buff = servitor_wind_walk(1200);
    world.data.skill_data.insert_for_test(buff.clone());
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    effects::apply_continuous_effects(&mut world, OWNER, servitor, &buff, None);
    // An earlier put-away left something stored.
    unsummon(&mut world, servitor);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    assert!(all_buff_ids(&world, servitor).contains(&1144));

    crate::game_loop::npc::npc_do_die(&mut world, servitor, OWNER);
    assert!(
        !all_buff_ids(&world, servitor).contains(&1144),
        "the death stopped its buffs"
    );
    assert_eq!(
        stored_servitor_buffs(&world, 1111),
        Some(vec![]),
        "and left it remembered with nothing"
    );
    // Summoning again replaces the corpse; the unsummon of a corpse stores
    // what it still carries, which is nothing.
    let back = summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    assert!(
        !all_buff_ids(&world, back).contains(&1144),
        "so it comes back bare"
    );
}

/// With `SummonStoreSkillCooltime` off nothing is stored or restored.
#[test]
fn summon_buffs_are_not_kept_with_the_config_off() {
    let (mut world, _db, _l) = servitor_world();
    world.cfg.character.summon_store_skill_cooltime = false;
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let buff = servitor_wind_walk(1200);
    world.data.skill_data.insert_for_test(buff.clone());
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    effects::apply_continuous_effects(&mut world, OWNER, servitor, &buff, None);
    unsummon(&mut world, servitor);
    assert_eq!(stored_servitor_buffs(&world, 1111), None);
    let back = summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    assert!(!all_buff_ids(&world, back).contains(&1144));
}

/// `CharSummonTable.restoreServitor` → `setLifeTimeRemaining(time)` runs
/// whatever the stored time: a servitor saved in its last moments does not
/// come back with a fresh lifetime.
#[test]
fn a_servitor_saved_with_no_time_left_does_not_get_a_fresh_lifetime() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    teach_summon_skill(&mut world, 1111);
    world
        .objects
        .get_component_mut::<model::components::summons::PlayerSummons>(&OWNER)
        .unwrap()
        .0 = vec![crate::model::rows::SummonRow {
        summon_skill_id: 1111,
        cur_hp: 100,
        cur_mp: 10,
        remaining_secs: 0,
    }];
    crate::game_loop::servitor::restore_servitor_on_login(&mut world, OWNER);
    let back = first_servitor(&world, OWNER).expect("restored");
    assert_eq!(
        world
            .objects
            .get_component::<ServitorOf>(&back)
            .unwrap()
            .expires_at_tick,
        world.tick,
        "its lifetime is what was stored: none"
    );
}

/// `Player.onActionRequest`: the summons that were out at logout come back
/// with the first deliberate action, not at `EnterWorld` — and an owner who
/// had both gets both (Java's second `!hasSummon()` test, after the servitor
/// it just restored, would drop the pet).
#[test]
fn summons_out_at_logout_come_back_with_the_first_action() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    teach_summon_skill(&mut world, 1111);
    let collar = give_collar(&mut world);
    wolf_with_exp_curve(&mut world);
    park_collar(&mut world, collar);
    summon_pet(&mut world, OWNER).unwrap();
    summon_servitor(&mut world, OWNER, PANTHER, 1111, 1200, 0, 0).unwrap();
    on_owner_leave_world(&mut world, OWNER);
    assert!(pet_of(&world, OWNER).is_none() && first_servitor(&world, OWNER).is_none());

    // Spawn protection is not what decides it: the first action restores
    // even once the window has gone.
    world
        .objects
        .get_component_mut::<Player>(&OWNER)
        .unwrap()
        .spawn_protect_end_tick = 0;
    crate::game_loop::combat::spawn_protection::on_action_request(&mut world, CID, OWNER);
    assert!(
        first_servitor(&world, OWNER).is_some(),
        "the servitor came back"
    );
    assert!(pet_of(&world, OWNER).is_some(), "and so did the pet");

    // Both restores were spent: putting them away and acting again brings
    // nothing back.
    let pet = pet_of(&world, OWNER).unwrap();
    let servitor = first_servitor(&world, OWNER).unwrap();
    unsummon(&mut world, pet);
    unsummon(&mut world, servitor);
    crate::game_loop::combat::spawn_protection::on_action_request(&mut world, CID, OWNER);
    assert!(pet_of(&world, OWNER).is_none() && first_servitor(&world, OWNER).is_none());
}

/// `Summon.unSummon`: a pet put away with things in its bag tells its owner
/// the collar is locked until the bag is emptied.
#[test]
fn putting_away_a_loaded_pet_warns_about_the_locked_collar() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet = summoned_pet(&mut world);
    unsummon(&mut world, pet);
    assert!(
        !has_sm(
            &drain(&mut rx),
            server_packets::sm_ids::THERE_ARE_ITEMS_IN_YOUR_PET_INVENTORY_RENDERING_YOU_UNABLE_TO_SELL_TRADE_DROP_PET_SUMMONING_ITEMS_PLEASE_EMPTY_YOUR_PET_INVENTORY
        ),
        "an empty bag says nothing"
    );

    let pet = summoned_pet_again(&mut world);
    {
        let World { data, objects, .. } = &mut world;
        objects
            .get_component_mut::<PetInventory>(&OWNER)
            .unwrap()
            .0
            .add_item(&data.item_data, 7_200_001, 2515, 3);
    }
    drain(&mut rx);
    unsummon(&mut world, pet);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::THERE_ARE_ITEMS_IN_YOUR_PET_INVENTORY_RENDERING_YOU_UNABLE_TO_SELL_TRADE_DROP_PET_SUMMONING_ITEMS_PLEASE_EMPTY_YOUR_PET_INVENTORY
    ));
}

/// Summon the Wolf from the collar [`summoned_pet`] already handed out.
fn summoned_pet_again(world: &mut World) -> i32 {
    let collar = world
        .objects
        .get_component::<Inventory>(&OWNER)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == WOLF_COLLAR)
        .unwrap()
        .object_id;
    park_collar(world, collar);
    summon_pet(world, OWNER).unwrap()
}
