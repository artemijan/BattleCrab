use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::enums::ChatType;
use data::model::Player;
use network::server_packets::{self};

pub(crate) fn handle_snoop_quit(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((gm, snooped)) = helpers::player_and_fields::<i32>(world, client_id, body) else {
        return;
    };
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

/// Lines are mirrored at the receiving end, so a GM sees what the snooped
/// player hears, their own echoes included.
pub(crate) struct ChatLine<'a> {
    pub packet: &'a [u8],
    pub chat_type: ChatType,
    pub name: &'a str,
    pub text: &'a str,
}

impl ChatLine<'_> {
    pub(crate) fn send_to(&self, world: &World, receiver: i32) {
        helpers::send_to_player(world, receiver, self.packet.to_vec());
        self.mirror(world, receiver);
    }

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

fn is_snooped(world: &World, receiver: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&receiver)
        .is_some_and(|p| !p.snoop_listeners.is_empty())
        && helpers::client_for_player(world, receiver).is_some()
}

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

pub(crate) fn mirror_say(world: &World, receiver: i32, packet: &[u8]) {
    if !is_snooped(world, receiver) {
        return;
    }
    let Some((chat_type, name, text)) = parse_say(packet) else {
        return;
    };
    mirror_parts(world, receiver, packet, chat_type, &name, &text);
}

pub(crate) fn mirror_say_to_all_online(world: &World, packet: &[u8]) {
    for receiver in world.in_game_player_oids() {
        mirror_say(world, receiver, packet);
    }
}

fn parse_say(packet: &[u8]) -> Option<(ChatType, String, String)> {
    if packet.first() != Some(&network::server_packets::opcodes::SAY2) {
        return None;
    }
    let body = packet.get(1..)?;
    let mut r = commons::network::PacketReader::new(body);
    let _sender = r.read_i32()?;
    let chat_type = ChatType::from_client_id(r.read_i32()?)?;
    // The system-message form is an int `charId` in the name slot and a message
    // id, with no name or text.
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
