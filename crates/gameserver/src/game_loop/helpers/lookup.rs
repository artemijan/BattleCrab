//! Object/session/name/template lookups.

use crate::game_loop::npc;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use commons::network::{PacketReader, ReadField};
use data::model;
use data::model::Player;
use data::model::components::space::InstanceId;
use data::model::npc::Npc;
/// The client id of the in-game session linked to a `Player`, or `None` if
/// they've disconnected since the task was scheduled (dead-id ⇒ no-op, per
/// the scheduler's contract).
///
/// O(1): [`crate::game_loop::session::ClientTable`] keeps the object-id → client-id
/// reverse index. This used to scan every connected session.
pub(crate) fn client_for_player(world: &World, player_object_id: i32) -> Option<u32> {
    world.clients.client_of_player(player_object_id)
}

/// `Player.getIPAddress`: the address of the player's client, `None` when they
/// have none.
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
    // `Door.getName()`: the template's name.
    if let Some(door) = world.objects.get_component::<model::door::Door>(&oid)
        && let Some(t) = world.data.door_data.get(door.door_id)
    {
        return Some(t.name.clone());
    }
    None
}

/// Java `WorldObject.getName()` for GM feedback — player name, else the NPC
/// template name, else the object id.
pub(crate) fn object_name(world: &World, oid: i32) -> String {
    maybe_object_name(world, oid).unwrap_or(oid.to_string())
}

/// The object id of the player driven by `client_id`, or `None` when that
/// session is not `InGame` (still logging in, in the lobby, or already gone).
///
/// The inverse of [`client_for_player`], and the first line of nearly every
/// packet handler — Java reaches the same state through `GameClient.getPlayer()`.
pub(crate) fn player_of(world: &World, client_id: u32) -> Option<i32> {
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => Some(s.player_object_id()),
        _ => None,
    }
}

/// How a packet handler begins: the player behind the client and the packet's
/// first fields, `(player, (item_oid, count))`. `None` when the client has no
/// player in the game or the packet is too short; the handler does nothing then.
pub(crate) fn player_and_fields<T: ReadField>(
    world: &World,
    client_id: u32,
    body: &[u8],
) -> Option<(i32, T)> {
    let (player, fields, _) = player_fields_and_rest(world, client_id, body)?;
    Some((player, fields))
}

/// [`player_and_fields`] for a packet that starts with a row of `N` ints:
/// `(player, [item_oid, count])`.
pub(crate) fn player_and_ints<const N: usize>(
    world: &World,
    client_id: u32,
    body: &[u8],
) -> Option<(i32, [i32; N])> {
    let player = player_of(world, client_id)?;
    Some((player, PacketReader::new(body).read_i32_array()?))
}

/// The [`Player`] behind the client; `None` when the client has none in the
/// game.
pub(crate) fn client_player(world: &World, client_id: u32) -> Option<&Player> {
    player(world, player_of(world, client_id)?)
}

/// [`player_and_fields`] for a packet that goes on after those fields: with the
/// reader standing behind them.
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

/// Argument `n` of a chat command, parsed as `T`. `None` when it is missing
/// **or** does not parse.
///
/// Those two failures are the same failure to every caller — both mean "show
/// the usage line" — and Java's handlers conflate them the same way, wrapping a
/// `countTokens()` check and the parse in one `try`. Bundling them here is what
/// lets a command state its arity as a tuple pattern at its head instead of
/// three lines of `args.get(i).and_then(|s| s.parse::<i32>().ok())` each.
///
/// The turbofish is usually only needed on the first element of such a tuple;
/// the rest infer from the binding.
pub(crate) fn nth_arg<T: std::str::FromStr>(args: &[&str], n: usize) -> Option<T> {
    args.get(n).and_then(|s| s.parse().ok())
}

/// Whether a character, online or not, is a GM: the online player's own
/// access level, else Java `CharInfoTable.getAccessLevelById(id)` resolved
/// through `AdminData` (an unknown character reads as level 0).
pub(crate) fn is_gm(world: &World, object_id: i32) -> bool {
    match world.objects.get_component::<Player>(&object_id) {
        Some(p) => p.is_gm(&world.data),
        None => world
            .char_access_levels
            .get(&object_id)
            .is_some_and(|&level| world.data.admin.is_gm(level)),
    }
}

/// Read-modify-write one object's [`AdminFlags`](model::components::player::AdminFlags),
/// creating the component from its all-false default when absent.
///
/// The systems' half of the GM flags: olympiad observer mode, `TvT`'s freeze and
/// the `//invul`-style toggles all set *one* bit on a component that may or may
/// not be there yet, and must leave every other bit alone — a GM who enters
/// observer mode keeps their `//hide`. Absent and all-false are the same state
/// to every reader (they all go through `is_some_and`/`map_or` on a field), so
/// inserting the default and then flipping the bit is the whole operation.
///
/// A no-op for an object that has left the world, like `add_components` itself.
pub(crate) fn update_admin_flags(
    world: &mut World,
    object_id: i32,
    edit: impl FnOnce(&mut model::components::player::AdminFlags),
) {
    let mut flags = world.comp_or_default(object_id);
    edit(&mut flags);
    world.objects.add_components(&object_id, flags);
}

/// One object's [`Reuses`](model::components::skills::Reuses) for writing,
/// attaching an empty map first when the object has none. `None` only for an
/// id that has left the world, like `add_components` itself.
///
/// The attach is the point. Players are given `Reuses` at load but **NPCs are
/// not** — the map is attached on first stamp rather than at spawn, so only
/// the creatures that actually cast pay for it (this world holds ~34.9k NPCs,
/// the vast majority of which never cast anything). A plain
/// `get_component_mut` write is therefore a silent no-op on an NPC, and the
/// reuse check reads an absent component as "ready", so the cooldown would
/// never apply at all and a mob could re-cast as fast as its AI ticked.
pub(crate) fn reuses_mut(
    world: &mut World,
    object_id: i32,
) -> Option<&mut model::components::skills::Reuses> {
    world.comp_or_insert(object_id)
}

/// One entry of a character's [`PlayerVariables`](model::components::player::PlayerVariables)
/// store — Java `player.getVariables().getString(key, null)`.
///
/// The raw string, so a caller can tell **absent** from a stored `"0"`;
/// [`player_var_int`] folds both into its default. `None` also covers "not in
/// the world", which every reader treats as absent.
pub(crate) fn player_var<'a>(world: &'a World, object_id: i32, key: &str) -> Option<&'a str> {
    world
        .objects
        .get_component::<model::components::player::PlayerVariables>(&object_id)
        .and_then(|v| v.0.get(key))
        .map(String::as_str)
}

/// Java `player.getVariables().getInt(key, default)` — `default` for an absent
/// character, an absent key, or a value that does not parse.
pub(crate) fn player_var_int(world: &World, object_id: i32, key: &str, default: i32) -> i32 {
    world
        .objects
        .get_component::<model::components::player::PlayerVariables>(&object_id)
        .map_or(default, |v| v.get_int(key, default))
}

/// Java `player.getVariables().set(key, value)`, memory-first: the map is
/// flushed with the rest of the character by the autosave, so there is no
/// `storeMe` half to call.
///
/// `false` when the character is not in the world — the write went nowhere, and
/// a caller that must land it anyway (the olympiad season roll, which pays
/// offline nobles too) can fall back to a direct `StoreCharVar`.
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

/// [`set_player_var`] for the numeric keys — Java stores them as their decimal
/// string, which is what [`player_var_int`] parses back.
pub(crate) fn set_player_var_int(world: &mut World, object_id: i32, key: &str, value: i32) -> bool {
    set_player_var(world, object_id, key, value.to_string())
}

/// Java `player.getVariables().remove(key)`. A no-op for a character who is
/// not in the world, which no caller distinguishes from "the key was not set".
/// `AccountVariables.set` + `storeMe`, written through.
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

/// `AccountVariables.remove`, written through.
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

/// An account variable's value (`AccountVariables.getString`).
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

/// Java `Creature.isPlayable()` — the `Playable` subtree: a player, their pet,
/// or a summoned servitor. A monster, a guard, or a door is false.
///
/// Note the summons are NPC objects on this side, so an `isPlayable` question
/// can never be answered by "is it an NPC" alone; that is exactly why the three
/// component probes belong in one place rather than being re-spelled per call
/// site.
/// A player's name, else an NPC's template name; `None` for anything else.
/// Used for the aggro list and the admin buff windows.
pub(crate) fn player_or_npc_name(world: &World, object_id: i32) -> Option<String> {
    if let Some(p) = world.objects.get_component::<Player>(&object_id) {
        return Some(p.name.clone());
    }
    let npc = world.objects.get_component::<Npc>(&object_id)?;
    Some(npc.template(&world.data)?.name.clone())
}

/// Java `Player.isTeleporting()`.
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

/// Java `isNpc()`: an `Npc` — not a summon (a `Playable`) and not a door.
pub(crate) fn is_npc(world: &World, oid: i32) -> bool {
    world.objects.has_component::<Npc>(&oid)
        && !world
            .objects
            .has_component::<model::components::summons::ServitorOf>(&oid)
}

/// A player's character name, or `None` once the object has left the world.
///
/// Prefer this whenever the caller can say something useful about a missing
/// player; reach for [`player_name_or_empty`] only where Java would have
/// formatted a `null` name into the message anyway.
pub(crate) fn player_name(world: &World, object_id: i32) -> Option<String> {
    world.comp_opt::<Player>(object_id).map(|p| p.name.clone())
}

/// The account a player's character belongs to, or `None` once the object has
/// left the world.
pub(crate) fn account_name(world: &World, object_id: i32) -> Option<String> {
    let player = world.comp_opt::<Player>(object_id)?;
    Some(player.account.clone())
}

/// Whether `a` and `b` are two different players.
pub(crate) fn are_two_players(world: &World, a: i32, b: i32) -> bool {
    a != b && world.has::<Player>(a) && world.has::<Player>(b)
}

/// A player's character name, empty when the object has left the world.
///
/// The shape every message-formatting call site wants — `SmParam::Text` and
/// friends take a `String`, and an absent player formats as blank.
/// [`player_name_or_empty`] as others read it (`getVisibleName`).
pub(crate) fn shown_name_or_empty(world: &World, object_id: i32) -> String {
    player(world, object_id).map_or_else(String::new, |p| p.shown_name().to_string())
}

pub(crate) fn player_name_or_empty(world: &World, object_id: i32) -> String {
    player_name(world, object_id).unwrap_or_default()
}

/// `DecimalFormat("#,###")` — thousands-grouped integer.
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

/// `Player.getRace()` — the race decoded from the ordinal the component stores.
/// `None` for a non-player object; also for an ordinal outside the enum, which
/// no character-create or load path can produce.
pub(crate) fn player_race(world: &World, object_id: i32) -> Option<data::enums::Race> {
    player(world, object_id).and_then(|p| data::enums::Race::from_ordinal(p.race))
}

/// [`player_race`] with the port's established Human fallback, for the callers
/// that need a race to index a table (`MapRegion::town_respawn`) and have no
/// meaningful branch for "no race" — Java's `getRace()` cannot fail there.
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

/// The instance (world partition) an object is in (Java
/// `WorldObject.getInstanceId()`) — 0, the overworld, when uninstanced.
pub(crate) fn instance_of(world: &World, object_id: i32) -> i32 {
    world.comp_or(object_id, 0, |i: &InstanceId| i.0)
}

/// Java `isInvisible()`: a hidden GM or a hidden NPC.
pub(crate) fn is_invisible(world: &World, object_id: i32) -> bool {
    use data::model::components::space::HiddenNpc;
    world.admin_flags(object_id).hidden || world.has::<HiddenNpc>(object_id)
}

/// Java `Player.hasItemRequest()`: an enchant, attribute, shape-shifting or
/// compound window is open.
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

/// Java `player.getAccessLevel().allowTransaction()`: `false` for the banned
/// level and the four GM levels `AccessLevels.xml` marks
/// `allowTransaction="false"`.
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
