//! Unicast send and system-message helpers.

use super::client_for_player;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::model;
use data::model::Player;
use network::server_packets::{self, SmParam, sm_ids, system_message_with};

/// Send one packet to a connected client — Java `GameClient.sendPacket`.
///
/// A direct `clients` lookup. Prefer this over [`send_to_player`] whenever the
/// handler already holds the client id, which packet handlers always do.
///
/// An html page (`NpcHtmlMessage`, `TutorialShowHtml`,
/// `ExNpcQuestHtmlMessage`) records its actions in the player's html action
/// registry on the way out, as Java's `AbstractHtmlPacket.runImpl` does when
/// the packet is sent.
pub(crate) fn send_to_client(world: &World, client_id: u32, packet: Vec<u8>) {
    send_html_checked(world, client_id, packet, true);
}

/// [`send_to_client`] for a page Java sends after `disableValidation()`
/// (the `EnterWorld` clan notice, the hero diary): its scope is cleared and
/// none of its actions are recorded.
pub(crate) fn send_html_unvalidated(world: &World, client_id: u32, packet: Vec<u8>) {
    send_html_checked(world, client_id, packet, false);
}

fn send_html_checked(world: &World, client_id: u32, packet: Vec<u8>, validate: bool) {
    if let Some(&opcode) = packet.first() {
        crate::game_loop::client::dispatch::log_server_packet(world, opcode);
    }
    if let Some(cs) = world.clients.get(&client_id) {
        if let Some(cache) = cs.html_actions() {
            cache.borrow_mut().on_send(&packet, validate);
        }
        cs.send(packet);
    }
}

/// Send one packet to the client driving `player_object_id` — Java
/// `Player.sendPacket`. No-op when that player is offline.
///
/// Keyed by **object id**, resolved through [`client_for_player`]'s reverse
/// index. Both this and [`send_to_client`] are O(1) now; prefer the latter
/// when the client id is already in hand, and reach for this when all you have
/// is the object id (scheduled tasks, effects resolved against a target).
///
/// `Decoy.sendPacket`: whatever is sent to a decoy goes to its owner.
pub(crate) fn send_to_player(world: &World, player_object_id: i32, packet: Vec<u8>) {
    if let Some(cid) = client_for_player(world, player_object_id) {
        send_to_client(world, cid, packet);
    } else if let Some(owner) = crate::game_loop::npc::decoy::owner_of(world, player_object_id)
        && let Some(cid) = client_for_player(world, owner)
    {
        send_to_client(world, cid, packet);
    }
}

/// [`send_to_player`] for a packet that may have nothing to show.
pub(crate) fn send_any_to_player(world: &World, player_object_id: i32, packet: Option<Vec<u8>>) {
    if let Some(packet) = packet {
        send_to_player(world, player_object_id, packet);
    }
}

/// [`send_to_player`] to each of `players`.
pub(crate) fn send_to_each(world: &World, players: impl IntoIterator<Item = i32>, packet: &[u8]) {
    for player in players {
        send_to_player(world, player, packet.to_vec());
    }
}

/// `SystemMessage` to a connected client. Pass `&[]` for a message with no
/// substitution parameters.
pub(crate) fn send_sm_to_client(world: &World, client_id: u32, id: i16, params: &[SmParam]) {
    send_to_client(world, client_id, system_message_with(id, params));
}

/// `SystemMessage` to a player by object id — the scanning counterpart of
/// [`send_sm_to_client`]. Pass `&[]` when the message takes no parameters.
pub(crate) fn send_sm_to_player(world: &World, player: i32, id: i16, params: &[SmParam]) {
    send_to_player(world, player, system_message_with(id, params));
}

/// A **bare** `SystemMessage` — one that takes no substitution parameters — to
/// a connected client. Most system messages are bare, so this saves the `&[]`
/// at the call site; reach for [`send_sm_to_client`] when there are params.
pub(crate) fn send_sm_bare_to_client(world: &World, client_id: u32, message_id: i16) {
    send_sm_to_client(world, client_id, message_id, &[]);
}

/// A bare `SystemMessage` to a player by object id — the object-id counterpart
/// of [`send_sm_bare_to_client`].
pub(crate) fn send_sm_bare_to_player(world: &World, player_object_id: i32, message_id: i16) {
    send_sm_to_player(world, player_object_id, message_id, &[]);
}

/// Java `Player.sendMessage(String)` — free text delivered as the `$s1` system
/// message, the only way the client renders an arbitrary string as a message
/// line.
pub(crate) fn send_message(world: &World, client_id: u32, text: &str) {
    let text = SmParam::Text(text.to_string());
    send_sm_to_client(world, client_id, sm_ids::S1_2, &[text]);
}

/// [`send_message`] by player object id.
pub(crate) fn send_text(world: &World, player_object_id: i32, text: &str) {
    let text = SmParam::Text(text.to_string());
    send_sm_to_player(world, player_object_id, sm_ids::S1_2, &[text]);
}

/// Java `Broadcast.toAllOnlinePlayers(text, false)` — a yellow announcement
/// line to every player in the world.
pub(crate) fn announce_to_all_online(world: &World, text: &str) {
    let packet =
        server_packets::creature_say(0, data::enums::ChatType::Announcement, "", text, None);
    world.broadcast_to_all_online(&packet);
    crate::game_loop::social::chat::snoop::mirror_say_to_all_online(world, &packet);
}

/// The full `SkillList` packet for an in-world player — their skill book plus
/// any transiently-granted clan skills (Java `sendSkillList`). `None` when the
/// object carries no skill book (not a live player). The single funnel every
/// `SkillList` resend goes through, so clan skills never fall off the list.
pub(crate) fn skill_list_packet(world: &World, object_id: i32) -> Option<Vec<u8>> {
    skill_list_rows(world, object_id).map(|rows| network::enter_world::skill_list_from_rows(&rows))
}

/// Java `Player.getSkillList()` for an in-world player: the rows `SkillList`
/// and `GMViewSkillInfo` write. `None` without a skill book.
pub(crate) fn skill_list_rows(
    world: &World,
    object_id: i32,
) -> Option<Vec<network::enter_world::SkillListRow>> {
    use data::model::components::skills::{ClanSkills, OptionSkills, SkillBook, SkillEnchants};
    let book = world.objects.get_component::<SkillBook>(&object_id)?;
    let empty = ClanSkills::default();
    let clan = world
        .objects
        .get_component::<ClanSkills>(&object_id)
        .unwrap_or(&empty);
    let no_options = OptionSkills::default();
    let options = world
        .objects
        .get_component::<OptionSkills>(&object_id)
        .unwrap_or(&no_options);
    // `refreshExpertisePenalty`'s `addSkill(WEAPON/ARMOR_GRADE_PENALTY)` and
    // `refreshOverloaded`'s `addSkill(WEIGHT_PENALTY)`: the port holds the
    // penalties as pump buffs outside the book, so they join the list here,
    // as the transient option grants do. The clone runs only while a penalty
    // is on.
    let ep = world
        .objects
        .get_component::<data::model::components::stats::ExpertisePenalty>(&object_id)
        .copied()
        .unwrap_or_default();
    let weight = world
        .objects
        .get_component::<data::model::components::stats::WeightPenalty>(&object_id)
        .map_or(0, |w| w.level);
    let with_penalty;
    let options = if ep.weapon > 0 || ep.armor > 0 || weight > 0 {
        let mut o = options.clone();
        for (id, level) in [
            (
                crate::game_loop::skills::expertise::WEAPON_GRADE_PENALTY,
                ep.weapon,
            ),
            (
                crate::game_loop::skills::expertise::ARMOR_GRADE_PENALTY,
                ep.armor,
            ),
            (
                crate::game_loop::stats::weight::WEIGHT_PENALTY_SKILL,
                weight,
            ),
        ] {
            if level > 0 {
                o.0.insert(id, level);
                o.1.remove(&id);
            }
        }
        with_penalty = o;
        &with_penalty
    } else {
        options
    };
    let no_enchants = SkillEnchants::default();
    let enchants = world
        .objects
        .get_component::<SkillEnchants>(&object_id)
        .unwrap_or(&no_enchants);
    // `_clan != null && _clan.getReputationScore() < 0`.
    let reputation_negative = world
        .objects
        .get_component::<Player>(&object_id)
        .and_then(|p| world.clans.get(&p.clan_id))
        .is_some_and(|c| c.reputation_score < 0);
    // `Player.getSkillList`: while transformed with transform skills, only
    // the skills `allowOnTransform` (the passives) and the transform's own
    // show.
    if let Some(transform_ids) =
        crate::game_loop::admin::transforms::transform_skill_ids(world, object_id)
    {
        let shown = |skills: &rustc_hash::FxHashMap<i32, i32>| {
            skills
                .iter()
                .filter(|&(&id, &level)| {
                    transform_ids.contains(&id)
                        || world.data.skill_data.get(id, level).is_some_and(|s| {
                            s.operate_type == data::model::skill::target::OperateType::Passive
                        })
                })
                .map(|(&id, &level)| (id, level))
                .collect()
        };
        return Some(network::enter_world::skill_list_rows(
            &SkillBook(shown(&book.0)),
            enchants,
            &ClanSkills(shown(&clan.0)),
            &OptionSkills(shown(&options.0), options.1.clone()),
            reputation_negative,
            &world.data,
        ));
    }
    Some(network::enter_world::skill_list_rows(
        book,
        enchants,
        clan,
        options,
        reputation_negative,
        &world.data,
    ))
}

/// Send a fresh `EtcStatusUpdate` to one player, built from their current state
/// (expertise grade penalties + silence/message-refusal), mirroring Java's
/// `sendPacket(new EtcStatusUpdate(this))` which reads it all off the player.
/// This is what redraws the grade-penalty and chat-block icons.
pub(crate) fn send_etc_status_update(world: &World, object_id: i32) {
    use data::model::components::player::AdminFlags;
    use data::model::components::stats::ExpertisePenalty;

    let Some(client_id) = client_for_player(world, object_id) else {
        return;
    };
    let ep = world
        .objects
        .get_component::<ExpertisePenalty>(&object_id)
        .copied()
        .unwrap_or_default();
    // Java `EtcStatusUpdate._mask` bit 0x01 = message-refusal OR chat-ban OR
    // silence; the chat-block icon is the union.
    let silence = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .is_some_and(|f| f.silence || f.message_refusal)
        || crate::game_loop::moderation::punishment::is_chat_banned(world, object_id);
    let (charges, souls) = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or((0, 0), |p| (p.charges, p.souls));
    let wp = world
        .objects
        .get_component::<model::components::stats::WeightPenalty>(&object_id)
        .map_or(0, |w| w.level);
    // Bit 0x02: `isInsideZone(ZoneId.DANGER_AREA)` — an effect zone's
    // danger icon.
    let danger = world
        .objects
        .get_component::<model::components::space::ZoneFlags>(&object_id)
        .is_some_and(|f| f.danger_area);
    // Bit 0x04: the Charm of Courage is held.
    let charm = world
        .objects
        .has_component::<model::components::player::CharmOfCourage>(&object_id);
    let mask = u8::from(silence) | if danger { 0x02 } else { 0 } | if charm { 0x04 } else { 0 };
    if let Some(cs) = world.clients.get(&client_id) {
        cs.send(network::enter_world::etc_status_update(
            charges, souls, wp, ep.weapon, ep.armor, mask,
        ));
    }
}

/// The clean logout teardown for a player (Java `Disconnection.of`): persist,
/// despawn, drop the session.
pub(crate) fn disconnect_player(world: &mut World, target: i32) {
    let Some(tcid) = client_for_player(world, target) else {
        return;
    };
    if let Some(ClientSession::InGame(session)) = world.clients.remove(&tcid) {
        crate::game_loop::net::store_and_remove_player(world, target);
        session.send(server_packets::leave_world());
    }
}

/// Java `Disconnection.of(client).defaultSequence(LeaveWorld)`, which works in
/// every connection state. An in-game client goes through the full teardown
/// (persist + despawn); anything earlier just gets the packet and has its
/// session dropped, which closes the socket when the outbound sender goes.
pub(crate) fn kick_client(world: &mut World, client_id: u32) {
    match world.player_oid(client_id) {
        Some(oid) => disconnect_player(world, oid),
        None => {
            if let Some(session) = world.clients.remove(&client_id) {
                session.send(server_packets::leave_world());
            }
        }
    }
}
/// Java `client.sendPacket(ActionFailed.STATIC_PACKET)` — the bare "I am not
/// doing that" reply, and the single most-sent packet in the port.
///
/// It is not optional politeness: the client arms a local "request in flight"
/// lock the moment it sends an action, and only a reply releases it. A handler
/// that returns without one leaves the player unable to click anything until
/// the next server packet happens to arrive. Every early return in a request
/// handler owes the client one of these.
///
/// [`send_sm_and_action_failed`] is the variant that explains *why* first.
pub(crate) fn send_action_failed(world: &World, client_id: u32) {
    send_to_client(world, client_id, server_packets::action_failed());
}

/// Send a `SystemMessage` + `ActionFailed` to one client — the standard
/// "request rejected" reply shape all over `Player.useMagic` /
/// `SkillCaster.checkUseConditions`.
pub(crate) fn send_sm_and_action_failed(
    world: &World,
    client_id: u32,
    message_id: i16,
    params: &[server_packets::SmParam],
) {
    if let Some(cs) = world.clients.get(&client_id) {
        cs.send(server_packets::system_message_with(message_id, params));
        cs.send(server_packets::action_failed());
    }
}
