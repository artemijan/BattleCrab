//! Player↔player visibility, driven by the world-region grid — the port of
//! Java `World.addVisibleObject` / `switchRegion` / `removeVisibleObject` plus
//! `WorldObject.updateWorldRegion`. Two players see each other exactly while
//! their region cells are within each other's 3×3×3 surrounding block
//! (`world::regions_adjacent`); entering that block exchanges `CharInfo`,
//! leaving it exchanges `DeleteObject`, and every broadcast helper is scoped
//! by the same rule (`helpers::broadcast_to_others`).

use crate::game_loop::combat::pvp;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::space::position::maybe_position;
use crate::model::components::space::{Movement, Position, RegionCell};
use crate::network::server_packets;
use crate::session::ClientSession;
use crate::world::{World, region_of, regions_adjacent};

use crate::game_loop::helpers::client_for_player;
use crate::game_loop::items::ground_items;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::doors;
use crate::game_loop::space::position::region_cell_of;

/// `CreatureAI.describeStateToPlayer`, players-only: right after a `CharInfo`
/// introduces `p`, tell the observer about in-flight state — currently just an
/// ongoing move (without it, a mover entering visibility stands still on the
/// observer's screen until the next `MoveToLocation` broadcast).
fn describe_state(
    observer: &ClientSession,
    object_id: i32,
    pos: &Position,
    movement: Option<&Movement>,
) {
    if let Some(Movement(m)) = movement {
        observer.send(server_packets::move_to_location(
            object_id, m.dest_x, m.dest_y, m.dest_z, pos.x, pos.y, pos.z,
        ));
    }
}

/// Re-send a player's `CharInfo` to everyone who can currently see them.
///
/// Used when a field that only `CharInfo` carries changes — the cubic id list
/// has no incremental packet on this chronicle, so the whole record goes again.
pub(crate) fn refresh_char_info(world: &World, player_id: i32) {
    use crate::model::components::space::RegionCell;
    let Some(from) = world
        .objects
        .get_component::<RegionCell>(&player_id)
        .copied()
    else {
        return;
    };
    // One player, many observers — build the packet once (see
    // `char_info_bytes`) and refcount it out.
    let Some(packet) = char_info_bytes(world, player_id) else {
        return;
    };
    for other_id in world.in_game_players_visible_from(from.0) {
        if other_id == player_id {
            continue;
        }
        let Some(cs) = world.clients.session_of_player(other_id) else {
            continue;
        };
        send_char_info_with(world, cs, player_id, &packet);
    }
}

/// `CharInfo` + follow-up state for one player, to one observer session.
/// A GM with `//hide` on (`AdminFlags.hidden`) is not described to others —
/// Java's `isInvisible()` filter in `Creature.broadcastInfo`/knownlist.
fn send_char_info(world: &World, observer: &ClientSession, player_id: i32) {
    let Some(packet) = char_info_bytes(world, player_id) else {
        return;
    };
    send_char_info_with(world, observer, player_id, &packet);
}

/// The `CharInfo` bytes describing one player.
///
/// These are the same for every observer, so a loop introducing one player to
/// several of them builds this **once** — the packet is the biggest the server
/// sends, and rebuilding it per observer meant re-reading the whole component
/// set, the abnormal visuals and the party state each time. The observer-
/// dependent parts (the hidden-GM filter, `RelationChanged`, the in-flight move)
/// live in [`send_char_info_with`].
fn char_info_bytes(world: &World, player_id: i32) -> Option<bytes::Bytes> {
    let v = crate::model::PlayerView::of_world(world, player_id)?;
    let cubics = world
        .objects
        .get_component::<crate::game_loop::skills::cubic::Cubics>(&player_id)
        .map(|c| c.ids())
        .unwrap_or_default();
    Some(bytes::Bytes::from(server_packets::ex_char_info(
        &v,
        &crate::game_loop::abnormal::visual_effects(world, player_id),
        &cubics,
        &crate::game_loop::character::player_info::char_info_state(world, player_id),
    )))
}

/// Deliver a prebuilt [`char_info_bytes`] to one observer, with the parts that
/// genuinely differ per observer.
fn send_char_info_with(
    world: &World,
    observer: &ClientSession,
    player_id: i32,
    packet: &bytes::Bytes,
) {
    // `Player`'s `isVisibleFor` override also admits the hidden player's own
    // party; that arm is not modelled.
    if !visible_for(world, player_id, observer) {
        return;
    }
    observer.send(packet.clone());
    if let ClientSession::InGame(s) = observer {
        send_info_tail(world, observer, player_id, s.player_object_id(), packet);
    }
    let Some(pos) = world.objects.get_component::<Position>(&player_id) else {
        return;
    };
    describe_state(
        observer,
        player_id,
        pos,
        world.objects.get_component::<Movement>(&player_id),
    );
}

/// The rest of `Player.sendInfo(viewer)` after the `ExCharInfo`: a boat rider's
/// `GetOnVehicle`; the two `RelationChanged` (the subject's relation to the
/// viewer, which carries what `CharInfo` cannot, such as the clan leader's
/// crown, and the viewer's to the subject, sent to the subject); the store
/// title; and the `ExCharInfo` again for a transformed subject ("required
/// for showing mount transformations").
///
/// Difference: Java first moves a boat rider to the boat's own location
/// (`setXYZ(getBoat().getLocation())`); the port keeps the rider at the
/// boat plus their seat, which the boat code already maintains.
fn send_info_tail(
    world: &World,
    observer: &ClientSession,
    subject: i32,
    viewer: i32,
    char_info: &bytes::Bytes,
) {
    use crate::game_loop::commerce::private_store::{
        STORE_TYPE_BUY, STORE_TYPE_PACKAGE_SELL, STORE_TYPE_SELL,
    };
    use crate::model::components::commerce::{ManufactureStore, PrivateBuyStore, PrivateStore};
    if crate::game_loop::space::boats::is_in_boat(world, subject)
        && let Some(iv) = world
            .objects
            .get_component::<crate::model::boat::InVehicle>(&subject)
    {
        observer.send(server_packets::get_on_vehicle(
            subject,
            iv.boat_object_id,
            iv.seat_x,
            iv.seat_y,
            iv.seat_z,
        ));
    }
    observer.send(pvp::send_info_relations(world, subject, viewer));
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, subject) {
        crate::game_loop::helpers::send_to_client(
            world,
            cid,
            pvp::send_info_reverse_relations(world, subject, viewer),
        );
    }
    let store_type = world
        .objects
        .get_component::<crate::model::Player>(&subject)
        .map_or(0, |p| p.store_type);
    let sell_title = || {
        world
            .objects
            .get_component::<PrivateStore>(&subject)
            .map(|s| s.title.clone())
            .unwrap_or_default()
    };
    let store_msg = match store_type {
        STORE_TYPE_SELL => Some(server_packets::msg_sell(subject, &sell_title())),
        STORE_TYPE_PACKAGE_SELL => Some(server_packets::ex_private_store_whole_msg(
            subject,
            &sell_title(),
        )),
        STORE_TYPE_BUY => Some(server_packets::msg_buy(
            subject,
            &world
                .objects
                .get_component::<PrivateBuyStore>(&subject)
                .map(|s| s.title.clone())
                .unwrap_or_default(),
        )),
        crate::game_loop::commerce::crafting::STORE_TYPE_MANUFACTURE => {
            Some(server_packets::recipe_shop_msg(
                subject,
                &world
                    .objects
                    .get_component::<ManufactureStore>(&subject)
                    .map(|s| s.title.clone())
                    .unwrap_or_default(),
            ))
        }
        _ => None,
    };
    if let Some(msg) = store_msg {
        observer.send(msg);
    }
    if world
        .objects
        .get_component::<crate::model::Player>(&subject)
        .is_some_and(|p| p.transform_id != 0)
    {
        observer.send(char_info.clone());
    }
}

/// Send one NPC's `NpcInfo` to a session (skipping NPCs whose template went
/// missing — can't happen with a consistent datapack).
/// A servitor is introduced with `SummonInfo` rather than `NpcInfo` — the
/// client needs the summon packet to render the owner's name under it and to
/// treat it as a summon rather than a monster.
///
/// The **owner** is excluded here: they already got `PetSummonInfo` when it was
/// summoned, and Java likewise splits the two in `Summon.sendInfo`.
fn send_summon_info(
    world: &World,
    session: &ClientSession,
    servitor_oid: i32,
    viewer_oid: i32,
) -> bool {
    use crate::model::components::space::Position;
    use crate::model::components::stats::{CombatStats, Speeds, Vitals};
    use crate::model::components::summons::ServitorOf;
    let Some(link) = world
        .objects
        .get_component::<ServitorOf>(&servitor_oid)
        .copied()
    else {
        return false;
    };
    if link.owner_object_id == viewer_oid {
        return true; // the owner's view is the PetInfo one
    }
    let (Some(npc), Some(pos), Some(vitals), Some(speeds), Some(combat)) = (
        world
            .objects
            .get_component::<crate::model::npc::Npc>(&servitor_oid),
        world.objects.get_component::<Position>(&servitor_oid),
        world.objects.get_component::<Vitals>(&servitor_oid),
        world.objects.get_component::<Speeds>(&servitor_oid),
        world.objects.get_component::<CombatStats>(&servitor_oid),
    ) else {
        return true;
    };
    let Some(t) = npc.template(world) else {
        return true;
    };
    let owner_name = world
        .objects
        .get_component::<crate::model::Player>(&link.owner_object_id)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    session.send(server_packets::summon_info(
        servitor_oid,
        t,
        pos,
        vitals,
        speeds,
        combat,
        &owner_name,
        0, // relation — the per-viewer PvP relation isn't resolved here yet
        false,
        crate::game_loop::abnormal::flags_of(world, servitor_oid)
            & crate::model::skill::effect_flag::BETRAYED
            != 0,
    ));
    true
}

/// Java `WorldObject.isVisibleFor(player)`: `!isInvisible() || player.isGM()`
/// — a hidden object (a `//hide` GM, a script's `npc.setInvisible(true)`) is
/// still described to a GM observer.
fn visible_for(world: &World, object_id: i32, observer: &ClientSession) -> bool {
    if !is_hidden(world, object_id) {
        return true;
    }
    match observer {
        ClientSession::InGame(s) => world
            .objects
            .get_component::<crate::model::Player>(&s.player_object_id())
            .is_some_and(|p| p.is_gm(&world.data)),
        _ => false,
    }
}

/// `WorldObject.isInvisible()`.
pub(crate) fn is_hidden(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.hidden)
}

fn send_npc_info(world: &World, session: &ClientSession, npc_id: i32) {
    if !visible_for(world, npc_id, session) {
        return;
    }
    let lang = session.recipient().map(|r| r.lang.as_str());
    if let Some(pkt) = npc_info_bytes(world, npc_id, lang) {
        session.send(pkt);
    }
}

/// One `NpcInfo` payload as refcountable `Bytes` — build once, send to any
/// number of observers of language `lang` (`None` for `en`). A fake player
/// is described by `FakePlayerInfo` instead (Java
/// `Npc.sendInfo`/`broadcastInfo`'s `_isFakePlayer` branch).
pub(crate) fn npc_info_bytes(
    world: &World,
    npc_id: i32,
    lang: Option<&str>,
) -> Option<bytes::Bytes> {
    if let Some(pkt) = crate::game_loop::npc::fake_player::info_packet(world, npc_id) {
        return Some(bytes::Bytes::from(pkt));
    }
    npc_info_plain(world, npc_id, lang).map(bytes::Bytes::from)
}

/// `new NpcInfo(npc)` as written for a viewer of language `lang`, whatever
/// the npc (a fake player too).
pub(crate) fn npc_info_plain(world: &World, npc_id: i32, lang: Option<&str>) -> Option<Vec<u8>> {
    let v = crate::model::npc::NpcView::of(&world.objects, npc_id)?;
    let t = v.npc.template(world)?;
    let visuals = crate::game_loop::abnormal::visual_effects(world, npc_id);
    let clan = npc_clan_block(world, npc_id);
    let localisation = lang.and_then(|l| world.localisations.npc_name(l, t.id));
    Some(server_packets::npc_info(
        &v,
        t,
        &world.cfg.npc,
        &world.cfg.champion,
        &visuals,
        clan,
        world.cfg.general.team_abnormal_effects(),
        localisation,
    ))
}

/// The Clan Stronghold Device, named in `NpcInfo`'s clan gate.
const CLAN_STRONGHOLD_DEVICE: i32 = 34156;

/// `NpcInfo`'s CLAN gate — the spawn-time `crest_clan_id` (a TAX-zone NPC of
/// an owned castle with the crest display on), resolved to the owner clan's
/// crest ids at send time. Java shows it for a non-monster standing in a
/// peace zone (`!npc.isMonster() && npc.isInsideZone(ZoneId.PEACE)`), and for
/// a Doppelganger or a Clan Stronghold Device anywhere.
pub(crate) fn npc_clan_block(world: &World, npc_oid: i32) -> Option<[i32; 5]> {
    let npc = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_oid)?;
    if npc.crest_clan_id == 0 {
        return None;
    }
    let t = npc.template(world)?;
    // Java's exceptions: a `Doppelganger` and the Clan Stronghold Device
    // (34156) show their clan anywhere.
    let shown_anywhere = t.type_name == "Doppelganger" || t.id == CLAN_STRONGHOLD_DEVICE;
    if !shown_anywhere {
        if t.is_monster() {
            return None;
        }
        // Positional (`zones_at`), not `ZoneFlags` — the flag component is
        // maintained by the player zone tick and never exists on an NPC.
        let pos = world.objects.get_component::<Position>(&npc_oid)?;
        let in_peace = world
            .data
            .zone_data
            .zones_at(pos.x, pos.y, pos.z)
            .any(|z| z.kind == crate::data::zone_data::ZoneKind::Peace);
        if !in_peace {
            return None;
        }
    }
    let clan = world.clans.get(&npc.crest_clan_id)?;
    Some([
        npc.crest_clan_id,
        clan.crest_id,
        clan.crest_large_id,
        clan.ally_id,
        clan.ally_crest_id,
    ])
}

/// The region cell a player is registered in (`None` once they're gone).
fn player_region(world: &World, object_id: i32) -> Option<crate::world::Region> {
    region_cell_of(world, object_id)
}

/// Java `WorldObject.setInvisible` — the GM's `//hide` and the `Hide` effect
/// share the flag on a player, and scripts set it on NPCs. Hiding drops
/// everyone's selection of them and sends `DeleteObject`; showing re-runs the
/// visibility exchange (`broadcastInfo`). Java spares GM observers the
/// `DeleteObject`; here they get it too, and get the object back on their
/// next visibility exchange.
pub(crate) fn set_invisible(world: &mut World, object_id: i32, invisible: bool) {
    use crate::model::components::player::AdminFlags;
    let mut flags = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .copied()
        .unwrap_or_default();
    flags.hidden = invisible;
    world.objects.add_components(&object_id, flags);
    if invisible {
        crate::game_loop::combat::target::release_target_holders(world, object_id);
        crate::game_loop::net::broadcast::broadcast_to_others(
            world,
            object_id,
            &server_packets::delete_object(object_id),
        );
    } else if let Some(client_id) = client_for_player(world, object_id) {
        on_enter_world(world, client_id, object_id);
    } else if world
        .objects
        .has_component::<crate::model::npc::Npc>(&object_id)
    {
        crate::game_loop::npc::broadcast_npc_info(world, object_id);
    }
}

/// Java `World.addVisibleObject` for a player spawning in (`EnterWorld` →
/// `spawnMe`): mutual `CharInfo` with every player already visible from the
/// spawn region, plus `NpcInfo` for every NPC in the 3×3×3 block (NPCs are
/// told nothing — they get aggro/AI eyes in G9).
pub(crate) fn on_enter_world(world: &World, client_id: u32, object_id: i32) {
    let Some(my_region) = player_region(world, object_id) else {
        return;
    };
    let Some(my_session) = world.clients.get(&client_id) else {
        return;
    };
    let my_instance = crate::game_loop::helpers::instance_of(world, object_id);
    for cs in world.clients.values() {
        if let ClientSession::InGame(s) = cs {
            let other_id = s.player_object_id();
            if other_id == object_id {
                continue;
            }
            let Some(other_region) = player_region(world, other_id) else {
                continue;
            };
            if regions_adjacent(my_region, other_region)
                && crate::game_loop::helpers::instance_of(world, object_id)
                    == crate::game_loop::helpers::instance_of(world, other_id)
            {
                send_char_info(world, cs, object_id);
                send_char_info(world, my_session, other_id);
            }
        }
    }
    // The unattended shops: no session, so the loop above never reaches them,
    // but they are standing right there and must be drawn (Java's knownlist is
    // registry-driven and does not care whether a client is attached).
    for &trader_id in world.offline_traders.keys() {
        if trader_id == object_id {
            continue;
        }
        let Some(trader_region) = player_region(world, trader_id) else {
            continue;
        };
        if regions_adjacent(my_region, trader_region)
            && crate::game_loop::helpers::instance_of(world, trader_id) == my_instance
        {
            send_char_info(world, my_session, trader_id);
        }
    }
    for npc_id in world.npcs_visible_from(my_region) {
        // Only content sharing the player's instance is visible.
        if crate::game_loop::helpers::instance_of(world, npc_id) != my_instance {
            continue;
        }
        // A servitor takes the summon packet; everything else the NPC one.
        if send_summon_info(world, my_session, npc_id, object_id) {
            continue;
        }
        send_npc_info(world, my_session, npc_id);
    }
    // Doors render like NPCs (Java `Door.sendInfo`: StaticObjectInfo +
    // DoorStatusUpdate).
    for door_id in world.doors_visible_from(my_region) {
        if crate::game_loop::helpers::instance_of(world, door_id) != my_instance {
            continue;
        }
        doors::send_door_info(world, my_session, door_id);
    }
    for so_id in world.statics_visible_from(my_region) {
        if crate::game_loop::helpers::instance_of(world, so_id) != my_instance {
            continue;
        }
        send_static_object_info(world, my_session, so_id);
    }
    for fence_id in world.fences_visible_from(my_region) {
        if crate::game_loop::helpers::instance_of(world, fence_id) != my_instance {
            continue;
        }
        crate::game_loop::space::fences::send_info(world, my_session, fence_id);
    }
    for shuttle_id in crate::game_loop::space::shuttles::visible_from(world, my_region) {
        if crate::game_loop::helpers::instance_of(world, shuttle_id) == my_instance {
            crate::game_loop::space::shuttles::send_info(world, my_session, shuttle_id);
        }
    }
    for item_id in world.ground_items_visible_from(my_region) {
        if crate::game_loop::helpers::instance_of(world, item_id) != my_instance {
            continue;
        }
        if let Some(view) = ground_items::ground_item_view(world, item_id) {
            my_session.send(server_packets::spawn_item(&view));
        }
    }
}

/// `StaticObject.sendInfo(player)`, or `Decoy.sendInfo` for the ranking
/// leader's clone, which shares the static objects' region index.
fn send_static_object_info(world: &World, session: &ClientSession, object_id: i32) {
    if let Some(info) = crate::game_loop::upkeep::ranking_power::decoy_info(world, object_id) {
        session.send(info);
        return;
    }
    if let Some(so) = world
        .objects
        .get_component::<crate::model::static_object::StaticObj>(&object_id)
    {
        session.send(server_packets::static_object_info(
            so.static_id,
            so.object_id,
        ));
    }
}

/// Java `updateWorldRegion` → `World.switchRegion`: re-derive the region cell
/// from the current position and, when it changed, fire the visibility deltas
/// against every other in-game player — `DeleteObject` both ways for players
/// dropping out of the 3×3×3 block (clearing dangling targets, as Java's forget
/// event does), `CharInfo` both ways for players entering it. Call after any
/// position mutation (movement tick, `ValidatePosition` snap, future
/// teleports).
pub(crate) fn update_region(world: &mut World, object_id: i32) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let new = region_of(pos.x, pos.y, pos.z);
    // Moves the `RegionCell` and `World.player_regions` together; `None` means
    // the cell did not change, which is this function's early-out.
    let Some(old) = world.set_player_region(object_id, new) else {
        return;
    };

    // Visibility deltas vs every other in-game player (client id included so
    // the send phase needs no per-player session scan).
    let mut deltas: Vec<(i32, u32, bool)> = Vec::new(); // (other_id, client_id, appeared)
    // Only players in the union of the old and new 3×3×3 blocks can have a
    // delta — everyone else was invisible before and stays invisible. Walking
    // both blocks costs at most 18 cells; the client scan this replaced cost
    // one adjacency test per player online.
    let mut seen: std::collections::HashSet<i32> = std::collections::HashSet::new();
    for other_id in world
        .in_game_players_visible_from(old)
        .chain(world.in_game_players_visible_from(new))
        .collect::<Vec<_>>()
    {
        if other_id == object_id || !seen.insert(other_id) {
            continue;
        }
        let Some(cid) = world.clients.client_of_player(other_id) else {
            continue;
        };
        let Some(other_region) = player_region(world, other_id) else {
            continue;
        };
        // Different instances never see each other, so the only delta a
        // region change can produce across instances is "still hidden".
        let same_instance = crate::game_loop::helpers::instance_of(world, object_id)
            == crate::game_loop::helpers::instance_of(world, other_id);
        let was = regions_adjacent(old, other_region) && same_instance;
        let now = regions_adjacent(new, other_region) && same_instance;
        if was != now {
            deltas.push((other_id, cid, now));
        }
    }
    // Dangling-target drop first: Java `switchRegion` runs `setTarget(null)`
    // *before* the target's `DeleteObject`, and `Player.setTarget(null)`
    // broadcasts `TargetUnselected` including the owner's own client — without
    // that packet our client keeps the object id selected and the ground ring
    // re-attaches when the same id re-enters via `NpcInfo`/`CharInfo`.
    if let Some(target) = crate::game_loop::combat::target::current(world, object_id) {
        let target_region = region_cell_of(world, target);
        if target_region.is_some_and(|r| !regions_adjacent(new, r)) {
            crate::game_loop::combat::target::drop_target_notify(world, object_id);
        }
    }

    // Java also fires `EVT_FORGET_OBJECT` at the AI of everything that just
    // dropped out of the mover's block. For an `Attackable` mid-fight that
    // lands on `Attackable.setTarget(null)` — the mover's aggro entry is
    // removed and, if it was the last one, the mob stands down for ~25 s
    // instead of instantly re-aggroing whoever is still standing there.
    // (Adjacency is symmetric: the NPCs the mover can no longer see are
    // exactly the ones that can no longer see the mover.)
    let departed: Vec<i32> = world
        .npcs_visible_from(old)
        .into_iter()
        .filter(|npc_id| {
            world
                .objects
                .get_component::<RegionCell>(npc_id)
                .is_some_and(|r| !regions_adjacent(new, r.0))
        })
        .collect();
    for npc_oid in departed {
        crate::game_loop::npc::ai::on_forget_object(world, npc_oid, object_id);
    }

    // NPC deltas: NpcInfo for NPCs entering the 3×3×3 block, DeleteObject for
    // NPCs leaving it. The npc_regions index makes this a walk over the (at
    // most) 12 cells whose adjacency changed.
    let my_client = client_for_player(world, object_id);
    // The mover's instance is constant across a region change (instance moves go
    // through teleport, not here); so only its own instance's content appears.
    let my_instance = crate::game_loop::helpers::instance_of(world, object_id);
    if let Some(cs) = my_client.and_then(|cid| world.clients.get(&cid)) {
        for npc_id in world.npcs_visible_from(new) {
            let Some(npc_region) = world.objects.get_component::<RegionCell>(&npc_id) else {
                continue;
            };
            if !regions_adjacent(old, npc_region.0)
                && crate::game_loop::helpers::instance_of(world, npc_id) == my_instance
                && !send_summon_info(world, cs, npc_id, object_id)
            {
                send_npc_info(world, cs, npc_id);
            }
        }
        for npc_id in world.npcs_visible_from(old) {
            let Some(npc_region) = world.objects.get_component::<RegionCell>(&npc_id) else {
                continue;
            };
            if !regions_adjacent(new, npc_region.0) {
                cs.send(server_packets::delete_object(npc_id));
            }
        }
        // Door/static-object deltas, same shape as the NPC ones.
        for door_id in world.doors_visible_from(new) {
            let Some(door_region) = world.objects.get_component::<RegionCell>(&door_id) else {
                continue;
            };
            if !regions_adjacent(old, door_region.0)
                && crate::game_loop::helpers::instance_of(world, door_id) == my_instance
            {
                doors::send_door_info(world, cs, door_id);
            }
        }
        for door_id in world.doors_visible_from(old) {
            let Some(door_region) = world.objects.get_component::<RegionCell>(&door_id) else {
                continue;
            };
            if !regions_adjacent(new, door_region.0) {
                cs.send(server_packets::delete_object(door_id));
            }
        }
        for so_id in world.statics_visible_from(new) {
            let Some(so_region) = world.objects.get_component::<RegionCell>(&so_id) else {
                continue;
            };
            if !regions_adjacent(old, so_region.0)
                && crate::game_loop::helpers::instance_of(world, so_id) == my_instance
            {
                send_static_object_info(world, cs, so_id);
            }
        }
        for so_id in world.statics_visible_from(old) {
            let Some(so_region) = world.objects.get_component::<RegionCell>(&so_id) else {
                continue;
            };
            if !regions_adjacent(new, so_region.0) {
                cs.send(server_packets::delete_object(so_id));
            }
        }
        // Fences: the drawings in; on the way out only the fence's own id
        // (its height copies stay drawn, Java's forget).
        for fence_id in world.fences_visible_from(new) {
            let Some(r) = world.objects.get_component::<RegionCell>(&fence_id) else {
                continue;
            };
            if !regions_adjacent(old, r.0)
                && crate::game_loop::helpers::instance_of(world, fence_id) == my_instance
            {
                crate::game_loop::space::fences::send_info(world, cs, fence_id);
            }
        }
        for fence_id in world.fences_visible_from(old) {
            let Some(r) = world.objects.get_component::<RegionCell>(&fence_id) else {
                continue;
            };
            if !regions_adjacent(new, r.0) {
                cs.send(server_packets::delete_object(fence_id));
            }
        }
        for shuttle_id in crate::game_loop::space::shuttles::visible_from(world, new) {
            let Some(r) = world.objects.get_component::<RegionCell>(&shuttle_id) else {
                continue;
            };
            if !regions_adjacent(old, r.0)
                && crate::game_loop::helpers::instance_of(world, shuttle_id) == my_instance
            {
                crate::game_loop::space::shuttles::send_info(world, cs, shuttle_id);
            }
        }
        for shuttle_id in crate::game_loop::space::shuttles::visible_from(world, old) {
            let Some(r) = world.objects.get_component::<RegionCell>(&shuttle_id) else {
                continue;
            };
            if !regions_adjacent(new, r.0) {
                cs.send(server_packets::delete_object(shuttle_id));
            }
        }
        // Ground-item deltas, same shape (SpawnItem in / DeleteObject out).
        for item_id in world.ground_items_visible_from(new) {
            let Some(r) = world.objects.get_component::<RegionCell>(&item_id) else {
                continue;
            };
            if !regions_adjacent(old, r.0)
                && crate::game_loop::helpers::instance_of(world, item_id) == my_instance
                && let Some(view) = ground_items::ground_item_view(world, item_id)
            {
                cs.send(server_packets::spawn_item(&view));
            }
        }
        for item_id in world.ground_items_visible_from(old) {
            let Some(r) = world.objects.get_component::<RegionCell>(&item_id) else {
                continue;
            };
            if !regions_adjacent(new, r.0) {
                cs.send(server_packets::delete_object(item_id));
            }
        }
        // Unattended shops, same shape: they have no session so the `deltas`
        // scan above never sees them, and they never move — only the mover's
        // own screen changes. They *are* `Player` entities in the region
        // index, so the two blocks are inspected instead of every shop on
        // the server. A shop from the old block always has `was == true`
        // (its cell is in that 3×3×3), so only the leave test remains — and
        // symmetrically for the new block.
        for trader_id in world.players_visible_from(old) {
            if trader_id == object_id || !world.offline_traders.contains_key(&trader_id) {
                continue;
            }
            let Some(r) = world.objects.get_component::<RegionCell>(&trader_id) else {
                continue;
            };
            if !regions_adjacent(new, r.0) {
                cs.send(server_packets::delete_object(trader_id));
            }
        }
        for trader_id in world.players_visible_from(new) {
            if trader_id == object_id || !world.offline_traders.contains_key(&trader_id) {
                continue;
            }
            let Some(r) = world.objects.get_component::<RegionCell>(&trader_id) else {
                continue;
            };
            if !regions_adjacent(old, r.0)
                && crate::game_loop::helpers::instance_of(world, trader_id) == my_instance
            {
                send_char_info(world, cs, trader_id);
            }
        }
    }
    // The mover is described to every observer that just gained sight of them,
    // so their CharInfo is built once for the whole delta set. The reverse
    // direction is one packet per newly-visible *other* player and cannot be
    // shared. Built lazily: most region crossings produce no `appeared` delta.
    let mut mover_info: Option<bytes::Bytes> = None;
    for (other_id, other_client, appeared) in deltas {
        if appeared {
            if let Some(cs) = world.clients.get(&other_client) {
                let packet = match &mover_info {
                    Some(p) => Some(p),
                    None => {
                        mover_info = char_info_bytes(world, object_id);
                        mover_info.as_ref()
                    }
                };
                if let Some(packet) = packet {
                    send_char_info_with(world, cs, object_id, packet);
                }
            }
            if let Some(cs) = my_client.and_then(|cid| world.clients.get(&cid)) {
                send_char_info(world, cs, other_id);
            }
        } else {
            // Target drops (with their TargetUnselected) precede the
            // DeleteObject, as in Java. The mover's own target was already
            // handled above; the guard makes a second call a no-op anyway.
            drop_target_if_pointing_at(world, other_id, object_id);
            drop_target_if_pointing_at(world, object_id, other_id);
            send_to_client(
                world,
                other_client,
                server_packets::delete_object(object_id),
            );
            if let Some(cid) = my_client {
                send_to_client(world, cid, server_packets::delete_object(other_id));
            }
        }
    }
}

/// Java `World.removeVisibleObject` for a player leaving the world (logout /
/// restart / disconnect): `DeleteObject` to every player that could see them,
/// dropping dangling targets. The Java side also deletes every visible object
/// from the *leaver's* screen; their client is leaving the game scene anyway
/// (and the session may already be gone on the restart path), so that
/// direction is skipped. Call *before* removing the player from
/// `world.objects`.
pub(crate) fn on_leave_world(world: &mut World, object_id: i32) {
    let Some(region) = player_region(world, object_id) else {
        return;
    };
    let mut observers: Vec<(u32, i32)> = Vec::new();
    for (&cid, cs) in &world.clients {
        if let ClientSession::InGame(s) = cs {
            let other_id = s.player_object_id();
            if other_id == object_id {
                continue;
            }
            let Some(other_region) = player_region(world, other_id) else {
                continue;
            };
            if regions_adjacent(region, other_region) {
                observers.push((cid, other_id));
            }
        }
    }
    for (cid, other_id) in observers {
        // TargetUnselected before DeleteObject (Java `removeVisibleObject`
        // runs `setTarget(null)` first) — see `drop_target_notify`.
        drop_target_if_pointing_at(world, other_id, object_id);
        send_to_client(world, cid, server_packets::delete_object(object_id));
    }

    // `EVT_FORGET_OBJECT` at the surrounding NPCs' AI — logging out mid-fight
    // is the other way a mob loses its target. See `npc_ai::on_forget_object`.
    for npc_oid in world.npcs_visible_from(region) {
        crate::game_loop::npc::ai::on_forget_object(world, npc_oid, object_id);
    }
}

/// Java `updateWorldRegion`/`switchRegion` for a *moving NPC* (G9): re-derive
/// its region cell, re-index `World.npc_regions`, and send `NpcInfo` /
/// `DeleteObject` deltas to players whose 3×3×3 adjacency changed (dropping
/// dangling targets, as the player-side path does).
pub(crate) fn update_npc_region(world: &mut World, npc_object_id: i32) {
    let Some((new, old)) = world
        .objects
        .get_many_mut::<(&Position, &mut RegionCell)>(&npc_object_id)
        .map(|(pos, mut region)| {
            let new = region_of(pos.x, pos.y, pos.z);
            let old = region.0;
            if new != old {
                region.0 = new;
            }
            (new, old)
        })
    else {
        return;
    };
    if new == old {
        return;
    }
    if let Some(ids) = world.npc_regions.get_mut(&old) {
        ids.retain(|&id| id != npc_object_id);
    }
    world
        .npc_regions
        .entry(new)
        .or_default()
        .push(npc_object_id);

    // Deltas are collected first so the target drop (which needs `&mut World`
    // for its TargetUnselected broadcast) can run before the DeleteObject
    // send, matching Java `switchRegion` order.
    let npc_instance = crate::game_loop::helpers::instance_of(world, npc_object_id);
    let mut deltas: Vec<(u32, i32, bool)> = Vec::new(); // (client_id, player_id, appeared)
    // Same argument as the player-side delta: only the old and new 3×3×3 blocks
    // can contain a player whose view of this NPC changed. This runs for every
    // moving NPC that crosses a cell boundary, so it was the client scan that
    // hurt most during mass combat.
    let mut seen: std::collections::HashSet<i32> = std::collections::HashSet::new();
    // The loop body only reads, so the chained index iterators feed it
    // directly — no collected id Vec.
    for player_id in world
        .in_game_players_visible_from(old)
        .chain(world.in_game_players_visible_from(new))
    {
        if !seen.insert(player_id) {
            continue;
        }
        let Some(cid) = world.clients.client_of_player(player_id) else {
            continue;
        };
        let Some(player_region) = player_region(world, player_id) else {
            continue;
        };
        // A player only sees the NPC while sharing its instance.
        let same_instance =
            crate::game_loop::helpers::instance_of(world, player_id) == npc_instance;
        let was = regions_adjacent(old, player_region) && same_instance;
        let now = regions_adjacent(new, player_region) && same_instance;
        if was != now {
            deltas.push((cid, player_id, now));
        }
    }
    // The NpcInfo payload is identical for every gaining observer — build it
    // once and refcount it into each session (the `char_info_bytes` shape),
    // instead of re-running NpcView + visual effects + a 256-byte build per
    // observer on the mass-combat hot path. A localised npc is built per
    // observer, in its language, as Java builds every one.
    let localised = crate::game_loop::npc::npc_id_of(world, npc_object_id)
        .is_some_and(|id| world.localisations.has_npc_name(id));
    let info: Option<bytes::Bytes> = (!localised
        && deltas.iter().any(|&(_, _, appeared)| appeared))
    .then(|| npc_info_bytes(world, npc_object_id, None))
    .flatten();
    for (cid, player_id, appeared) in deltas {
        if appeared {
            if let Some(cs) = world.clients.get(&cid)
                && visible_for(world, npc_object_id, cs)
            {
                let pkt = if localised {
                    let lang = cs.recipient().map(|r| r.lang.as_str());
                    npc_info_bytes(world, npc_object_id, lang)
                } else {
                    info.clone()
                };
                if let Some(pkt) = pkt {
                    cs.send(pkt);
                }
            }
        } else {
            drop_target_if_pointing_at(world, player_id, npc_object_id);
            send_to_client(world, cid, server_packets::delete_object(npc_object_id));
        }
    }
}

/// The per-tick movement system plus Java's `setXYZ` → `updateWorldRegion`
/// coupling: advance every mover (`movement::tick`), then fire region switches
/// for anyone whose cell changed. `update_region` early-outs on an unchanged
/// cell, so the sweep is a cheap comparison per player on quiet ticks.
pub(crate) fn movement_tick(world: &mut World) {
    // `World.player_regions` backs every broadcast, and a site that relocates a
    // player without `World::set_player_region` would break it silently rather
    // than loudly. Re-derive it from the ECS and compare, once per tick, in
    // debug and test builds — this is the tick entry point the test harness
    // drives too (`tests::advance_world`), so the whole suite stands behind the
    // invariant. Compiled out of release entirely.
    #[cfg(debug_assertions)]
    world.debug_check_player_regions();

    let outcome = crate::model::movement::tick(world);
    // Only a player who moved this tick can have crossed a cell or zone
    // boundary here — everyone else's membership was settled by whichever
    // site last wrote their Position (see `TickOutcome::moved_players`).
    for id in &outcome.moved_players {
        update_region(world, *id);
        // Java couples `updatePosition` with `revalidateZone(false)` — the
        // 100-unit `last_validate` filter inside keeps this cheap per tick.
        crate::game_loop::space::zones::revalidate_zone(world, *id, false);
    }
    for id in outcome.moved_npcs {
        update_npc_region(world, id);
    }
    // `CreatureAI.onEvtArrived`: "if the Intention was AI_INTENTION_MOVE_TO,
    // set the Intention to AI_INTENTION_ACTIVE" — a mob that finishes its flee
    // leg starts thinking again (and re-acquires a target if the fear has since
    // worn off; if it hasn't, the next fear tick shoves it onward) — and then
    // `onEvtThink()`, right here on the 100 ms movement tick rather than at the
    // next 1 s AI period. That trailing think is what lets a mob that just
    // closed on its target swing immediately: the chase destination is already
    // shortened to attack range, so arrival means "in range".
    for id in &outcome.arrived {
        // A player's deferred couple ask (`NextAction(ARRIVED, MOVE_TO)`).
        crate::game_loop::client::couple_action::on_player_arrived(world, *id);
        if let Some(ai) = world
            .objects
            .get_component_mut::<crate::model::npc::NpcAi>(id)
        {
            if ai.intention == crate::model::npc::NpcIntention::MoveTo {
                ai.intention = crate::model::npc::NpcIntention::Active;
            }
            crate::game_loop::npc::ai::on_npc_arrived(world, *id);
        }
        // `onActionArrived`'s `ON_NPC_MOVE_FINISHED`, for every NPC whatever
        // its AI (players run their own and never reach it). Java notifies
        // async, so it lands after the think above.
        if let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, *id) {
            crate::game_loop::quests::dispatch::notify_move_finished(world, *id, npc_id);
        }
    }
    // Route advances need a `MoveToLocation` for the new segment — unlike
    // plain moves, the client only knows the previous segment's endpoint
    // (Java `moveToNextRoutePoint` → `broadcastMoveToLocation`).
    for id in outcome.route_advanced {
        let Some(Movement(m)) = world.objects.get_component::<Movement>(&id) else {
            continue;
        };
        let pkt = server_packets::move_to_location(
            id, m.dest_x, m.dest_y, m.dest_z, m.start_x, m.start_y, m.start_z,
        );
        broadcast::broadcast_including_self(world, id, &pkt);
    }
}

/// Clear `viewer`'s selection if it points at `object_id`.
///
/// Java's `removeVisibleObject` runs `setTarget(null)` before `DeleteObject`,
/// so a client never keeps a selection on something it can no longer see. The
/// no-op-when-it-points-elsewhere behaviour is what makes the symmetric pair of
/// calls on a mutual despawn safe to issue unconditionally.
fn drop_target_if_pointing_at(world: &mut World, viewer: i32, object_id: i32) {
    if crate::game_loop::combat::target::current(world, viewer) == Some(object_id) {
        crate::game_loop::combat::target::drop_target_notify(world, viewer);
    }
}

// Moved from helpers.
/// Java `World.forEachVisibleObject(origin, Creature.class, …)` — every living
/// creature (player **or** NPC) in `origin`'s own region cell or an adjacent
/// one, excluding `origin` itself.
///
/// Java's "visible" is exactly this region-neighbourhood test; there is no
/// line-of-sight or radius term in `forEachVisibleObject`, so none is applied
/// here either. Callers that need a distance or LOS filter add it themselves.
///
/// This is the general neighbour query the `RandomizeHate` deferral in the
/// hate-effects slice was waiting on: `faction_call`'s scan only ever walked
/// NPCs, so a mob could never be pointed at a *player* it wasn't already
/// fighting.
pub(crate) fn visible_creatures(world: &mut World, origin_object_id: i32) -> Vec<i32> {
    use crate::model::components::stats::Vitals;
    let Some(origin) = region_cell_of(world, origin_object_id) else {
        return Vec::new();
    };
    // Both halves come from the region indexes. This used to sweep every
    // entity in the store — all ~34.9k NPCs — and discard the 99.9% that were
    // nowhere near the origin.
    let mut out: Vec<i32> = world
        .players_visible_from(origin)
        .chain(world.npcs_visible_from(origin))
        .filter(|&oid| {
            oid != origin_object_id
                && world
                    .objects
                    .get_component::<Vitals>(&oid)
                    .is_some_and(|v| !v.dead)
        })
        .collect();
    // Sorted so the caller's `Rnd.get(size)` index maps to a stable candidate.
    // Java's iteration order is arbitrary too, and a uniform index over a
    // sorted list is still uniform — but this makes a forced roll in tests
    // pick a *known* creature instead of whatever the ECS happened to yield.
    out.sort_unstable();
    out
}
