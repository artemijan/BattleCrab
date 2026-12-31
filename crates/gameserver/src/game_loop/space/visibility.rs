//! Player↔player visibility, driven by the world-region grid — the port of
//! Java `World.addVisibleObject` / `switchRegion` / `removeVisibleObject` plus
//! `WorldObject.updateWorldRegion`. Two players see each other exactly while
//! their region cells are within each other's 3×3×3 surrounding block
//! (`model::region::regions_adjacent`); entering that block exchanges `CharInfo`,
//! leaving it exchanges `DeleteObject`, and every broadcast helper is scoped
//! by the same rule (`helpers::broadcast_to_others`).

use crate::game_loop::combat::pvp;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::session::ClientSession;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::components::space::{Movement, Position, RegionCell};
use data::model::region::{region_of, regions_adjacent};
use network::server_packets;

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
            object_id,
            (m.dest_x, m.dest_y, m.dest_z),
            (pos.x, pos.y, pos.z),
        ));
    }
}

/// Re-send a player's `CharInfo` to everyone who can currently see them.
///
/// Used when a field that only `CharInfo` carries changes — the cubic id list
/// has no incremental packet on this chronicle, so the whole record goes again.
pub(crate) fn refresh_char_info(world: &World, player_id: i32) {
    use data::model::components::space::RegionCell;
    let Some(from) = world
        .objects
        .get_component::<RegionCell>(&player_id)
        .copied()
    else {
        return;
    };
    // One player, many observers — build the packet once (see
    // `char_info_bytes`) and refcount it out.
    let Some(packet) = char_info_bytes(world, player_id, false) else {
        return;
    };
    for other_id in world.in_game_players_visible_from(from.0) {
        if other_id == player_id {
            continue;
        }
        let Some(cs) = world.clients.session_of_player(other_id) else {
            continue;
        };
        send_char_info_with(world, cs, player_id, &packet, false);
    }
}

/// `CharInfo` + follow-up state for one player, to one observer session.
/// A hidden player (`AdminFlags.hidden`) is described only to those
/// [`char_info_sight`] admits.
fn send_char_info(world: &World, observer: &ClientSession, player_id: i32) {
    let Some(packet) = char_info_bytes(world, player_id, false) else {
        return;
    };
    send_char_info_with(world, observer, player_id, &packet, true);
}

/// The `CharInfo` bytes describing one player.
///
/// These are the same for every observer, so a loop introducing one player to
/// several of them builds this **once** — the packet is the biggest the server
/// sends, and rebuilding it per observer meant re-reading the whole component
/// set, the abnormal visuals and the party state each time. The observer-
/// dependent parts (the hidden-GM filter, `RelationChanged`, the in-flight move)
/// live in [`send_char_info_with`]. `gm_see_invis` builds Java's
/// `CharInfo(player, true)` variant instead (see [`char_info_sight`]).
///
/// The view is the world one, so the water byte and the cursed-weapon stage
/// are real rather than the store-only defaults.
pub(crate) fn char_info_bytes(
    world: &World,
    player_id: i32,
    gm_see_invis: bool,
) -> Option<bytes::Bytes> {
    char_info_bytes_for(world, player_id, gm_see_invis, None)
}

/// `CharInfo(Decoy)`: `this(decoy.asPlayer())`, then the decoy's object id,
/// position and heading in place of the owner's. The owner's boat seat is
/// not carried over (Java keeps the vehicle id on a decoy standing on land;
/// J, fixed).
pub(crate) fn char_info_bytes_shown_as(
    world: &World,
    player_id: i32,
    shown_oid: i32,
    shown_pos: data::model::components::space::Position,
) -> Option<bytes::Bytes> {
    char_info_bytes_for(world, player_id, false, Some((shown_oid, shown_pos)))
}

fn char_info_bytes_for(
    world: &World,
    player_id: i32,
    gm_see_invis: bool,
    shown_as: Option<(i32, data::model::components::space::Position)>,
) -> Option<bytes::Bytes> {
    let shown_player;
    let shown_pos;
    let mut v = crate::game_loop::character::player_info::player_view(world, player_id)?;
    if let Some((oid, pos)) = shown_as {
        shown_player = data::model::Player {
            object_id: oid,
            ..v.p.clone()
        };
        shown_pos = pos;
        v.p = &shown_player;
        v.pos = &shown_pos;
        v.vehicle = None;
    }
    let cubics = world
        .objects
        .get_component::<crate::game_loop::skills::cubic::Cubics>(&player_id)
        .map(|c| c.ids())
        .unwrap_or_default();
    Some(bytes::Bytes::from(server_packets::char_info(
        &v,
        &crate::game_loop::skills::abnormal::visual_effects(world, player_id),
        &cubics,
        &server_packets::CharInfoState {
            gm_see_invis,
            ..crate::game_loop::character::player_info::char_info_state(world, player_id)
        },
    )))
}

/// Java `Player.isVisibleFor(viewer)` and the `CharInfo` variant `sendInfo`
/// picks: `None` when `viewer` may not see `subject`, else whether it gets
/// the GM see-invisible variant (`isInvisible() && viewer.isGM()`).
///
/// A visible player is seen by all. An invisible one (`//hide`, the `Hide`
/// effect) is still seen by a GM (`WorldObject.isVisibleFor`) and by its own
/// party (`Player.isVisibleFor`'s party arm), the party with the plain packet.
pub(crate) fn char_info_sight(world: &World, subject: i32, viewer: i32) -> Option<bool> {
    let hidden = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&subject)
        .is_some_and(|f| f.hidden);
    if !hidden {
        return Some(false);
    }
    let viewer_gm = world
        .objects
        .get_component::<data::model::Player>(&viewer)
        .is_some_and(|p| p.is_gm(&world.data));
    if viewer_gm {
        Some(true)
    } else if crate::game_loop::party::same_party(world, subject, viewer) {
        Some(false)
    } else {
        None
    }
}

/// Deliver a prebuilt [`char_info_bytes`] to one observer, with the parts that
/// genuinely differ per observer. `appearing`: the player has just come into
/// the observer's view (Java `sendInfo`), not a `CharInfo` refresh (Java
/// `broadcastCharInfo`, which sends neither the store title nor the second
/// `CharInfo`).
fn send_char_info_with(
    world: &World,
    observer: &ClientSession,
    player_id: i32,
    packet: &bytes::Bytes,
    appearing: bool,
) {
    // A session not yet in game has no player: it sees only the visible.
    let viewer = match observer {
        ClientSession::InGame(s) => Some(s.player_object_id()),
        _ => None,
    };
    let sent = match char_info_sight(world, player_id, viewer.unwrap_or(0)) {
        None => return,
        Some(false) => Some(packet.clone()),
        Some(true) => char_info_bytes(world, player_id, true),
    };
    if let Some(char_info) = &sent {
        observer.send(char_info.clone());
    }
    // `Player.sendInfo`: an airship rider is drawn aboard.
    if let Some(aboard) = crate::game_loop::space::airships::rider_packet(world, player_id) {
        observer.send(aboard);
    }
    // Java `Player.sendInfo` pairs each CharInfo with a RelationChanged, so the
    // viewer learns the relation bits CharInfo can't carry — notably the
    // clan-leader crown (`RELATION_LEADER`). Without it a leader shows no crown
    // to others outside a siege.
    if let Some(viewer) = viewer {
        observer.send(pvp::sendinfo_relation_changed(world, player_id, viewer));
    }
    // `sendInfo`: the open store's title, which only reached those in view
    // when the store opened; then, for a transformed player, the `CharInfo`
    // again ("Required for showing mount transformations to players that
    // just entered the game").
    if appearing
        && let Some(msg) =
            crate::game_loop::commerce::private_store::store_msg_for_viewer(world, player_id)
    {
        observer.send(msg);
    }
    if appearing
        && world
            .objects
            .get_component::<data::model::Player>(&player_id)
            .is_some_and(|p| p.transform_id != 0)
        && let Some(char_info) = sent
    {
        observer.send(char_info);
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

/// Send one NPC's `NpcInfo` to a session (skipping NPCs whose template went
/// missing — can't happen with a consistent datapack).
/// A servitor is introduced with `SummonInfo` (a pet with `ExPetInfo`, as
/// Java's `Summon.sendInfo` does) rather than `NpcInfo` — the
/// client needs the summon packet to render the owner's name under it and to
/// treat it as a summon rather than a monster.
///
/// The **owner** gets Java's other half of `Summon.sendInfo`:
/// `PetSummonInfo` (and a pet's `PetItemList`).
fn send_summon_info(
    world: &World,
    session: &ClientSession,
    servitor_oid: i32,
    viewer_oid: i32,
) -> bool {
    let Some(link) = world
        .objects
        .get_component::<data::model::components::summons::ServitorOf>(&servitor_oid)
        .copied()
    else {
        return false;
    };
    if link.owner_object_id == viewer_oid {
        // The owner's view is the `PetSummonInfo` one.
        crate::game_loop::servitor::send_info_to_owner(world, viewer_oid, servitor_oid);
        return true;
    }
    if hidden_from(world, servitor_oid, viewer_oid) {
        return true;
    }
    // `Summon.sendInfo`: `new SummonInfo(this, player, 0)`.
    if let Some(pkt) =
        crate::game_loop::servitor::summon_info_packet(world, servitor_oid, viewer_oid, 0, false)
    {
        session.send(pkt);
    }
    true
}

/// `Npc.sendInfo(viewer)`: `NpcInfo`, or `ServerObjectInfo` for an NPC whose
/// run speed is 0, or a fake player's `FakePlayerInfo` and store title.
fn send_npc_info(world: &World, session: &ClientSession, npc_id: i32, viewer: i32) {
    use crate::game_loop::npc::object_info;
    if let Some(pkt) = crate::game_loop::npc::fake_player::info_bytes(world, npc_id) {
        session.send(pkt);
        if let Some(msg) = crate::game_loop::npc::fake_player::store_message(world, npc_id) {
            session.send(msg);
        }
    } else if object_info::shown_as_server_object(world, npc_id) {
        if let Some(pkt) = object_info::server_object_info_for(world, npc_id, viewer) {
            session.send(pkt);
        }
    } else if let Some(pkt) = npc_info_bytes(world, npc_id) {
        session.send(pkt);
    }
}

/// One `NpcInfo` payload as refcountable `Bytes` — build once, send to any
/// number of observers.
pub(crate) fn npc_info_bytes(world: &World, npc_id: i32) -> Option<bytes::Bytes> {
    // `Decoy.sendInfo`: the owner's `CharInfo` in its place.
    if crate::game_loop::npc::decoy::owner_of(world, npc_id).is_some() {
        return crate::game_loop::npc::decoy::char_info_bytes(world, npc_id);
    }
    // `Npc.broadcastInfo` of a fake player: `FakePlayerInfo`.
    if let Some(pkt) = crate::game_loop::npc::fake_player::info_bytes(world, npc_id) {
        return Some(pkt);
    }
    let mut v = data::model::npc::NpcView::of(&world.objects, npc_id)?;
    v.in_water = in_water_zone(world, npc_id);
    let t = v.npc.template(&world.data)?;
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, npc_id);
    let clan = npc_clan_block(world, npc_id);
    Some(bytes::Bytes::from(server_packets::npc_info(
        &v,
        t,
        &world.cfg.npc,
        &world.cfg.champion,
        &visuals,
        clan,
    )))
}

/// `npc.isInsideZone(ZoneId.WATER)` for `NpcInfo`'s `SWIM_OR_FLY` — from the
/// zone index, since NPCs keep no zone flags.
pub(crate) fn in_water_zone(world: &World, npc_oid: i32) -> bool {
    world
        .objects
        .get_component::<Position>(&npc_oid)
        .is_some_and(|pos| {
            world
                .data
                .zone_data
                .zones_at(pos.x, pos.y, pos.z)
                .any(|z| z.kind == data::zone_data::ZoneKind::Water)
        })
}

/// `NpcInfo`'s CLAN gate — the spawn-time `crest_clan_id` (a TAX-zone NPC of
/// an owned castle with the crest display on), resolved to the owner clan's
/// crest ids at send time. Java shows it only for a non-monster standing in a
/// peace zone (`!npc.isMonster() && npc.isInsideZone(ZoneId.PEACE)`).
pub(crate) fn npc_clan_block(world: &World, npc_oid: i32) -> Option<[i32; 5]> {
    let npc = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)?;
    if npc.crest_clan_id == 0 {
        return None;
    }
    let t = npc.template(&world.data)?;
    // `Doppelganger` wears its summoner's clan anywhere (Java asks it to be
    // targetable and show its name); any other NPC only as a non-monster in a
    // peace zone.
    if t.type_name == "Doppelganger" {
        if !(t.targetable && t.show_name) {
            return None;
        }
    } else {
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
            .any(|z| z.kind == data::zone_data::ZoneKind::Peace);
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
fn player_region(world: &World, object_id: i32) -> Option<data::model::region::RegionKey> {
    region_cell_of(world, object_id)
}

/// Java `WorldObject.setInvisible` for a player — the GM's `//hide` and the
/// `Hide` effect share the flag. Hiding drops everyone's selection of them
/// and sends `DeleteObject`; showing re-runs the visibility exchange
/// (`broadcastInfo`).
pub(crate) fn set_invisible(world: &mut World, object_id: i32, invisible: bool) {
    use data::model::components::player::AdminFlags;
    let mut flags = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .copied()
        .unwrap_or_default();
    flags.hidden = invisible;
    world.objects.add_components(&object_id, flags);
    if invisible {
        crate::game_loop::combat::target::release_target_holders(world, object_id);
        // `WorldObject.setInvisible`: `DeleteObject` only to the onlookers
        // that may no longer see it (`!isVisibleFor`) — a GM and the party
        // keep it, and `broadcastInfo` redraws it for them (now with the
        // invisible byte / the see-invisible variant).
        if let Some(region) = region_cell_of(world, object_id) {
            let delete = bytes::Bytes::from(server_packets::delete_object(object_id));
            for viewer in world.in_game_players_visible_from(region) {
                if viewer != object_id
                    && char_info_sight(world, object_id, viewer).is_none()
                    && let Some(cs) = world.clients.session_of_player(viewer)
                {
                    cs.send(delete.clone());
                }
            }
        }
        refresh_char_info(world, object_id);
    } else if let Some(client_id) = client_for_player(world, object_id) {
        on_enter_world(world, client_id, object_id);
    }
}

/// `summon.setInvisible(value)`: hidden, the servitor is shown to GMs only —
/// `DeleteObject` to every other player who sees it (the owner too; Java's
/// `isVisibleFor` asks only `isGM`), and its `SummonInfo` goes to nobody else
/// until it shows again (`broadcastInfo`). The owner's `PetInfo` view stays.
pub(crate) fn set_summon_invisible(world: &mut World, servitor_oid: i32, invisible: bool) {
    use data::model::components::space::HiddenNpc;
    if invisible {
        world.objects.add_components(&servitor_oid, HiddenNpc);
        crate::game_loop::combat::target::release_target_holders(world, servitor_oid);
        if let Some(region) = region_cell_of(world, servitor_oid) {
            let delete = bytes::Bytes::from(server_packets::delete_object(servitor_oid));
            for viewer in world.in_game_players_visible_from(region) {
                if !crate::game_loop::helpers::is_gm(world, viewer)
                    && let Some(cs) = world.clients.session_of_player(viewer)
                {
                    cs.send(delete.clone());
                }
            }
        }
    } else {
        world.objects.remove_component::<HiddenNpc>(&servitor_oid);
        crate::game_loop::servitor::broadcast_summon_info(world, servitor_oid, false);
    }
}

/// `npc.setInvisible(value)` for an NPC that is no summon: hidden, it is
/// drawn for GMs only — `DeleteObject` to every other player in its instance
/// who sees it, its holders' targets released; shown again, it is introduced
/// to everyone around (`broadcastInfo`). A door (a `Creature` in Java) takes
/// the same path; shown again, it is re-sent as a door.
pub(crate) fn set_npc_invisible(world: &mut World, npc: i32, invisible: bool) {
    use data::model::components::space::HiddenNpc;
    if invisible {
        world.objects.add_components(&npc, HiddenNpc);
        // Only the players who can no longer see it lose it as a target (they
        // get the `DeleteObject`); a GM still sees it and keeps it.
        for holder in crate::game_loop::combat::target::players_targeting(world, npc) {
            if !crate::game_loop::helpers::is_gm(world, holder) {
                crate::game_loop::combat::target::drop_target_notify(world, holder);
            }
        }
        let Some(region) = region_cell_of(world, npc) else {
            return;
        };
        let instance = crate::game_loop::helpers::instance_of(world, npc);
        let gone = bytes::Bytes::from(server_packets::delete_object(npc));
        let viewers: Vec<i32> = world
            .players_visible_from(region)
            .filter(|&p| p != npc && crate::game_loop::helpers::instance_of(world, p) == instance)
            .collect();
        for player in viewers {
            if !crate::game_loop::helpers::is_gm(world, player)
                && let Some(cs) = world.clients.session_of_player(player)
            {
                cs.send(gone.clone());
            }
        }
    } else {
        world.objects.remove_component::<HiddenNpc>(&npc);
        if world.objects.has_component::<data::model::door::Door>(&npc) {
            // A door's `broadcastInfo` is its `sendInfo` to every player in
            // sight (`StaticObjectInfo` + `DoorStatusUpdate`).
            let Some(region) = region_cell_of(world, npc) else {
                return;
            };
            let instance = crate::game_loop::helpers::instance_of(world, npc);
            for player in world.players_visible_from(region) {
                if crate::game_loop::helpers::instance_of(world, player) == instance
                    && let Some(client) =
                        crate::game_loop::helpers::client_for_player(world, player)
                    && let Some(cs) = world.clients.get(&client)
                {
                    doors::send_door_info(world, cs, npc);
                }
            }
        } else {
            crate::game_loop::npc::introduce_npc(world, npc);
        }
    }
}

/// `!isVisibleFor(viewer)` for a hidden (`setInvisible`) servitor or door:
/// drawn for GMs only.
pub(crate) fn hidden_from(world: &World, object_id: i32, viewer: i32) -> bool {
    world
        .objects
        .has_component::<data::model::components::space::HiddenNpc>(&object_id)
        && !crate::game_loop::helpers::is_gm(world, viewer)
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
        // A hidden trap takes nothing (`Trap.sendInfo`).
        if send_summon_info(world, my_session, npc_id, object_id)
            || !crate::game_loop::skills::trap::shown_to(world, npc_id, object_id)
        {
            continue;
        }
        send_npc_info(world, my_session, npc_id, object_id);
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
    for (ship, packets) in vehicles_visible_from(world, my_region) {
        send_vehicle_info(world, my_session, ship, packets);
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

/// `StaticObject.sendInfo(player)`, or a fence's.
fn send_static_object_info(world: &World, session: &ClientSession, object_id: i32) {
    if let Some(so) = world
        .objects
        .get_component::<data::model::static_object::StaticObj>(&object_id)
    {
        session.send(server_packets::static_object_info(so));
    }
    for packet in crate::game_loop::space::fences::description(world, object_id) {
        session.send(packet);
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
    if !data::model::region::on_region_grid(pos.x, pos.y) {
        dispose_out_of_bounds(world, object_id);
        return;
    }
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
    // both blocks costs at most 18 column lookups; the client scan this replaced cost
    // one adjacency test per player online.
    let mut seen: rustc_hash::FxHashSet<i32> = rustc_hash::FxHashSet::default();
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
    // `EVT_FORGET_OBJECT` at the mover's own AI for what dropped out of its
    // block, ahead of its `setTarget(null)` as in Java: a cast aimed there is
    // aborted (gated on nothing being selected) and an AI target (the
    // intention's, or the one an ended intention left) out of sight sets the
    // player IDLE.
    let cast_aim = world
        .objects
        .get_component::<data::model::components::combat::Casting>(&object_id)
        .map(|c| c.0.target_object_id);
    let ai_aim = crate::game_loop::combat::ai_target(world, object_id);
    for aim in [cast_aim, ai_aim.filter(|&a| Some(a) != cast_aim)]
        .into_iter()
        .flatten()
    {
        if aim != object_id && region_cell_of(world, aim).is_some_and(|r| !regions_adjacent(new, r))
        {
            crate::game_loop::combat::player_forget_object(world, object_id, aim);
        }
    }
    // Dangling-target drop: Java `switchRegion` runs `setTarget(null)`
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
    crate::game_loop::npc::ai::hate::npcs_forget_object(world, object_id, old, Some(new));

    // NPC deltas: NpcInfo for NPCs entering the 3×3×3 block, DeleteObject for
    // NPCs leaving it. The npc_regions index makes this a walk over the two
    // blocks (nine column lookups each).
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
                && crate::game_loop::skills::trap::shown_to(world, npc_id, object_id)
                && !send_summon_info(world, cs, npc_id, object_id)
            {
                send_npc_info(world, cs, npc_id, object_id);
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
        // Ships (airships and ferries), the same way.
        for (ship, packets) in vehicles_visible_from(world, new) {
            if world
                .objects
                .get_component::<RegionCell>(&ship)
                .is_some_and(|c| !regions_adjacent(old, c.0))
            {
                send_vehicle_info(world, cs, ship, packets);
            }
        }
        for (ship, _) in vehicles_visible_from(world, old) {
            if world
                .objects
                .get_component::<RegionCell>(&ship)
                .is_some_and(|c| !regions_adjacent(new, c.0))
            {
                cs.send(server_packets::delete_object(ship));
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
                for id in crate::game_loop::space::fences::ids(world, so_id) {
                    cs.send(server_packets::delete_object(id));
                }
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
        // (its cell is in that 3×3), so only the leave test remains — and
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
                        mover_info = char_info_bytes(world, object_id, false);
                        mover_info.as_ref()
                    }
                };
                if let Some(packet) = packet {
                    send_char_info_with(world, cs, object_id, packet, true);
                }
            }
            if let Some(cs) = my_client.and_then(|cid| world.clients.get(&cid)) {
                send_char_info(world, cs, other_id);
            }
        } else {
            // Target drops (with their TargetUnselected) precede the
            // DeleteObject, as in Java. The mover's own target was already
            // handled above; the guard makes a second call a no-op anyway.
            crate::game_loop::combat::player_forget_object(world, other_id, object_id);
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
/// direction is skipped but for the leaver's own cast abort. Call *before*
/// removing the player from `world.objects`.
pub(crate) fn on_leave_world(world: &mut World, object_id: i32) {
    let Some(region) = player_region(world, object_id) else {
        return;
    };
    // Every intention or running cast aimed at the leaver keeps its last
    // spot, in view or not; the forget below ends the in-view ones.
    crate::game_loop::combat::keep_leaving_target_spot(world, object_id);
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
        // runs `setTarget(null)` first) — see `drop_target_notify`. The
        // observer's AI forgets the leaver first (`EVT_FORGET_OBJECT`).
        crate::game_loop::combat::player_forget_object(world, other_id, object_id);
        drop_target_if_pointing_at(world, other_id, object_id);
        send_to_client(world, cid, server_packets::delete_object(object_id));
    }

    // The leaver's own AI forgets what it saw (`object.isCreature()` leg):
    // a cast aimed at another visible object — on a teleport that runs after
    // `setTarget(null)`, so it is always aborted — and an AI target in view,
    // which (an ended intention's included) sets the leaver IDLE.
    let cast_aim = world
        .objects
        .get_component::<data::model::components::combat::Casting>(&object_id)
        .map(|c| c.0.target_object_id);
    let ai_aim = crate::game_loop::combat::ai_target(world, object_id);
    for aim in [cast_aim, ai_aim.filter(|&a| Some(a) != cast_aim)]
        .into_iter()
        .flatten()
    {
        if aim != object_id
            && region_cell_of(world, aim).is_some_and(|r| regions_adjacent(region, r))
        {
            crate::game_loop::combat::player_forget_object(world, object_id, aim);
        }
    }

    // `EVT_FORGET_OBJECT` at the surrounding NPCs' AI — logging out mid-fight
    // is the other way a mob loses its target. See `npc_ai::on_forget_object`.
    for npc_oid in world.npcs_visible_from(region) {
        crate::game_loop::npc::ai::on_forget_object(world, npc_oid, object_id);
    }
}

/// Java `World.disposeOutOfBoundsObject`, which `getRegion` runs when the
/// position falls off the region grid (`model::region::on_region_grid`):
/// - a player is stopped back at its last server position
///   (`stopMove(getLastServerPosition())`);
/// - a summon is unsummoned;
/// - any other NPC is deleted (`deleteMe`), with Java's two log lines.
///
/// The object keeps its old region cell until then, so the removals broadcast
/// to the players who could see it.
///
/// J, fixed: when the last server position is itself off the grid, Java's
/// `stopMove` lands in `getRegion` again and recurses until the stack
/// overflows. The port stops the player where it is.
pub(crate) fn dispose_out_of_bounds(world: &mut World, object_id: i32) {
    if let Some(last) = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .map(|p| p.last_server_position)
    {
        let back = data::model::region::on_region_grid(last.0, last.1).then_some(last);
        crate::game_loop::space::position::stop_move_at(world, object_id, back);
        return;
    }
    if world
        .objects
        .has_component::<data::model::components::summons::ServitorOf>(&object_id)
    {
        crate::game_loop::servitor::unsummon(world, object_id);
        return;
    }
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    if let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&object_id)
    {
        let name = world
            .data
            .npc_data
            .get(npc.npc_id)
            .map_or("", |t| t.name.as_str());
        tracing::warn!(
            "Deleting npc {name} NPCID[{}] from invalid location X:{} Y:{} Z:{}",
            npc.npc_id,
            pos.x,
            pos.y,
            pos.z
        );
        // Java adds the spawn's heading, which the port does not keep.
        let (sx, sy, sz) = npc.spawn_loc;
        tracing::warn!("Spawn location X:{sx} Y:{sy} Z:{sz}");
    }
    crate::game_loop::npc::death::delete_me(world, object_id);
}

/// Java `updateWorldRegion`/`switchRegion` for a *moving NPC* (G9): re-derive
/// its region cell, re-index `World.npc_regions`, and send `NpcInfo` /
/// `DeleteObject` deltas to players whose 3×3 adjacency changed (dropping
/// dangling targets, as the player-side path does).
pub(crate) fn update_npc_region(world: &mut World, npc_object_id: i32) {
    if let Some(pos) = maybe_position(world, npc_object_id)
        && !data::model::region::on_region_grid(pos.x, pos.y)
    {
        dispose_out_of_bounds(world, npc_object_id);
        return;
    }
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
    world.move_npc_region(old, new, npc_object_id);

    // `switchRegion` at the NPCs' AIs: the mover forgets its own AI target
    // when that drops out of its block, and every NPC that drops out of the
    // mover's block and holds the mover as its target forgets it
    // (`FORGET_OBJECT` → `setTarget(null)`). The mover's own handler opens
    // with `abortCast(sc -> sc.getTarget() == object)`, ahead of its
    // `setTarget(null)`: a cast at something now out of its block stops when
    // the mover has nothing selected.
    if let Some(cast_at) = world
        .objects
        .get_component::<data::model::components::combat::Casting>(&npc_object_id)
        .map(|c| c.0.target_object_id)
        .filter(|&t| t != 0 && t != npc_object_id)
        && region_cell_of(world, cast_at)
            .is_some_and(|r| regions_adjacent(old, r) && !regions_adjacent(new, r))
    {
        crate::game_loop::npc::ai::hate::abort_npc_cast_aimed_at(world, npc_object_id, cast_at);
    }
    if let Some(aim) = world
        .objects
        .get_component::<data::model::npc::NpcAi>(&npc_object_id)
        .map(|ai| ai.target)
        .filter(|&t| t != 0 && t != npc_object_id)
        && region_cell_of(world, aim)
            .is_some_and(|r| regions_adjacent(old, r) && !regions_adjacent(new, r))
    {
        crate::game_loop::npc::ai::on_forget_object(world, npc_object_id, aim);
    }
    crate::game_loop::npc::ai::hate::npcs_forget_object(world, npc_object_id, old, Some(new));

    // Deltas are collected first so the target drop (which needs `&mut World`
    // for its TargetUnselected broadcast) can run before the DeleteObject
    // send, matching Java `switchRegion` order.
    let npc_instance = crate::game_loop::helpers::instance_of(world, npc_object_id);
    let mut deltas: Vec<(u32, i32, bool)> = Vec::new(); // (client_id, player_id, appeared)
    // Same argument as the player-side delta: only the old and new 3×3×3 blocks
    // can contain a player whose view of this NPC changed. This runs for every
    // moving NPC that crosses a cell boundary, so it was the client scan that
    // hurt most during mass combat.
    let mut seen: rustc_hash::FxHashSet<i32> = rustc_hash::FxHashSet::default();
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
        if was != now
            && (!now || crate::game_loop::skills::trap::shown_to(world, npc_object_id, player_id))
        {
            deltas.push((cid, player_id, now));
        }
    }
    // The NpcInfo payload is identical for every gaining observer — build it
    // once and refcount it into each session (the `char_info_bytes` shape),
    // instead of re-running NpcView + visual effects + a 256-byte build per
    // observer on the mass-combat hot path.
    let info: Option<bytes::Bytes> = deltas
        .iter()
        .any(|&(_, _, appeared)| appeared)
        .then(|| npc_info_bytes(world, npc_object_id))
        .flatten();
    for (cid, player_id, appeared) in deltas {
        if appeared {
            if let (Some(cs), Some(pkt)) = (world.clients.get(&cid), info.as_ref()) {
                cs.send(pkt.clone());
            }
        } else {
            crate::game_loop::combat::player_forget_object(world, player_id, npc_object_id);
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
    {
        world.debug_check_player_regions();
        world.debug_check_summon_regions();
    }

    crate::game_loop::space::position::stop_at_obstacles(world);
    let outcome = crate::game_loop::space::movement::tick(world);
    // Only a player who moved this tick can have crossed a cell or zone
    // boundary here — everyone else's membership was settled by whichever
    // site last wrote their Position (see `TickOutcome::moved_players`).
    for id in &outcome.moved_players {
        update_region(world, *id);
        // Java couples `updatePosition` with `revalidateZone(false)` — the
        // 100-unit `last_validate` filter inside keeps this cheap per tick.
        crate::game_loop::space::zones::revalidate_zone(world, *id, false);
    }
    for &id in &outcome.moved_npcs {
        update_npc_region(world, id);
        crate::game_loop::space::zones::revalidate_npc_zone(world, id, false);
    }
    // `updatePosition`'s tail: an attackable chasing a target re-announces
    // its move once a second (`broadcastMoveToLocation()`, throttled to 10
    // game ticks since the move's `lastBroadcastTime`). A move never
    // announced through it (a direct chase's `MoveToPawn`) resends on its
    // first update — never on the tick it was made, which Java's
    // `updatePosition` skips (`moveTimestamp == gameTicks`).
    for &id in &outcome.moved_npcs {
        let Some(Movement(m)) = world.objects.get_component::<Movement>(&id) else {
            continue;
        };
        let due = match m.last_broadcast_tick {
            Some(last) => world.tick.saturating_sub(last) >= 10,
            None => world.tick != m.start_tick,
        };
        if !due {
            continue;
        }
        // `isAttackable() && (target != null)`: the AI's target, whatever the
        // intention and whatever the move.
        let has_target = world
            .objects
            .get_component::<data::model::npc::NpcAi>(&id)
            .is_some_and(|ai| ai.target != 0);
        if has_target
            && crate::game_loop::npc::npc_template(world, id)
                .is_some_and(|t| t.is_attackable_class())
        {
            broadcast_move_to_location(world, id);
            if let Some(Movement(m)) = world.objects.get_component_mut::<Movement>(&id) {
                m.last_broadcast_tick = Some(world.tick);
            }
        }
    }
    for id in &outcome.arrived {
        // "Broadcast MoveToLocation on arrived": `updatePosition`, ahead of
        // the `ARRIVED` event, for a mover that is not stopping part-way along
        // a geodata route.
        if !outcome.route_stopped.contains(id) {
            broadcast_move_to_location(world, *id);
        }
        // `notifyAction(ARRIVED)`. An NPC (or summon) runs
        // `CreatureAI.onActionArrived` — shared with the in-place arrival —
        // and then `ON_NPC_MOVE_FINISHED` for every NPC whatever its AI
        // (players run their own and never reach it). Java notifies async,
        // so it lands after the think.
        if world.objects.has_component::<data::model::npc::Npc>(id) {
            if crate::game_loop::npc::ai::on_npc_action_arrived(world, *id)
                && let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, *id)
            {
                crate::game_loop::quests::dispatch::notify_move_finished(world, *id, npc_id);
            }
            continue;
        }
        // `CreatureAI.onActionArrived` opens with `revalidateZone(true)`: a
        // short walk across a zone border is not left to the 100-unit filter.
        crate::game_loop::space::zones::revalidate_zone(world, *id, true);
        // `clientStoppedMoving`: the end of a direct `moveToPawn` leg (an
        // attack, cast, interact or pick-up chase) ends in `StopMove`. Not
        // while casting (`notifyAction`'s ARRIVED gate).
        if !world
            .objects
            .has_component::<data::model::components::combat::Casting>(id)
        {
            crate::game_loop::space::position::client_stopped_moving(world, *id);
            // `if (getIntention() == MOVE_TO) setIntention(ACTIVE)`: IDLE for a
            // player, which also forgets a move held back for later. A walk
            // no intention ordered (a knock-back, a charge) arrives under
            // IDLE and runs no `setIntention`.
            if crate::game_loop::space::position::move_to::is_move_to_intention(world, *id) {
                crate::game_loop::combat::set_player_idle_intention(world, *id);
            }
        }
        crate::game_loop::social::couple_action::on_next_action(world, *id, false);
        crate::game_loop::character::sit_stand::on_arrived(world, *id);
        // The keyboard walk ends with its walk (F269).
        if let Some(p) = world.objects.get_component_mut::<data::model::Player>(id) {
            p.cursor_key_movement = false;
        }
    }
    // Route advances need a `MoveToLocation` for the new segment — unlike
    // plain moves, the client only knows the previous segment's endpoint
    // (Java `moveToNextRoutePoint` → `broadcastMoveToLocation`).
    for id in outcome.route_advanced {
        // A route point is an arrival too (`onActionArrived` →
        // `revalidateZone(true)` before `moveToNextRoutePoint`). J, fixed:
        // Java skips the whole `onActionArrived` for a mover casting at a
        // route point, which leaves it halted there with its move still set
        // and never arriving; the port walks it on along its route.
        crate::game_loop::space::zones::revalidate_zone(world, id, true);
        announce_route_point(world, id);
    }
}

/// `moveToNextRoutePoint`'s tail for a mover whose move was just rewritten
/// to its next route point: `broadcastMoveToLocation(true)` for the new
/// segment, and a segment longer than 3 s arms its own `ARRIVED_REVALIDATE`.
pub(crate) fn announce_route_point(world: &mut World, id: i32) {
    let Some(Movement(m)) = world.objects.get_component::<Movement>(&id) else {
        return;
    };
    let pkt = server_packets::move_to_location(
        id,
        (m.dest_x, m.dest_y, m.dest_z),
        (m.start_x, m.start_y, m.start_z),
    );
    let ticks = m.total_ticks;
    broadcast::broadcast_including_self(world, id, &pkt);
    crate::game_loop::combat::arm_arrived_revalidate(world, id, ticks);
}

/// `Creature.broadcastMoveToLocation` for a mover the movement tick reached:
/// a playable (player or summon) sends `MoveToLocation`; an NPC chasing in
/// the ATTACK or FOLLOW intention sends `MoveToPawn` toward its pawn unless
/// its move is still on a geodata route, anything else `MoveToLocation`.
/// Java's "neighbouring region active" gate on a targetless NPC is the
/// broadcast's own reach here. On arrival the move is already gone, and the
/// destination is where the mover stands. The target is the AI's
/// (`NpcAi.target`), which a plain `moveTo` keeps: an NPC that walks in the
/// ATTACK intention announces `MoveToPawn` at offset 0.
pub(crate) fn broadcast_move_to_location(world: &World, id: i32) {
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, id) else {
        return;
    };
    let (dest, on_route) = world.objects.get_component::<Movement>(&id).map_or(
        ((pos.x, pos.y, pos.z), false),
        |Movement(m)| {
            (
                (m.dest_x, m.dest_y, m.dest_z),
                m.geo_path.as_ref().is_some_and(|g| g.has_next()),
            )
        },
    );
    let is_player = world.objects.has_component::<data::model::Player>(&id);
    let to_location = || server_packets::move_to_location(id, dest, (pos.x, pos.y, pos.z));
    if is_player {
        broadcast::broadcast_including_self(world, id, &to_location());
        return;
    }
    let pawn = if crate::game_loop::servitor::owner_of(world, id).is_some() {
        None
    } else {
        world
            .objects
            .get_component::<data::model::npc::NpcAi>(&id)
            .filter(|ai| {
                ai.target != 0
                    && (ai.intention == data::model::npc::NpcIntention::Attack
                        || world
                            .objects
                            .get_component::<data::model::components::space::NpcFollow>(&id)
                            .is_some_and(|f| f.follow_intention))
            })
            .map(|ai| (ai.target, ai.pawn_offset))
    };
    let pkt = match pawn {
        Some((target, offset)) if target != id && !on_route => {
            match crate::game_loop::space::position::maybe_position(world, target) {
                Some(t) => server_packets::move_to_pawn(
                    id, target, offset, pos.x, pos.y, pos.z, t.x, t.y, t.z,
                ),
                None => to_location(),
            }
        }
        _ => to_location(),
    };
    broadcast::broadcast_from(world, id, &pkt);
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
    use data::model::components::stats::Vitals;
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

/// A ship (airship or ferry) moved from region `old` to `new`: players who
/// see it now and didn't before get `packets` (its `sendInfo`), players who
/// no longer see it get a `DeleteObject`. Its riders are left alone.
pub(crate) fn vehicle_changed_region(
    world: &World,
    vehicle: i32,
    (old, new): (
        data::model::region::RegionKey,
        data::model::region::RegionKey,
    ),
    aboard: &[i32],
    packets: &[Vec<u8>],
) {
    let seen_now: Vec<i32> = world
        .in_game_players_visible_from(new)
        .filter(|p| !aboard.contains(p))
        .collect();
    let seen_before: Vec<i32> = world.in_game_players_visible_from(old).collect();
    for &p in seen_now.iter().filter(|p| !seen_before.contains(p)) {
        if let Some(cs) = crate::game_loop::helpers::client_for_player(world, p)
            .and_then(|cid| world.clients.get(&cid))
        {
            send_vehicle_info(world, cs, vehicle, packets.to_vec());
        }
    }
    for p in seen_before
        .into_iter()
        .filter(|p| !seen_now.contains(p) && !aboard.contains(p))
    {
        crate::game_loop::helpers::send_to_player(world, p, server_packets::delete_object(vehicle));
    }
}

/// A ship's `sendInfo` packets to one session. A clan airship's
/// (`ControllableAirShip.sendInfo`) puts its captain's own `sendInfo` after
/// the ship's `ExAirShipInfo` and before the flight (`describeStateToPlayer`),
/// so the steerer is drawn on a ship the client already knows.
fn send_vehicle_info(world: &World, session: &ClientSession, ship: i32, packets: Vec<Vec<u8>>) {
    let mut packets = packets.into_iter();
    if let Some(info) = packets.next() {
        session.send(info);
    }
    let viewer = match session {
        ClientSession::InGame(s) => s.player_object_id(),
        _ => 0,
    };
    if let Some(captain) = crate::game_loop::space::airships::captain_of(world, ship)
        && captain != viewer
    {
        send_char_info(world, session, captain);
    }
    for pkt in packets {
        session.send(pkt);
    }
}

/// The ships a player in `region` sees, each with its `sendInfo` packets:
/// airships, ferries and lifts alike.
fn vehicles_visible_from(
    world: &World,
    region: data::model::region::RegionKey,
) -> Vec<(i32, Vec<Vec<u8>>)> {
    use crate::game_loop::space::{airships, boats, shuttles};
    boats::seen_from(world, &world.air_ships, region)
        .into_iter()
        .map(|s| (s, airships::description(world, s)))
        .chain(
            boats::seen_from(world, &world.boats, region)
                .into_iter()
                .map(|b| (b, boats::description(world, b))),
        )
        .chain(
            boats::seen_from(world, &world.shuttles, region)
                .into_iter()
                .map(|s| (s, shuttles::description(world, s))),
        )
        .collect()
}
