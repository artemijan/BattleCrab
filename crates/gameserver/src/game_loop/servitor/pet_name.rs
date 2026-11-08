//! `RequestChangePetName` (0x93): naming an unnamed pet.
//!
//! Java runs the gates in one go, `doesPetNameExist` included, which is a
//! blocking `pets`⋈`items` read. Here that read is a `DbCommand`, so the
//! handler stops at it and [`on_pet_name_checked`] picks up with the rest
//! once it answers; the gates before it run again there, for the pet out at
//! that moment, because the pet may have gone or been named meanwhile.
//!
//! As Java writes it:
//! - the name-in-use check runs **before** the length and character checks,
//!   and only against the collar item of the pet's species
//!   (`getPetItemsByNpc`), not every collar;
//! - it reads the stored rows only: a name given since the owner's last save
//!   is not seen;
//! - the length message is plain text ("up to 16 characters") though the
//!   check is 3–16, Java's own commented-out sysmsg says 8.

use commons::network::PacketReader;
use regex::Regex;

use super::pet::pet_of;
use crate::game_loop::helpers;
use crate::model::components::summons::{PetName, PetOf};
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// The gates before the name-in-use read: the pet out, a pet, unnamed.
/// `None` when one refused (its message sent).
fn unnamed_pet(world: &World, client_id: u32, player: i32) -> Option<i32> {
    let pet = pet_of(world, player)?;
    if world.objects.get_component::<PetOf>(&pet).is_none() {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_A_GUARDIAN);
        return None;
    }
    if world
        .objects
        .get_component::<PetName>(&pet)
        .is_some_and(|n| !n.0.is_empty())
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_SET_A_NAME_FOR_THE_GUARDIAN,
        );
        return None;
    }
    Some(pet)
}

/// `RequestChangePetName.runImpl` up to `doesPetNameExist`.
pub(crate) fn handle_change_pet_name(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(name) = PacketReader::new(body).read_string() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pet) = unnamed_pet(world, client_id, player) else {
        return;
    };
    let Some(collar_item_id) = crate::game_loop::npc::npc_id_of(world, pet)
        .and_then(|id| world.data.pet_data.get(id))
        .map(|t| t.item_id)
    else {
        return;
    };
    let _ = world.db.send(crate::db::DbCommand::CheckPetName {
        client_id,
        pet_oid: pet,
        name,
        collar_item_id,
    });
}

/// `PetNameTable.isValidPetName`: letters and digits only
/// (`Character.isLetterOrDigit`), then the whole name against
/// `PetNameTemplate`; a template that does not compile is Java's `.*`.
fn is_valid_pet_name(template: &str, name: &str) -> bool {
    if name.is_empty() || !name.chars().all(char::is_alphanumeric) {
        return false;
    }
    Regex::new(&format!("^(?:{template})$")).map_or(true, |re| re.is_match(name))
}

/// The rest of `runImpl` once the name-in-use read answers.
pub(crate) fn on_pet_name_checked(
    world: &mut World,
    client_id: u32,
    pet_oid: i32,
    name: String,
    exists: bool,
) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(pet) = unnamed_pet(world, client_id, player) else {
        return;
    };
    if pet != pet_oid {
        return;
    }
    if exists {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_NAME_IS_ALREADY_IN_USE_BY_ANOTHER_GUARDIAN,
        );
        return;
    }
    // `String.length()`: UTF-16 units.
    let len = name.encode_utf16().count();
    if !(3..=16).contains(&len) {
        helpers::send_message(
            world,
            client_id,
            "Your pet's name can be up to 16 characters in length.",
        );
        return;
    }
    if !is_valid_pet_name(&world.cfg.server.pet_name_template, &name) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_GUARDIAN_S_NAME_INCLUDES_PROHIBITED_CHARACTERS,
        );
        return;
    }
    // `pet.setName(_name)`: the collar is flagged, then the name set.
    if let Some(collar) = world
        .objects
        .get_component::<PetOf>(&pet)
        .map(|p| p.collar_object_id)
    {
        super::essence::flag_collar_name(world, player, collar, true);
    }
    if let Some(n) = world.objects.get_component_mut::<PetName>(&pet) {
        n.0 = name;
    }
    // `updateAndBroadcastStatus(1)`.
    crate::game_loop::skills::effects::refresh_summon_info(world, pet);
}
