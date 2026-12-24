//! `RequestChangePetName`: name an unnamed pet. Java's name-taken check is a
//! DB query, so the request goes out as `CheckPetName` and finishes in
//! [`on_pet_name_checked`].

use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::servitor::pet::{pet_name, pet_of};
use crate::model::components::summons::{PetOf, PlayerPets};
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// The pet's collar object id and item id.
fn collar_of(world: &World, pet_oid: i32, owner: i32) -> Option<(i32, i32)> {
    let collar = world
        .objects
        .get_component::<PetOf>(&pet_oid)?
        .collar_object_id;
    let item_id = crate::game_loop::character::inventory::item_id_of(world, owner, collar)?;
    Some((collar, item_id))
}

/// `pet.getName() != null && !pet.getName().equals("")`.
fn is_named(world: &World, owner: i32, collar: i32) -> bool {
    pet_name(world, owner, collar).is_some_and(|n| !n.is_empty())
}

/// `RequestChangePetName`, up to the DB check.
pub(crate) fn handle_request_change_pet_name(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let Some(name) = r.read_string() else {
        return;
    };
    let Some(owner) = world.player_oid(client_id) else {
        return;
    };
    // `getPet()` is pets only, so Java's `!pet.isPet()` branch never runs.
    let Some(pet_oid) = pet_of(world, owner) else {
        return;
    };
    let Some((collar, _)) = collar_of(world, pet_oid, owner) else {
        return;
    };
    if is_named(world, owner, collar) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_SET_THE_NAME_OF_THE_PET);
        return;
    }
    // `getPetItemsByNpc(pet.getTemplate().getId())`.
    let npc_id = world
        .objects
        .get_component::<crate::model::npc::Npc>(&pet_oid)
        .map(|n| n.npc_id);
    let Some(pet_item_id) = npc_id
        .and_then(|id| world.data.pet_data.get(id))
        .map(|t| t.item_id)
    else {
        return;
    };
    let _ = world.db.send(crate::db::DbCommand::CheckPetName {
        client_id,
        name,
        pet_item_id,
    });
}

/// Java `PetNameTable.isValidPetName`: letters and digits only, matching
/// `PetNameTemplate` in full (a broken pattern allows every name).
///
/// `Character.isLetterOrDigit` is the Unicode categories `L*` and `Nd`; Rust's
/// `char::is_alphanumeric` also takes `Nl`/`No` (Roman numerals, superscript
/// digits) and other alphabetic marks, so the categories are asked directly.
fn is_valid_pet_name(world: &World, name: &str) -> bool {
    static LETTER_OR_DIGIT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^[\p{L}\p{Nd}]*$").expect("a fixed pattern")
    });
    if !LETTER_OR_DIGIT.is_match(name) {
        return false;
    }
    match regex::Regex::new(&format!("^(?:{})$", world.cfg.server.pet_name_template)) {
        Ok(re) => re.is_match(name),
        Err(_) => true,
    }
}

/// The rest of `RequestChangePetName`, once the DB answered.
pub(crate) fn on_pet_name_checked(world: &mut World, client_id: u32, name: String, exists: bool) {
    let Some(owner) = world.player_oid(client_id) else {
        return;
    };
    let Some(pet_oid) = pet_of(world, owner) else {
        return;
    };
    let Some((collar, _)) = collar_of(world, pet_oid, owner) else {
        return;
    };
    if is_named(world, owner, collar) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_SET_THE_NAME_OF_THE_PET);
        return;
    }
    if exists {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THIS_IS_ALREADY_IN_USE_BY_ANOTHER_PET,
        );
        return;
    }
    let len = name.encode_utf16().count();
    if !(3..=16).contains(&len) {
        // Fixed (F127): Java sends this and names the pet anyway.
        send_message(
            world,
            client_id,
            "Your pet's name can be up to 16 characters in length.",
        );
        return;
    }
    if name.contains(' ') {
        send_sm_bare_to_client(world, client_id, sm_ids::THERE_IS_A_SPACE_IN_THE_NAME);
        return;
    }
    if !is_valid_pet_name(world, &name) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AN_INVALID_CHARACTER_IS_INCLUDED_IN_THE_PET_S_NAME,
        );
        return;
    }
    // `pet.setName(name)`: the stored name, and the collar flagged named.
    crate::game_loop::servitor::pet::sync_pet_row(world, owner);
    if let Some(row) = world
        .objects
        .get_component_mut::<PlayerPets>(&owner)
        .and_then(|p| p.0.get_mut(&collar))
    {
        row.name = Some(name);
    }
    sync_collar_flag(world, owner, collar, true);
    // `storeMe()`: saved at once.
    if let Some(row) = world
        .objects
        .get_component::<PlayerPets>(&owner)
        .and_then(|p| p.0.get(&collar).cloned())
    {
        let _ = world.db.send(crate::db::DbCommand::StorePet {
            owner_id: owner,
            row,
        });
    }
    // `updateAndBroadcastStatus(1)`.
    crate::game_loop::servitor::send_pet_info(
        world,
        owner,
        pet_oid,
        crate::game_loop::servitor::PetInfoKind::Default,
    );
    crate::game_loop::servitor::broadcast_summon_info(world, pet_oid, false);
}

/// Java `Pet.setName`'s collar half: `customType2` is 1 for a named pet, 0
/// otherwise; a change is saved and shown.
pub(crate) fn sync_collar_flag(world: &mut World, owner: i32, collar: i32, named: bool) {
    let flag = i32::from(named);
    let current = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&owner)
        .and_then(|inv| inv.by_object_id(collar))
        .map(|i| i.custom_type2);
    if current != Some(1 - flag) {
        return;
    }
    let change = world
        .objects
        .get_component_mut::<crate::model::inventory::Inventory>(&owner)
        .and_then(|inv| inv.set_custom_type2(collar, flag));
    if let Some(change) = change {
        crate::game_loop::character::inventory::send_inventory_update(world, owner, vec![change]);
    }
}
