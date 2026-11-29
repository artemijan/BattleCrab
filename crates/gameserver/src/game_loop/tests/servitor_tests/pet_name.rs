//! `RequestChangePetName`: the name-in-use read, the gates around it, and
//! the name's trip through `PetInfo`, the row and the collar's flag.

use super::*;
use crate::game_loop::servitor::pet_name;
use crate::model::components::summons::PetName;
use crate::network::server_packets::sm_ids;

fn name_body(name: &str) -> Vec<u8> {
    let mut w = commons::network::PacketWriter::new();
    w.write_string(name);
    w.into_bytes()
}

/// The name in `PetSummonInfo`: past the fixed head (99 bytes) to the first
/// string.
fn pet_info_name(pkts: &[Vec<u8>]) -> String {
    let p = pkts
        .iter()
        .rev()
        .find(|p| p[0] == server_packets::opcodes::PET_INFO)
        .expect("PetSummonInfo");
    commons::network::PacketReader::new(&p[99..])
        .read_string()
        .unwrap()
}

fn collar_flag(world: &World, collar: i32) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&OWNER)
        .unwrap()
        .by_object_id(collar)
        .unwrap()
        .custom_type2
}

fn sysmsgs(pkts: &[Vec<u8>]) -> Vec<i16> {
    pkts.iter().filter_map(|p| sysmsg_id(p)).collect()
}

/// A fresh pet has no name (not its template's); the request asks the db
/// with the species' collar id, and the answer names it: the collar flags,
/// `PetInfo` carries it, and the row stores it.
#[test]
fn an_unnamed_pet_is_named() {
    let (mut world, mut db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    // The derived test config leaves the template empty; the dist's is `.*`.
    world.cfg.server.pet_name_template = ".*".into();
    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    let pet = summon_pet(&mut world, OWNER).unwrap();
    assert_eq!(pet_info_name(&drain(&mut rx)), "", "not the template's");
    drain_db(&mut db);

    pet_name::handle_change_pet_name(&mut world, CID, &name_body("Fang"));
    let cmds = drain_db(&mut db);
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::CheckPetName { pet_oid, name, collar_item_id: WOLF_COLLAR, .. }
            if *pet_oid == pet && name == "Fang"
    )));

    pet_name::on_pet_name_checked(&mut world, CID, pet, "Fang".into(), false);
    let out = drain(&mut rx);
    assert_eq!(pet_info_name(&out), "Fang");
    assert_eq!(collar_flag(&world, collar), 1);

    crate::game_loop::servitor::sync_pet_row(&mut world, OWNER);
    assert_eq!(
        world.objects.get_component::<PlayerPets>(&OWNER).unwrap().0[&collar].name,
        "Fang"
    );

    // Named now: a second request stops at 695 without asking the db.
    pet_name::handle_change_pet_name(&mut world, CID, &name_body("Other"));
    assert_eq!(
        sysmsgs(&drain(&mut rx)),
        vec![sm_ids::YOU_CANNOT_SET_A_NAME_FOR_THE_GUARDIAN]
    );
    assert!(drain_db(&mut db).is_empty());
}

/// After the read: in use (584) before the length (plain text) before the
/// characters (591), and a pet gone meanwhile is left alone.
#[test]
fn the_name_checks_run_in_java_order() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    // The derived test config leaves the template empty; the dist's is `.*`.
    world.cfg.server.pet_name_template = ".*".into();
    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    let pet = summon_pet(&mut world, OWNER).unwrap();
    drain(&mut rx);

    pet_name::on_pet_name_checked(&mut world, CID, pet, "No".into(), true);
    assert_eq!(
        sysmsgs(&drain(&mut rx)),
        vec![sm_ids::THE_NAME_IS_ALREADY_IN_USE_BY_ANOTHER_GUARDIAN]
    );
    pet_name::on_pet_name_checked(&mut world, CID, pet, "No".into(), false);
    let out = drain(&mut rx);
    assert_eq!(
        out.iter().find_map(|p| sysmsg_text(p)).as_deref(),
        Some("Your pet's name can be up to 16 characters in length.")
    );
    pet_name::on_pet_name_checked(&mut world, CID, pet, "Bad Name".into(), false);
    assert_eq!(
        sysmsgs(&drain(&mut rx)),
        vec![sm_ids::THE_GUARDIAN_S_NAME_INCLUDES_PROHIBITED_CHARACTERS]
    );
    world.cfg.server.pet_name_template = "[A-Z][a-z]*".into();
    pet_name::on_pet_name_checked(&mut world, CID, pet, "fang".into(), false);
    assert_eq!(
        sysmsgs(&drain(&mut rx)),
        vec![sm_ids::THE_GUARDIAN_S_NAME_INCLUDES_PROHIBITED_CHARACTERS]
    );
    pet_name::on_pet_name_checked(&mut world, CID, pet + 1, "Fang".into(), false);
    assert_eq!(world.objects.get_component::<PetName>(&pet).unwrap().0, "");
    assert_eq!(collar_flag(&world, collar), 0);
}

/// `Pet.restore`'s `setName`: a stored name comes back and flags the
/// collar; a stored row without one clears a flagged collar.
#[test]
fn the_restore_brings_the_name_and_flag_back() {
    let (mut world, _db, _l) = servitor_world();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    put_saved(&mut world, saved_row(collar, 1, 0, 100, 300.0));
    park_collar(&mut world, collar);
    let pet = summon_pet(&mut world, OWNER).unwrap();
    assert_eq!(pet_info_name(&drain(&mut rx)), "Wolf");
    assert_eq!(
        world.objects.get_component::<PetName>(&pet).unwrap().0,
        "Wolf"
    );
    assert_eq!(collar_flag(&world, collar), 1);

    unsummon_servitor(&mut world, OWNER);
    world
        .objects
        .get_component_mut::<PlayerPets>(&OWNER)
        .unwrap()
        .0
        .get_mut(&collar)
        .unwrap()
        .name
        .clear();
    park_collar(&mut world, collar);
    summon_pet(&mut world, OWNER).unwrap();
    assert_eq!(collar_flag(&world, collar), 0);
}
