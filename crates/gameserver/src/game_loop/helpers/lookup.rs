use crate::game_loop::npc;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use commons::network::{PacketReader, ReadField};
use data::model;
use data::model::Player;
use data::model::components::space::InstanceId;
use data::model::npc::Npc;
pub(crate) fn client_for_player(world: &World, player_object_id: i32) -> Option<u32> {
    world.clients.client_of_player(player_object_id)
}

pub(crate) fn player_ip(world: &World, object_id: i32) -> Option<String> {
    let session = world.clients.session_of_player(object_id);
    session.map(|s| s.addr().ip().to_string())
}

pub(crate) fn maybe_object_name(world: &World, oid: i32) -> Option<String> {
    if let Some(p) = world.objects.get_component::<Player>(&oid) {
        return Some(p.name.clone());
    }
    if let Some(npc) = world.objects.get_component::<Npc>(&oid)
        && let Some(t) = world.data.npc_data.get(npc.npc_id)
    {
        return Some(t.name.clone());
    }
    if let Some(door) = world.objects.get_component::<model::door::Door>(&oid)
        && let Some(t) = world.data.door_data.get(door.door_id)
    {
        return Some(t.name.clone());
    }
    None
}

pub(crate) fn object_name(world: &World, oid: i32) -> String {
    maybe_object_name(world, oid).unwrap_or(oid.to_string())
}

pub(crate) fn player_of(world: &World, client_id: u32) -> Option<i32> {
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => Some(s.player_object_id()),
        _ => None,
    }
}

pub(crate) fn player_and_fields<T: ReadField>(
    world: &World,
    client_id: u32,
    body: &[u8],
) -> Option<(i32, T)> {
    let (player, fields, _) = player_fields_and_rest(world, client_id, body)?;
    Some((player, fields))
}

pub(crate) fn player_and_ints<const N: usize>(
    world: &World,
    client_id: u32,
    body: &[u8],
) -> Option<(i32, [i32; N])> {
    let player = player_of(world, client_id)?;
    Some((player, PacketReader::new(body).read_i32_array()?))
}

pub(crate) fn client_player(world: &World, client_id: u32) -> Option<&Player> {
    player(world, player_of(world, client_id)?)
}

pub(crate) fn player_fields_and_rest<'a, T: ReadField>(
    world: &World,
    client_id: u32,
    body: &'a [u8],
) -> Option<(i32, T, PacketReader<'a>)> {
    let player = player_of(world, client_id)?;
    let mut reader = PacketReader::new(body);
    let fields = reader.read()?;
    Some((player, fields, reader))
}

pub(crate) fn nth_arg<T: std::str::FromStr>(args: &[&str], n: usize) -> Option<T> {
    args.get(n).and_then(|s| s.parse().ok())
}

/// Also answers for offline characters; an unknown one is not a GM.
pub(crate) fn is_gm(world: &World, object_id: i32) -> bool {
    match world.objects.get_component::<Player>(&object_id) {
        Some(p) => p.is_gm(&world.data),
        None => world
            .char_access_levels
            .get(&object_id)
            .is_some_and(|&level| world.data.admin.is_gm(level)),
    }
}

pub(crate) fn update_admin_flags(
    world: &mut World,
    object_id: i32,
    edit: impl FnOnce(&mut model::components::player::AdminFlags),
) {
    let mut flags = world.comp_or_default(object_id);
    edit(&mut flags);
    world.objects.add_components(&object_id, flags);
}

/// NPCs get `Reuses` only on the first stamp: a plain `get_component_mut` write
/// is a silent no-op on them and the cooldown never applies.
pub(crate) fn reuses_mut(
    world: &mut World,
    object_id: i32,
) -> Option<&mut model::components::skills::Reuses> {
    world.comp_or_insert(object_id)
}

pub(crate) fn player_var<'a>(world: &'a World, object_id: i32, key: &str) -> Option<&'a str> {
    world
        .objects
        .get_component::<model::components::player::PlayerVariables>(&object_id)
        .and_then(|v| v.0.get(key))
        .map(String::as_str)
}

pub(crate) fn player_var_int(world: &World, object_id: i32, key: &str, default: i32) -> i32 {
    world
        .objects
        .get_component::<model::components::player::PlayerVariables>(&object_id)
        .map_or(default, |v| v.get_int(key, default))
}

/// `false` when the character is not in the world: the write went nowhere.
pub(crate) fn set_player_var(
    world: &mut World,
    object_id: i32,
    key: &str,
    value: impl Into<String>,
) -> bool {
    match world
        .objects
        .get_component_mut::<model::components::player::PlayerVariables>(&object_id)
    {
        Some(v) => {
            v.0.insert(key.to_string(), value.into());
            true
        }
        None => false,
    }
}

pub(crate) fn set_player_var_int(world: &mut World, object_id: i32, key: &str, value: i32) -> bool {
    set_player_var(world, object_id, key, value.to_string())
}

/// Written through at once, not left to the autosave.
pub(crate) fn set_account_var(world: &mut World, object_id: i32, key: &str, value: String) {
    let Some(account) = account_name(world, object_id) else {
        return;
    };
    if let Some(v) = world
        .objects
        .get_component_mut::<model::components::player::AccountVariables>(&object_id)
    {
        v.0.insert(key.to_string(), value.clone());
    } else {
        let mut v = model::components::player::AccountVariables::default();
        v.0.insert(key.to_string(), value.clone());
        world.objects.add_components(&object_id, v);
    }
    let _ = world.db.send(db::DbCommand::StoreAccountVar {
        account_name: account,
        var: key.to_string(),
        value,
    });
}

pub(crate) fn unset_account_var(world: &mut World, object_id: i32, key: &str) {
    let Some(account) = account_name(world, object_id) else {
        return;
    };
    let removed = world
        .objects
        .get_component_mut::<model::components::player::AccountVariables>(&object_id)
        .is_some_and(|v| v.0.remove(key).is_some());
    if removed {
        let _ = world.db.send(db::DbCommand::DeleteAccountVar {
            account_name: account,
            var: key.to_string(),
        });
    }
}

pub(crate) fn account_var(world: &World, object_id: i32, key: &str) -> Option<String> {
    world
        .objects
        .get_component::<model::components::player::AccountVariables>(&object_id)
        .and_then(|v| v.0.get(key).cloned())
}

pub(crate) fn unset_player_var(world: &mut World, object_id: i32, key: &str) {
    if let Some(v) = world
        .objects
        .get_component_mut::<model::components::player::PlayerVariables>(&object_id)
    {
        v.0.remove(key);
    }
}

pub(crate) fn player_or_npc_name(world: &World, object_id: i32) -> Option<String> {
    if let Some(p) = world.objects.get_component::<Player>(&object_id) {
        return Some(p.name.clone());
    }
    let npc = world.objects.get_component::<Npc>(&object_id)?;
    Some(npc.template(&world.data)?.name.clone())
}

pub(crate) fn is_teleporting(world: &World, object_id: i32) -> bool {
    world.comp_is::<Player>(object_id, |p| p.teleporting)
}

pub(crate) fn is_playable(world: &World, object_id: i32) -> bool {
    world.objects.has_component::<Player>(&object_id)
        || world
            .objects
            .has_component::<model::components::summons::PetOf>(&object_id)
        || world
            .objects
            .has_component::<model::components::summons::ServitorOf>(&object_id)
}

/// Not a summon (those are NPC objects too) and not a door.
pub(crate) fn is_npc(world: &World, oid: i32) -> bool {
    world.objects.has_component::<Npc>(&oid)
        && !world
            .objects
            .has_component::<model::components::summons::ServitorOf>(&oid)
}

pub(crate) fn player_name(world: &World, object_id: i32) -> Option<String> {
    world.comp_opt::<Player>(object_id).map(|p| p.name.clone())
}

pub(crate) fn account_name(world: &World, object_id: i32) -> Option<String> {
    let player = world.comp_opt::<Player>(object_id)?;
    Some(player.account.clone())
}

pub(crate) fn are_two_players(world: &World, a: i32, b: i32) -> bool {
    a != b && world.has::<Player>(a) && world.has::<Player>(b)
}

pub(crate) fn shown_name_or_empty(world: &World, object_id: i32) -> String {
    player(world, object_id).map_or_else(String::new, |p| p.shown_name().to_string())
}

pub(crate) fn player_name_or_empty(world: &World, object_id: i32) -> String {
    player_name(world, object_id).unwrap_or_default()
}

pub(crate) fn format_amount(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if value < 0 {
        out.push('-');
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
pub fn player(world: &World, object_id: i32) -> Option<&Player> {
    world.objects.get_component::<Player>(&object_id)
}

pub(crate) fn player_race(world: &World, object_id: i32) -> Option<data::enums::Race> {
    player(world, object_id).and_then(|p| data::enums::Race::from_ordinal(p.race))
}

pub(crate) fn player_race_or_human(world: &World, object_id: i32) -> data::enums::Race {
    player_race(world, object_id).unwrap_or(data::enums::Race::Human)
}

pub(crate) fn level_of(world: &World, object_id: i32) -> Option<i32> {
    if let Some(p) = player(world, object_id) {
        return Some(p.level);
    }
    npc::lvl_of_npc(world, object_id)
}

pub(crate) fn get_others_in_matching_room(
    world: &World,
    room_id: i32,
    player_oid: i32,
) -> Vec<i32> {
    world.matching_rooms.get(room_id).map_or_default(|r| {
        r.all_members()
            .into_iter()
            .filter(|&o| o != player_oid)
            .collect()
    })
}

/// 0 is the overworld.
pub(crate) fn instance_of(world: &World, object_id: i32) -> i32 {
    world.comp_or(object_id, 0, |i: &InstanceId| i.0)
}

pub(crate) fn is_invisible(world: &World, object_id: i32) -> bool {
    use data::model::components::space::HiddenNpc;
    world.admin_flags(object_id).hidden || world.has::<HiddenNpc>(object_id)
}

pub(crate) fn has_item_request(world: &World, object_id: i32) -> bool {
    use data::model::components::commerce::{
        CompoundRequest, EnchantItemAttributeRequest, EnchantRequest, ShapeShiftRequest,
    };
    world.objects.has_component::<CompoundRequest>(&object_id)
        || world.objects.has_component::<EnchantRequest>(&object_id)
        || world
            .objects
            .has_component::<EnchantItemAttributeRequest>(&object_id)
        || world.objects.has_component::<ShapeShiftRequest>(&object_id)
}

pub(crate) fn allows_transaction(world: &World, object_id: i32) -> bool {
    world.comp_is::<Player>(object_id, |p| {
        p.access_level_def(&world.data).allow_transaction
    })
}

#[cfg(test)]
mod tests {
    use crate::game_loop::helpers::format_amount;

    #[test]
    fn formats_thousands() {
        assert_eq!(format_amount(0), "0");
        assert_eq!(format_amount(999), "999");
        assert_eq!(format_amount(1_000), "1,000");
        assert_eq!(format_amount(200_000), "200,000");
        assert_eq!(format_amount(1_234_567), "1,234,567");
        assert_eq!(format_amount(-4_200), "-4,200");
    }
}
