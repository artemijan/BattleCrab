use super::*;
use commons::number::ToNumber;

/// One value in a packet. Its type decides how it is written, so a value that
/// is not an `i32` needs its type: `&0u8`.
pub(crate) trait BodyField {
    fn put(&self, w: &mut PacketWriter);
}

impl BodyField for u8 {
    fn put(&self, w: &mut PacketWriter) {
        w.write_u8(*self);
    }
}

impl BodyField for i16 {
    fn put(&self, w: &mut PacketWriter) {
        w.write_i16(*self);
    }
}

impl BodyField for i32 {
    fn put(&self, w: &mut PacketWriter) {
        w.write_i32(*self);
    }
}

impl BodyField for i64 {
    fn put(&self, w: &mut PacketWriter) {
        w.write_i64(*self);
    }
}

impl BodyField for &str {
    fn put(&self, w: &mut PacketWriter) {
        w.write_string(self);
    }
}

pub(crate) struct SizedStr<'a>(pub(crate) &'a str);

impl BodyField for SizedStr<'_> {
    fn put(&self, w: &mut PacketWriter) {
        w.write_sized_string(self.0);
    }
}

impl<A: BodyField, B: BodyField> BodyField for (A, B) {
    fn put(&self, w: &mut PacketWriter) {
        w.write_bytes(&packet_body(&[&self.0, &self.1]));
    }
}

impl<A: BodyField, B: BodyField, C: BodyField> BodyField for (A, B, C) {
    fn put(&self, w: &mut PacketWriter) {
        w.write_bytes(&packet_body(&[&self.0, &self.1, &self.2]));
    }
}

impl<T: BodyField> BodyField for &[T] {
    fn put(&self, w: &mut PacketWriter) {
        w.write_i32(self.len().to_i32());
        self.iter().for_each(|field| field.put(w));
    }
}

impl<T: BodyField> BodyField for Option<T> {
    fn put(&self, w: &mut PacketWriter) {
        if let Some(field) = self {
            field.put(w);
        }
    }
}

pub(crate) fn packet_body(fields: &[&dyn BodyField]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    for field in fields {
        field.put(&mut w);
    }
    w.into_bytes()
}

pub(crate) fn item_count_body(object_id: i32, count: i64) -> Vec<u8> {
    packet_body(&[&object_id, &count])
}

pub(crate) fn multisell_choose_body(list_id: i32, entry_id: i32, amount: i64) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(list_id);
    w.write_i32(entry_id);
    w.write_i64(amount);
    w.write_i16(0);
    w.write_i32(0);
    w.write_i32(0);
    // -2 is the client's id for no attack attribute.
    w.write_i16(-2);
    for _ in 0..7 {
        w.write_i16(0);
    }
    w.write_u8(0);
    w.write_u8(0);
    w.into_bytes()
}

pub(crate) fn magic_skill_use_body(magic_id: i32, ctrl: bool) -> Vec<u8> {
    packet_body(&[&magic_id, &i32::from(ctrl), &0u8])
}

pub(crate) fn magic_skill_use_body_shift(magic_id: i32, ctrl: bool) -> Vec<u8> {
    packet_body(&[&magic_id, &i32::from(ctrl), &1u8])
}

pub(crate) fn use_item_body(object_id: i32) -> Vec<u8> {
    packet_body(&[&object_id, &0])
}

pub(crate) fn use_item_packet(object_id: i32) -> Vec<u8> {
    [vec![cop::USE_ITEM], use_item_body(object_id)].concat()
}

pub(crate) fn action_body(object_id: i32, action_id: u8) -> Vec<u8> {
    packet_body(&[&object_id, &(0, 0, 0), &action_id])
}

pub(crate) fn target_canceld_body(target_lost: bool) -> Vec<u8> {
    packet_body(&[&i16::from(target_lost)])
}

pub(crate) fn move_body(
    target: (i32, i32, i32),
    origin: (i32, i32, i32),
    movement_mode: i32,
) -> Vec<u8> {
    packet_body(&[&target, &origin, &movement_mode])
}

/// The server accepts only a bypass a page offered. This records `action` as
/// offered, bound to the last folk NPC if the player is within interaction
/// distance, else to no NPC.
pub(crate) fn offer_html_action(world: &World, client_id: u32, action: &str) {
    let origin = world
        .player_oid(client_id)
        .and_then(|player| {
            world
                .objects
                .get_component::<model::components::player::LastFolkNpc>(&player)
                .map(|last| last.0)
                .filter(|&npc| {
                    crate::game_loop::space::distance::within_3d(
                        world,
                        player,
                        npc,
                        game_loop::combat::target::INTERACTION_DISTANCE,
                    )
                })
        })
        .unwrap_or(0);
    if let Some(cache) = world
        .clients
        .get(&client_id)
        .and_then(|cs| cs.html_actions())
    {
        cache.borrow_mut().build(
            network::html_actions::HtmlActionScope::NpcHtml,
            origin,
            &format!("<a action=\"bypass -h {action}\">"),
        );
    }
}

/// Also records the NPC in an `npc_<objectId>_` command as the last folk NPC,
/// as the click would, and offers the command ([`offer_html_action`]).
pub(crate) fn handle_request_bypass_to_server(world: &mut World, client_id: u32, body: &[u8]) {
    if let Some(npc) = network::client_packets::social::read_bypass_command(body)
        .as_deref()
        .and_then(|command| command.strip_prefix("npc_"))
        .and_then(|rest| rest.split_once('_'))
        .and_then(|(id, _)| id.parse::<i32>().ok())
        && let Some(player) = world.player_oid(client_id)
    {
        world
            .objects
            .add_components(&player, model::components::player::LastFolkNpc(npc));
    }
    if let Some(command) = network::client_packets::social::read_bypass_command(body) {
        offer_html_action(world, client_id, &command);
    }
    crate::game_loop::client::bypass::handle_request_bypass_to_server(world, client_id, body);
}

pub(crate) fn bypass_body(command: &str) -> Vec<u8> {
    packet_body(&[&command])
}

pub(crate) fn validate_position_body(x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    packet_body(&[&(x, y, z), &heading, &0])
}

pub(crate) fn action_use_body(action_id: i32) -> Vec<u8> {
    packet_body(&[&action_id, &0, &0u8])
}

pub(crate) fn attack_request_body(object_id: i32) -> Vec<u8> {
    attack_request_body_shift(object_id, false)
}

pub(crate) fn attack_request_body_shift(object_id: i32, shift: bool) -> Vec<u8> {
    action_body(object_id, u8::from(shift))
}

pub(crate) fn shortcut_reg_body(kind: i32, combined_slot: i32, id: i32, level: i32) -> Vec<u8> {
    // Sub-level 0, then character type 1 (the player).
    packet_body(&[&kind, &combined_slot, &id, &level.to_i16(), &0i16, &1])
}

pub(crate) fn make_macro_body(
    id: i32,
    name: &str,
    descr: &str,
    commands: &[(u8, i32, u8, &str)],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(id);
    w.write_string(name);
    w.write_string(descr);
    w.write_string("ac");
    w.write_i32(0);
    w.write_u8(commands.len().to_u8());
    for (i, (kind, d1, d2, cmd)) in commands.iter().enumerate() {
        w.write_u8((i + 1).to_u8());
        w.write_u8(*kind);
        w.write_i32(*d1);
        w.write_u8(*d2);
        w.write_string(cmd);
    }
    w.into_bytes()
}

pub(crate) fn say2_body(text: &str, chat_type: i32, target: Option<&str>) -> Vec<u8> {
    packet_body(&[&text, &chat_type, &target])
}

pub(crate) fn join_party_body(name: &str, loot_rule_id: i32) -> Vec<u8> {
    packet_body(&[&name, &loot_rule_id])
}

pub(crate) fn int_body(v: i32) -> Vec<u8> {
    packet_body(&[&v])
}

pub(crate) fn name_body(name: &str) -> Vec<u8> {
    packet_body(&[&name])
}

pub(crate) fn ex_packet(sub: u16, body: &[u8]) -> Vec<u8> {
    let mut out = vec![cop::EX_PACKET, (sub & 0xff) as u8, (sub >> 8) as u8];
    out.extend_from_slice(body);
    out
}

pub(crate) fn acquire_skill_body(skill_id: i32, skill_level: i32, acquire_type: i32) -> Vec<u8> {
    packet_body(&[&skill_id, &skill_level, &acquire_type])
}

pub(crate) fn friend_answer_body(response: i32) -> Vec<u8> {
    packet_body(&[&0u8, &response])
}

pub(crate) fn buy_body(list_id: i32, lines: &[(i32, i64)]) -> Vec<u8> {
    packet_body(&[&list_id, &lines])
}

pub(crate) fn sell_body(list_id: i32, lines: &[(i32, i32, i64)]) -> Vec<u8> {
    packet_body(&[&list_id, &lines])
}

pub(crate) fn refund_body(list_id: i32, indexes: &[i32]) -> Vec<u8> {
    packet_body(&[&list_id, &indexes])
}

pub(crate) fn build_cmd_body(command: &str) -> Vec<u8> {
    packet_body(&[&command])
}

pub(crate) fn dlg_answer_body(message_id: i32, answer: i32, requester_id: i32) -> Vec<u8> {
    packet_body(&[&message_id, &answer, &requester_id])
}

pub(crate) fn send(world: &mut World, client_id: u32, opcode: u8, body: Vec<u8>) {
    on_packet(world, client_id, &[vec![opcode], body].concat());
}

pub(crate) fn send_ex(world: &mut World, client_id: u32, sub: u16, body: &[u8]) {
    on_packet(world, client_id, &ex_packet(sub, body));
}

pub(crate) fn send_ex_int(world: &mut World, client_id: u32, sub: u16, v: i32) {
    send_ex(world, client_id, sub, &int_body(v));
}

pub(crate) fn gm(world: &mut World, client_id: u32, command: &str) {
    on_packet(world, client_id, &build_admin(command));
}

pub(crate) fn bypass(world: &mut World, client_id: u32, command: &str) {
    handle_request_bypass_to_server(world, client_id, &bypass_body(command));
}

pub(crate) fn unoffered_bypass(world: &mut World, command: &str) {
    game_loop::client::bypass::handle_request_bypass_to_server(world, 1, &bypass_body(command));
}

pub(crate) fn build_admin(command_line: &str) -> Vec<u8> {
    [
        vec![cop::SEND_BYPASS_BUILD_CMD],
        build_cmd_body(command_line),
    ]
    .concat()
}

pub(crate) fn user_cmd_body(id: i32) -> Vec<u8> {
    packet_body(&[&id])
}

pub(crate) fn drop_packet_for(item_oid: i32, count: i64, x: i32, y: i32, z: i32) -> Vec<u8> {
    packet_body(&[&cop::REQUEST_DROP_ITEM, &item_oid, &count, &(x, y, z)])
}

pub(crate) fn say(world: &mut World, text: &str) {
    on_packet(
        world,
        1,
        &[vec![cop::SAY2], say2_body(text, 0, None)].concat(),
    );
}

pub(crate) fn drop_packet(oid: i32, count: i64) -> Vec<u8> {
    drop_packet_for(oid, count, 1010, 1000, -3000)
}

pub(crate) fn crest_body(data: &[u8]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(data.len().to_i32());
    w.write_bytes(data);
    w.into_bytes()
}

pub(crate) fn user_cmd(world: &mut World, client_id: u32, id: i32) {
    game_loop::client::user_commands::handle_bypass_user_cmd(world, client_id, &user_cmd_body(id));
}

pub(crate) fn buy_store_packet(lines: &[(i32, i64, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(network::client_packets::opcodes::SET_PRIVATE_STORE_LIST_BUY);
    w.write_i32(lines.len().to_i32());
    for &(item_id, count, price) in lines {
        w.write_i32(item_id);
        w.write_i16(0);
        w.write_i16(0);
        w.write_i64(count);
        w.write_i64(price);
        w.write_i32(0);
        w.write_i32(0);
        for _ in 0..8 {
            w.write_i16(0);
        }
        w.write_i32(0);
        w.write_u8(0);
        w.write_u8(0);
    }
    w.into_bytes()
}
