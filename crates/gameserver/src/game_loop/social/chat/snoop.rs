//! GM snooping: mirroring a snooped player's chat lines to the watching GM.

use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::enums::ChatType;
use data::model::Player;
use network::server_packets::{self};

/// `SnoopQuit` (0xB4) — the GM closed a snoop window, so both halves of the
/// link come apart (`target.removeSnooper(player)` +
/// `player.removeSnooped(target)`).
///
/// Java takes the *snooped* player's object id off the wire and looks them up
/// in the world; a target who has since logged out is not found, and its
/// logout already took both halves apart ([`on_player_leave_world`]).
pub(crate) fn handle_snoop_quit(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(gm) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some(snooped) = r.read_i32() else {
        return;
    };
    // `World.getPlayer(_snoopID) == null` → return, before either side is
    // touched.
    if !world.objects.has_component::<Player>(&snooped) {
        return;
    }
    if let Some(target) = world.objects.get_component_mut::<Player>(&snooped) {
        target.snoop_listeners.retain(|&oid| oid != gm);
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&gm) {
        p.snooped.retain(|&oid| oid != snooped);
    }
}

/// One player chat line on its way to its listeners: the `CreatureSay` bytes
/// plus what `Snoop` repeats of it.
///
/// Java mirrors a line from the *receiving* end: `CreatureSay.runImpl(player)`
/// runs for every player the packet reaches and calls
/// `player.broadcastSnoop(type, senderName, text, this)`, so a GM snooping
/// someone (`//snoop`) sees what that player **hears** — their own lines
/// through the echo every channel sends its speaker, everyone else's as they
/// arrive — and gets each as the `CreatureSay` itself and as a `Snoop` naming
/// the snooped player.
pub(crate) struct ChatLine<'a> {
    pub packet: &'a [u8],
    pub chat_type: ChatType,
    /// The `CreatureSay`'s sender-name slot as the receiver sees it — the
    /// shown name, or `->name` on a whisper's echo.
    pub name: &'a str,
    pub text: &'a str,
}

impl ChatLine<'_> {
    /// Deliver the line to `receiver`, mirrored to whoever snoops them.
    pub(crate) fn send_to(&self, world: &World, receiver: i32) {
        helpers::send_to_player(world, receiver, self.packet.to_vec());
        self.mirror(world, receiver);
    }

    /// `receiver.broadcastSnoop(...)`, for a line already sent to `receiver`.
    /// A receiver with no client (an offline shop) runs no `runImpl`.
    pub(crate) fn mirror(&self, world: &World, receiver: i32) {
        if !is_snooped(world, receiver) {
            return;
        }
        mirror_parts(
            world,
            receiver,
            self.packet,
            self.chat_type,
            self.name,
            self.text,
        );
    }
}

/// A connected player some GM snoops: only such a receiver's `runImpl` has
/// anything to mirror. A receiver with no client (an offline shop) runs none.
fn is_snooped(world: &World, receiver: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&receiver)
        .is_some_and(|p| !p.snoop_listeners.is_empty())
        && helpers::client_for_player(world, receiver).is_some()
}

/// `broadcastSnoop`'s body: the `CreatureSay` itself and a `Snoop` naming the
/// snooped player, to each GM listening.
fn mirror_parts(
    world: &World,
    receiver: i32,
    packet: &[u8],
    chat_type: ChatType,
    name: &str,
    text: &str,
) {
    let Some(p) = world.objects.get_component::<Player>(&receiver) else {
        return;
    };
    let snoop = server_packets::snoop(receiver, &p.name, chat_type, name, text);
    for &gm in &p.snoop_listeners {
        helpers::send_to_player(world, gm, packet.to_vec());
        helpers::send_to_player(world, gm, snoop.clone());
    }
}

/// `CreatureSay.runImpl(receiver)` for a line built outside [`ChatLine`] — an
/// announcement, a GM-channel notice, a server line: the `Snoop` fields are
/// read back out of the `SAY2` bytes. Java's `Snoop` writes a null sender
/// name or text as an empty string (the system-message and NpcString forms).
pub(crate) fn mirror_say(world: &World, receiver: i32, packet: &[u8]) {
    if !is_snooped(world, receiver) {
        return;
    }
    let Some((chat_type, name, text)) = parse_say(packet) else {
        return;
    };
    mirror_parts(world, receiver, packet, chat_type, &name, &text);
}

/// [`mirror_say`] for a line sent to every player online.
pub(crate) fn mirror_say_to_all_online(world: &World, packet: &[u8]) {
    for receiver in world.in_game_player_oids() {
        mirror_say(world, receiver, packet);
    }
}

/// The channel, sender-name slot and text of a `SAY2` packet
/// (`server_packets::creature_say` / `creature_say_system`).
fn parse_say(packet: &[u8]) -> Option<(ChatType, String, String)> {
    if packet.first() != Some(&network::server_packets::opcodes::SAY2) {
        return None;
    }
    let body = packet.get(1..)?;
    let mut r = commons::network::PacketReader::new(body);
    let _sender = r.read_i32()?;
    let chat_type = ChatType::from_client_id(r.read_i32()?)?;
    // The system-message form: an int `charId` in the name slot and a message
    // id, nothing after — both null in Java's `Snoop`.
    let rest = body.get(8..)?;
    if rest.len() == 8 && rest[4..8] != (-1i32).to_le_bytes() {
        return Some((chat_type, String::new(), String::new()));
    }
    let name = r.read_string()?;
    let message_id = r.read_i32()?;
    let text = if message_id == -1 {
        r.read_string()?
    } else {
        String::new()
    };
    Some((chat_type, name, text))
}

// ---------------------------------------------------------------------------
// Shift-click item links (`Say2.parseAndPublishItem` + `RequestExRqItemLink`)
// ---------------------------------------------------------------------------
