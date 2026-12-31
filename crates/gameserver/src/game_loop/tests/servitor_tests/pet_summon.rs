use super::*;
use commons::number::ToNumber;
use network::enter_world::OwnerRows;

#[test]
fn a_collar_summons_its_pet() {
    let (mut world, _rx) = owner_world();
    let (collar, pet) = collar_and_wolf(&mut world);

    let link = world.comp::<PetOf>(pet);
    assert_eq!(
        link.collar_object_id, collar,
        "bound to this collar, not the item type"
    );
    assert_eq!(link.fed, 248, "starts on a full food bar from PetData");
    assert_eq!(pet_of(&world, OWNER), Some(pet));
}

#[test]
fn a_pet_follows_like_a_servitor() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet = plain_wolf(&mut world);

    assert!(world.comp::<ServitorOf>(pet).following);
    world.position_mut(OWNER).x = 900;
    servitor_follow_tick(&mut world, pet);
    assert!(world.objects.get_component::<Movement>(&pet).is_some());
}

#[test]
fn a_collar_summons_once_and_only_from_the_inventory() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    assert_eq!(summon_pet(&mut world, OWNER), None, "nothing parked");

    park_collar(&mut world, collar);
    let first = summon_pet(&mut world, OWNER).unwrap();
    assert!(
        world.player(OWNER).pending_pet_collar.is_none(),
        "the holder was taken"
    );
    park_collar(&mut world, collar);
    assert_eq!(summon_pet(&mut world, OWNER), None, "one pet at a time");
    assert_eq!(
        pet_of(&world, OWNER),
        Some(first),
        "the first one is untouched"
    );

    unsummon(&mut world, first);
    world.player_mut(OWNER).pending_pet_collar = None;
    assert_eq!(
        summon_pet(&mut world, OWNER),
        None,
        "nothing parked any more"
    );
    park_collar(&mut world, collar);
    world.bag_mut(OWNER).remove_item(WOLF_COLLAR, 1);
    assert_eq!(summon_pet(&mut world, OWNER), None, "no collar, no pet");
}

/// The summon type is 1 for a servitor and 2 for a pet in every packet that
/// names a summon; `PetDelete` carries it as its first int.
#[test]
fn every_packet_tells_a_pet_from_a_servitor() {
    use server_packets::opcodes::{PET_DELETE, PET_INFO};
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let summons: [(fn(&mut World) -> i32, u8); 2] = [
        (
            |world| summon_servitor(world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap(),
            1,
        ),
        (plain_wolf, 2),
    ];
    for (summon, summon_type) in summons {
        drain(&mut rx);
        let oid = summon(&mut world);
        let sent = drain(&mut rx);
        let info = sent
            .iter()
            .find(|p| p[0] == PET_INFO)
            .expect("PetInfo sent");
        assert_eq!(info[1], summon_type, "PetInfo");

        let view = crate::game_loop::party::member_view(&world, OWNER).unwrap();
        assert_eq!(view.summons.len(), 1);
        assert_eq!(view.summons[0].summon_type, summon_type, "the party window");

        unsummon(&mut world, oid);
        let sent = drain(&mut rx);
        let delete = sent.iter().find(|p| p[0] == PET_DELETE).expect("PetDelete");
        assert_eq!(
            delete[1..5],
            i32::from(summon_type).to_le_bytes(),
            "PetDelete"
        );
        assert_eq!(delete[5..9], oid.to_le_bytes());
    }
}

fn wolf_out_and_a_spare_collar(world: &mut World) -> (i32, i32) {
    // `give_collar` does not register the collar's own `ItemTemplate`; without
    // it the sell filter drops the collar and giving it to the pet is refused
    // before the gates under test.
    let mut tmpl = data::item_data::template::ItemTemplate::default();
    tmpl.item_id = WOLF_COLLAR;
    tmpl.name = "Wolf Collar".into();
    tmpl.is_sellable = true;
    tmpl.price = 100;
    world.data.item_data.insert_for_test(tmpl);
    let (collar, _pet) = collar_and_wolf(world);
    let spare = collar + 1;
    give_item(world, OWNER, spare, WOLF_COLLAR, 1);
    assert_ne!(collar, spare, "two distinct collar instances");
    (collar, spare)
}

#[test]
fn the_collar_cannot_be_given_to_its_own_pet() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let (collar, spare) = wolf_out_and_a_spare_collar(&mut world);

    let give = |world: &mut World, object_id: i32| {
        world.tick += 100;
        let body = item_count_body(object_id, 1);
        crate::game_loop::servitor::handle_give_item_to_pet(world, CID, &body);
        let in_bag = world.comp::<PetInventory>(OWNER).0.count_of(WOLF_COLLAR);
        let still_held = world.bag(OWNER).by_object_id(object_id).is_some();
        (in_bag, still_held)
    };
    assert_eq!(give(&mut world, collar), (0, true), "the pet's own collar");
    assert_eq!(give(&mut world, spare), (1, false), "another one goes in");
}

#[test]
fn a_pet_is_not_a_summon_target() {
    use crate::game_loop::skills::cast::target::{SILENT_REFUSAL, resolve_cast_target};

    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    summoned_pet(&mut world);
    let heal = Skill {
        id: 9425,
        level: 1,
        target_type: TargetType::Summon,
        ..Default::default()
    };
    let resolve = |world: &World| {
        let caster = world.player(OWNER);
        let pos = world.position(OWNER);
        resolve_cast_target(world, caster, pos, None, &heal, false, false)
    };

    assert!(pet_of(&world, OWNER).is_some(), "the pet is out");
    assert_eq!(resolve(&world), Err(SILENT_REFUSAL), "and is no target");

    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 1200, 0, 0).unwrap();
    assert_eq!(resolve(&world), Ok(servitor), "a servitor beside it is");
}

#[test]
fn the_summoned_pets_collar_is_not_offered_for_sale() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let (collar, _spare) = wolf_out_and_a_spare_collar(&mut world);

    let sell_entry_count = |world: &World, active: Option<i32>| -> i16 {
        let inv = world.bag(OWNER);
        let pkt = network::trade::ex_buy_sell_list_sell(
            inv,
            &[],
            &world.data,
            false,
            active,
            &OwnerRows::default(),
        );
        // u8 opcode + i16 ex-opcode + i32 type + i32 slots, then the i16 count.
        i16::from_le_bytes([pkt[11], pkt[12]])
    };

    let active = crate::game_loop::servitor::active_pet_collar(&world, OWNER);
    assert_eq!(active, Some(collar), "the summoned pet's own collar");

    let unguarded = sell_entry_count(&world, None);
    let guarded = sell_entry_count(&world, active);
    assert!(
        unguarded >= 2,
        "baseline: both collars are offered when nothing is excluded (got {unguarded})"
    );
    assert_eq!(
        guarded,
        unguarded - 1,
        "exactly one entry — the summoned pet's collar — is withheld, so a \
         spare of the same item id stays sellable"
    );
}

#[test]
fn unsummoning_releases_the_collar_for_sale() {
    let (mut world, _rx) = owner_world();
    let (collar, pet) = collar_and_wolf(&mut world);
    assert_eq!(
        crate::game_loop::servitor::active_pet_collar(&world, OWNER),
        Some(collar)
    );

    unsummon(&mut world, pet);

    assert_eq!(
        crate::game_loop::servitor::active_pet_collar(&world, OWNER),
        None,
        "no pet out — nothing is locked"
    );
}

#[test]
fn the_pet_window_orders_reach_the_pet() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let pet = plain_wolf(&mut world);
    add_test_npc(&mut world, FOE, PANTHER, "Monster", 20, 200, 0, 0);
    world.objects.add_components(&OWNER, TargetRef(Some(FOE)));

    handle_pet_action(&mut world, CID, OWNER, "PetAttack", 0, false, false);
    assert!(
        hate_on(&world, pet, FOE) > 0.0,
        "PetAttack takes the target"
    );
    assert!(
        !world.comp::<ServitorOf>(pet).following,
        "and stops trailing"
    );

    handle_pet_action(&mut world, CID, OWNER, "PetStop", 0, false, false);
    assert_eq!(hate_on(&world, pet, FOE), 0.0, "PetStop drops the target");
    assert!(
        world.comp::<ServitorOf>(pet).following,
        "and resumes following"
    );

    handle_pet_action(&mut world, CID, OWNER, "PetHold", 0, false, false);
    assert!(
        !world.comp::<ServitorOf>(pet).following,
        "PetHold toggles the follow off"
    );
}

#[test]
fn unsummoning_a_pet_refuses_in_combat_and_otherwise_stores_it() {
    let (mut world, _rx) = owner_world();
    let (collar, pet) = collar_and_wolf(&mut world);

    world
        .comp_mut::<model::components::combat::AttackState>(OWNER)
        .stance_until_tick = world.tick + 100;
    handle_pet_action(&mut world, CID, OWNER, "UnsummonPet", 0, false, false);
    assert!(pet_of(&world, OWNER).is_some(), "refused mid-fight");

    world
        .comp_mut::<model::components::combat::AttackState>(OWNER)
        .stance_until_tick = 0;
    // Above the wolf's 55 % hunger limit: below it the "hungry" refusal fires
    // first.
    world.comp_mut::<PetOf>(pet).fed = 200;
    handle_pet_action(&mut world, CID, OWNER, "UnsummonPet", 0, false, false);

    assert!(pet_of(&world, OWNER).is_none(), "the pet is put away");
    assert_eq!(
        world
            .objects
            .get_component::<PlayerPets>(&OWNER)
            .and_then(|p| p.0.get(&collar))
            .map(|r| r.fed),
        Some(200),
        "and its state was stored on the way out"
    );
}

#[test]
fn using_a_collar_item_summons_the_pet() {
    let (mut world, _db, _l) = servitor_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);

    assert!(pet_of(&world, OWNER).is_none(), "no pet before the click");
    items::use_equipable_item(&mut world, CID, OWNER, collar);
    advance_ticks(&mut world, 60);

    assert!(
        pet_of(&world, OWNER).is_some(),
        "using the collar brings the wolf out"
    );
}

fn owner_with_a_real_collar() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, _db, _l) = servitor_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    let (mut world, rx) = with_caster(world, OWNER);
    let collar = give_collar(&mut world);
    (world, rx, collar)
}

#[test]
fn a_second_collar_click_is_refused_while_a_pet_is_out() {
    let (mut world, mut rx, collar) = owner_with_a_real_collar();
    items::use_equipable_item(&mut world, CID, OWNER, collar);
    advance_ticks(&mut world, 60);
    let first = pet_of(&world, OWNER).expect("summoned");
    drain(&mut rx);

    items::use_equipable_item(&mut world, CID, OWNER, collar);
    advance_ticks(&mut world, 60);

    assert_eq!(
        pet_of(&world, OWNER),
        Some(first),
        "the same pet is still out, not a second one"
    );
    assert!(
        has_system_message(
            &drain(&mut rx),
            server_packets::sm_ids::YOU_ALREADY_HAVE_A_PET
        ),
        "and the owner is told they already have one"
    );
}

#[test]
fn a_seated_player_cannot_use_a_collar() {
    let (mut world, mut rx, collar) = owner_with_a_real_collar();
    world.player_mut(OWNER).sitting = true;
    drain(&mut rx);

    items::use_equipable_item(&mut world, CID, OWNER, collar);
    advance_ticks(&mut world, 60);

    assert!(pet_of(&world, OWNER).is_none(), "refused while seated");
    assert!(has_system_message(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_CANNOT_MOVE_WHILE_SITTING
    ));

    world.player_mut(OWNER).sitting = false;
    items::use_equipable_item(&mut world, CID, OWNER, collar);
    advance_ticks(&mut world, 60);
    assert!(pet_of(&world, OWNER).is_some(), "standing, it works");
}

#[test]
fn pet_info_carries_the_exp_bar() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    let mut t = world.data.pet_data.get(WOLF_NPC).unwrap().clone();
    for (lvl, exp) in [(1, 0), (2, 1_000)] {
        let mut row = t.levels.get(&1).unwrap().clone();
        row.exp = exp;
        t.levels.insert(lvl, row);
    }
    world.data.pet_data.insert_for_test(t);
    park_collar(&mut world, collar);
    let pet = summon_pet(&mut world, OWNER).unwrap();
    let npc_id = crate::game_loop::npc::npc_id_of(&world, pet).unwrap();
    let (level, this_level, next_level) = {
        let p = world.comp::<PetOf>(pet);
        let t = world.data.pet_data.get(npc_id).unwrap();
        (
            p.level,
            t.exp_for_level(p.level),
            t.exp_for_level(p.level + 1),
        )
    };
    let exp = this_level + 7;
    {
        let p = world.comp_mut::<PetOf>(pet);
        p.exp = exp;
        p.sp = 1234;
    }
    let _ = drain(&mut rx);
    crate::game_loop::servitor::send_pet_info(
        &world,
        OWNER,
        pet,
        crate::game_loop::servitor::PetInfoKind::Default,
    );
    let pkt = drain(&mut rx)
        .into_iter()
        .find(|p| p.first() == Some(&server_packets::opcodes::PET_INFO))
        .expect("PetInfo");
    let mut want = Vec::new();
    want.extend_from_slice(&1234i64.to_le_bytes());
    want.push(level.to_u8());
    want.extend_from_slice(&exp.to_le_bytes());
    want.extend_from_slice(&this_level.to_le_bytes());
    want.extend_from_slice(&next_level.to_le_bytes());
    want.extend_from_slice(&0i32.to_le_bytes());
    let at = pkt
        .windows(want.len())
        .position(|w| w == want.as_slice())
        .expect("sp, level, exp, the bar's ends and an empty bag");
    let max_load = i32::from_le_bytes(
        pkt[at + want.len()..at + want.len() + 4]
            .try_into()
            .unwrap(),
    );
    assert!(max_load > 0, "a pet has a max load");
    assert_eq!((this_level, next_level), (0, 1_000));
}

#[test]
fn summoning_stamps_the_pets_level_onto_its_collar() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    wolf_with_exp_curve(&mut world);
    park_collar(&mut world, collar);
    put_saved(&mut world, saved_row(collar, 3, 20_000, 100, 42.0));

    summon_pet(&mut world, OWNER).unwrap();

    assert_eq!(
        world.bag(OWNER).by_object_id(collar).unwrap().enchant_level,
        3
    );
}
