//! Object/session/name/template lookups.

use crate::game_loop::npc;
use crate::model;
use crate::model::Player;
use crate::model::npc::Npc;
use crate::session::ClientSession;
use crate::world::World;
/// The client id of the in-game session linked to a `Player`, or `None` if
/// they've disconnected since the task was scheduled (dead-id ⇒ no-op, per
/// the scheduler's contract).
///
/// O(1): [`crate::session::ClientTable`] keeps the object-id → client-id
/// reverse index. This used to scan every connected session.
pub(crate) fn client_for_player(world: &World, player_object_id: i32) -> Option<u32> {
    world.clients.client_of_player(player_object_id)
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
/// `ClassId.level()` — the occupation tier a class sits at: 0 for a base
/// class, 1/2/3 after the first/second/third transfer.
///
/// Read off the `*_CLASS_GROUP` categories rather than the class id itself,
/// the same mapping the henna slots, the clan-membership gate and the
/// `/dismount`-style user commands all need.
pub(crate) fn class_level(world: &World, class_id: i32) -> i32 {
    let c = &world.data.categories;
    if c.contains("FOURTH_CLASS_GROUP", class_id) {
        3
    } else if c.contains("THIRD_CLASS_GROUP", class_id) {
        2
    } else if c.contains("SECOND_CLASS_GROUP", class_id) {
        1
    } else {
        0
    }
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

/// Java `CharInfoTable.getAccessLevelById(id) > 0` — whether a character is a
/// GM.
///
/// Only answerable for someone **in the world**: the port's offline name→id
/// table carries no access level, so an offline GM reads as `false`. That is
/// load-bearing at exactly one call site — the block list, where the
/// consequence is a block row against a GM that the chat filter then honours —
/// and it is recorded here rather than papered over with a DB round-trip on a
/// packet any client can spam.
pub(crate) fn is_gm(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.is_gm(&world.data))
}

/// Java `Player.hasItemRequest()`: an item request is open. Of Java's item
/// requests the port has the enchant window (`EnchantItemRequest`), the
/// appearance window (`ShapeShiftingItemRequest`) and the compound window
/// (`CompoundRequest`) and the auto peel (`AutoPeelRequest`). The attribute
/// request belongs to a system that cannot open here.
pub(crate) fn has_item_request(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<model::components::commerce::EnchantRequest>(&object_id)
        || world
            .objects
            .has_component::<model::components::commerce::ShapeShiftRequest>(&object_id)
        || world
            .objects
            .has_component::<model::components::commerce::CompoundRequest>(&object_id)
        || world
            .objects
            .has_component::<model::components::commerce::AutoPeelRequest>(&object_id)
}

/// Java `Player.isProcessingItem(objectId)`: some open request is using that
/// item, per each request's `isUsing`. The enchant window (item, scroll,
/// support), the appearance window (stone and extract item, both set), the
/// compound window, the auto peel's box and the adena distribution's adena.
pub(crate) fn is_processing_item(world: &World, player: i32, object_id: i32) -> bool {
    use model::components::commerce::{
        AutoPeelRequest, CompoundRequest, EnchantRequest, ShapeShiftRequest,
    };
    let o = &world.objects;
    if let Some(r) = o.get_component::<EnchantRequest>(&player)
        && object_id > 0
        && (object_id == r.item_oid || object_id == r.scroll_oid || object_id == r.support_oid)
    {
        return true;
    }
    if let Some(r) = o.get_component::<ShapeShiftRequest>(&player)
        && r.stone_oid != 0
        && r.extract_oid != 0
        && object_id > 0
        && (object_id == r.stone_oid || object_id == r.extract_oid)
    {
        return true;
    }
    if let Some(r) = o.get_component::<CompoundRequest>(&player)
        && object_id > 0
        && (object_id == r.item_one || object_id == r.item_two)
    {
        return true;
    }
    if let Some(r) = o.get_component::<AutoPeelRequest>(&player)
        && r.item_oid == object_id
    {
        return true;
    }
    o.get_component::<model::components::social::AdenaDistribution>(&player)
        .is_some_and(|r| r.adena_object_id == object_id)
}

/// The legs of Java `Item.isAvailable(player, allowAdena, allowNonTradeable)`
/// beyond "not equipped, not a quest item, tradable" — which the callers'
/// own filters already apply:
/// - the control item of the player's summoned pet is never available;
/// - nor an item an open request is using (`isProcessingItem`);
/// - nor anything at all while a cast is running whose skill consumes a
///   *different* item (`isCastingNow(s -> s.getSkill().getItemConsumeId() !=
///   _itemId)` — for every ordinary skill, `0 != itemId`, so a casting player
///   sees an empty list; ported as written);
/// - unless `allow_non_tradeable`, a pet collar while the pet carries items.
pub(crate) fn item_available_extras(
    world: &World,
    player: i32,
    item_object_id: i32,
    item_id: i32,
    allow_non_tradeable: bool,
) -> bool {
    use model::components::combat::Casting;
    if crate::game_loop::servitor::active_pet_collar(world, player) == Some(item_object_id) {
        return false;
    }
    if is_processing_item(world, player, item_object_id) {
        return false;
    }
    if let Some(c) = world.objects.get_component::<Casting>(&player) {
        let consume = world
            .data
            .skill_data
            .get(c.0.skill_id, c.0.skill_level)
            .map_or(0, |sk| sk.item_consume_id);
        if consume != item_id {
            return false;
        }
    }
    allow_non_tradeable
        || !(world.data.pet_data.is_pet_collar(item_id)
            && world
                .objects
                .get_component::<model::inventory::PetInventory>(&player)
                .is_some_and(|inv| !inv.0.items().is_empty()))
}

/// Java `getAccessLevel().allowTransaction()`: a banned or GM-restricted access
/// level (`AccessLevels.xml` `allowTransaction="false"`) cannot trade, drop,
/// run a store, use a warehouse or send mail. Anything that is not a player
/// is let through.
pub(crate) fn allow_transaction(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&object_id)
        .is_none_or(|p| p.access_level_def(&world.data).allow_transaction)
}

/// Java `Player.isInStoreMode()`: a private store or workshop is set up.
pub(crate) fn is_in_store_mode(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.store_type != 0)
}

/// Java `Player.isProcessingTransaction()`: a request waits on either side
/// (`getActiveRequester`, `_requestExpireTime`) or a trade is open.
pub(crate) fn is_processing_transaction(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<model::components::social::PendingRequest>(&object_id)
        || world
            .objects
            .has_component::<model::components::commerce::Trade>(&object_id)
}

/// Read-modify-write one object's [`AdminFlags`](model::components::player::AdminFlags),
/// creating the component from its all-false default when absent.
///
/// The systems' half of the GM flags: olympiad observer mode, TvT's freeze and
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
    let mut flags = world
        .objects
        .get_component::<model::components::player::AdminFlags>(&object_id)
        .copied()
        .unwrap_or_default();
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
    if world
        .objects
        .get_component::<model::components::skills::Reuses>(&object_id)
        .is_none()
    {
        world
            .objects
            .add_components(&object_id, model::components::skills::Reuses::default());
    }
    world
        .objects
        .get_component_mut::<model::components::skills::Reuses>(&object_id)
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
pub(crate) fn unset_player_var(world: &mut World, object_id: i32, key: &str) {
    if let Some(v) = world
        .objects
        .get_component_mut::<model::components::player::PlayerVariables>(&object_id)
    {
        v.0.remove(key);
    }
}

/// Java `player.getAccountVariables().getInt(key, default)`, or `getLong`
/// with an `i64` default.
pub(crate) fn account_var_int<T: std::str::FromStr>(
    world: &World,
    object_id: i32,
    key: &str,
    default: T,
) -> T {
    world
        .objects
        .get_component::<model::components::player::AccountVariables>(&object_id)
        .and_then(|v| v.0.get(key))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Java `player.getAccountVariables().set(key, value)` for a number,
/// written through.
pub(crate) fn set_account_var_int<T: ToString>(
    world: &mut World,
    object_id: i32,
    key: &str,
    value: T,
) {
    let Some(account) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.account.clone())
    else {
        return;
    };
    let Some(vars) = world
        .objects
        .get_component_mut::<model::components::player::AccountVariables>(&object_id)
    else {
        return;
    };
    vars.0.insert(key.to_string(), value.to_string());
    let _ = world.db.send(crate::db::DbCommand::StoreAccountVar {
        account_name: account,
        var: key.to_string(),
        value: value.to_string(),
    });
}

/// Java `player.getAccountVariables().remove(key)`, written through.
pub(crate) fn unset_account_var(world: &mut World, object_id: i32, key: &str) {
    let Some(account) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.account.clone())
    else {
        return;
    };
    let removed = world
        .objects
        .get_component_mut::<model::components::player::AccountVariables>(&object_id)
        .is_some_and(|v| v.0.remove(key).is_some());
    if removed {
        let _ = world.db.send(crate::db::DbCommand::DeleteAccountVar {
            account_name: account,
            var: key.to_string(),
        });
    }
}

/// Java `Creature.isPlayable()` — the `Playable` subtree: a player, their pet,
/// or a summoned servitor. A monster, a guard, or a door is false.
///
/// Note the summons are NPC objects on this side, so an `isPlayable` question
/// can never be answered by "is it an NPC" alone; that is exactly why the three
/// component probes belong in one place rather than being re-spelled per call
/// site.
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
    world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| p.name.clone())
}

/// A player's character name, empty when the object has left the world.
///
/// The shape every message-formatting call site wants — `SmParam::Text` and
/// friends take a `String`, and an absent player formats as blank.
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
pub(crate) fn player_race(world: &World, object_id: i32) -> Option<crate::enums::Race> {
    player(world, object_id).and_then(|p| crate::enums::Race::from_ordinal(p.race))
}

/// [`player_race`] with the port's established Human fallback, for the callers
/// that need a race to index a table and have no
/// meaningful branch for "no race" — Java's `getRace()` cannot fail there.
pub(crate) fn player_race_or_human(world: &World, object_id: i32) -> crate::enums::Race {
    player_race(world, object_id).unwrap_or(crate::enums::Race::Human)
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
    world
        .matching_rooms
        .get(room_id)
        .map(|r| {
            r.all_members()
                .into_iter()
                .filter(|&o| o != player_oid)
                .collect()
        })
        .unwrap_or_default()
}

/// `World.getVisibleObjectsInRange(object, Player.class, range)`: the
/// players in the 3×3×3 regions around `oid`, in its instance, within `range`
/// in 3D.
pub(crate) fn visible_players_in_range(world: &World, oid: i32, range: i32) -> Vec<i32> {
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, oid) else {
        return Vec::new();
    };
    let Some(origin) = crate::game_loop::space::position::maybe_position(world, oid) else {
        return Vec::new();
    };
    let instance = instance_of(world, oid);
    world
        .players_visible_from(region)
        .filter(|&p| p != oid && instance_of(world, p) == instance)
        .filter(|&p| {
            crate::game_loop::space::position::maybe_position(world, p).is_some_and(|q| {
                let (dx, dy, dz) = (
                    f64::from(q.x - origin.x),
                    f64::from(q.y - origin.y),
                    f64::from(q.z - origin.z),
                );
                (dx * dx + dy * dy + dz * dz).sqrt() <= f64::from(range)
            })
        })
        .collect()
}

/// Send `packet` to every in-game player that can see `from_object_id`,
/// excluding the broadcaster — Java `Creature.broadcastPacket(packet)` via
/// The instance (world partition) an object is in (Java
/// `WorldObject.getInstanceId()`) — 0, the overworld, when uninstanced.
pub(crate) fn instance_of(world: &World, object_id: i32) -> i32 {
    world
        .objects
        .get_component::<model::components::space::InstanceId>(&object_id)
        .map_or(0, |i| i.0)
}

/// `StringBuilder.append(double)` — Java's `Double.toString`: a whole number
/// keeps its `.0`, and from 10⁷ up (or under 10⁻³) it switches to `1.0E7`
/// notation.
pub(crate) fn java_double(v: f64) -> String {
    let a = v.abs();
    if v == 0.0 || (1e-3..1e7).contains(&a) {
        let s = format!("{v}");
        if s.contains('.') { s } else { format!("{s}.0") }
    } else {
        let s = format!("{v:E}");
        let (mantissa, exp) = s.split_once('E').unwrap_or((&s, "0"));
        if mantissa.contains('.') {
            format!("{mantissa}E{exp}")
        } else {
            format!("{mantissa}.0E{exp}")
        }
    }
}

/// `StringBuilder.append(float)` — Java's `Float.toString`, the `float`
/// sibling of [`java_double`].
pub(crate) fn java_float(v: f32) -> String {
    let a = v.abs();
    if v == 0.0 || (1e-3..1e7).contains(&a) {
        let s = format!("{v}");
        if s.contains('.') { s } else { format!("{s}.0") }
    } else {
        let s = format!("{v:E}");
        let (mantissa, exp) = s.split_once('E').unwrap_or((&s, "0"));
        if mantissa.contains('.') {
            format!("{mantissa}E{exp}")
        } else {
            format!("{mantissa}.0E{exp}")
        }
    }
}

/// `TimeUtil.formatDuration`.
pub(crate) fn format_duration(millis: i64) -> String {
    if millis < 1 {
        return "0 milliseconds".to_string();
    }
    let mut rest = millis;
    let mut parts = Vec::new();
    for (unit, ms) in [
        ("day", 24 * 60 * 60 * 1000),
        ("hour", 60 * 60 * 1000),
        ("minute", 60 * 1000),
        ("second", 1000),
        ("millisecond", 1),
    ] {
        let n = rest / ms;
        rest %= ms;
        if n > 0 {
            parts.push(format!("{n} {unit}{}", if n > 1 { "s" } else { "" }));
        }
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn format_duration_is_java_s() {
        assert_eq!(
            crate::game_loop::helpers::format_duration(60_000),
            "1 minute"
        );
        assert_eq!(
            crate::game_loop::helpers::format_duration(61_500),
            "1 minute, 1 second, 500 milliseconds"
        );
        assert_eq!(
            crate::game_loop::helpers::format_duration(0),
            "0 milliseconds"
        );
        assert_eq!(
            crate::game_loop::helpers::format_duration(7_200_000),
            "2 hours"
        );
    }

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
