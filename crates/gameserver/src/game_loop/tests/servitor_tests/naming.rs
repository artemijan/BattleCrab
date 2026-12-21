//! `RequestChangePetName` (R12): the DB name check, Java's refusals, the
//! collar's named flag, the immediate save and the name on the wire.

use super::*;
use crate::game_loop::servitor::pet_name::on_pet_name_checked;
use crate::model::inventory::Inventory;

fn rename(world: &mut World, name: &str) {
    let mut w = PacketWriter::new();
    w.write_u8(crate::network::client_packets::opcodes::REQUEST_CHANGE_PET_NAME);
    w.write_string(name);
    on_packet(world, CID, w.into_bytes());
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

fn stored_name(world: &World, collar: i32) -> Option<String> {
    world
        .objects
        .get_component::<PlayerPets>(&OWNER)
        .and_then(|p| p.0.get(&collar))
        .and_then(|r| r.name.clone())
}

fn named_world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, mut db, _l) = servitor_world();
    // The dist's `PetNameTemplate`.
    world.cfg.server.pet_name_template = ".*".into();
    let mut rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    park_collar(&mut world, collar);
    summon_pet(&mut world, OWNER).unwrap();
    drain(&mut rx);
    drain_db(&mut db);
    (world, db, rx, collar)
}

#[test]
fn the_name_check_goes_to_the_db() {
    let (mut world, mut db, _rx, _collar) = named_world();
    rename(&mut world, "Rex");
    let cmds = drain_db(&mut db);
    assert!(cmds.iter().any(|c| matches!(
        c,
        db::DbCommand::CheckPetName { name, pet_item_id, .. } if name == "Rex" && *pet_item_id == WOLF_COLLAR
    )));
}

#[test]
fn a_free_valid_name_names_the_pet() {
    let (mut world, mut db, mut rx, collar) = named_world();
    on_pet_name_checked(&mut world, CID, "Rex".into(), false);
    assert_eq!(stored_name(&world, collar).as_deref(), Some("Rex"));
    assert_eq!(collar_flag(&world, collar), 1);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::StorePet { row, .. } if row.name.as_deref() == Some("Rex")
    )));
    let out = drain(&mut rx);
    let info = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::PET_INFO)
        .expect("PetInfo");
    assert!(contains_utf16(info, "Rex"), "the name is on the wire");
    // Named now: a second name is refused.
    rename(&mut world, "Max");
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_CANNOT_SET_THE_NAME_OF_THE_PET
    ));
}

#[test]
fn refusals() {
    let cases = [
        (
            "Rex",
            true,
            Some(server_packets::sm_ids::THIS_IS_ALREADY_IN_USE_BY_ANOTHER_PET),
        ),
        (
            "Re x",
            false,
            Some(server_packets::sm_ids::THERE_IS_A_SPACE_IN_THE_NAME),
        ),
        (
            "Rex!",
            false,
            Some(server_packets::sm_ids::AN_INVALID_CHARACTER_IS_INCLUDED_IN_THE_PET_S_NAME),
        ),
        ("Rx", false, None),
        ("Abcdefghijklmnopq", false, None),
    ];
    for (name, exists, sm) in cases {
        let (mut world, _db, mut rx, collar) = named_world();
        on_pet_name_checked(&mut world, CID, name.into(), exists);
        let out = drain(&mut rx);
        match sm {
            Some(id) => assert!(has_sm(&out, id), "{name}"),
            // Fixed (F127): Java names the pet after this message anyway.
            None => assert!(
                out.iter()
                    .any(|p| sysmsg_text(p).is_some_and(|t| t.contains("16 characters"))),
                "{name}"
            ),
        }
        assert_eq!(stored_name(&world, collar), None, "{name} not taken");
        assert_eq!(collar_flag(&world, collar), 0);
    }
}

#[test]
fn an_unnamed_pet_saves_null() {
    let (mut world, _db, _rx, collar) = named_world();
    crate::game_loop::servitor::pet::sync_pet_row(&mut world, OWNER);
    let row = world
        .objects
        .get_component::<PlayerPets>(&OWNER)
        .unwrap()
        .0
        .get(&collar)
        .cloned()
        .unwrap();
    assert_eq!(row.name, None, "Java stores getName(), null until named");
}

#[test]
fn a_restored_name_flags_the_collar() {
    let (mut world, _db, _l) = servitor_world();
    let _rx = ingame_caster(&mut world, CID, OWNER, 0, 0);
    let collar = give_collar(&mut world);
    put_saved(&mut world, saved_row(collar, 1, 0, 100, 100.0));
    park_collar(&mut world, collar);
    summon_pet(&mut world, OWNER).unwrap();
    assert_eq!(collar_flag(&world, collar), 1);
}
