//! What a client sends.

use super::*;

/// `MultiSellChoose` body — list id, entry id, amount, then the tail the
/// server ignores.
pub(crate) fn multisell_choose_body(list_id: i32, entry_id: i32, amount: i64) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(list_id);
    w.write_i32(entry_id);
    w.write_i64(amount);
    w.write_i16(0);
    w.write_i32(0);
    w.write_i32(0);
    // What the window shows for an item with no attack attribute: Java's
    // `AttributeType.NONE` client id, -2. An unpaired row is never checked.
    w.write_i16(-2);
    for _ in 0..7 {
        w.write_i16(0);
    }
    // No soul crystal options, regular or special.
    w.write_u8(0);
    w.write_u8(0);
    w.into_bytes()
}

pub(crate) fn magic_skill_use_body(magic_id: i32, ctrl: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(magic_id);
    w.write_i32(if ctrl { 1 } else { 0 });
    w.write_u8(0); // shiftPressed
    w.into_bytes()
}

pub(crate) fn magic_skill_use_body_shift(magic_id: i32, ctrl: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(magic_id);
    w.write_i32(if ctrl { 1 } else { 0 });
    w.write_u8(1); // shiftPressed — Java `dontMove`
    w.into_bytes()
}

pub(crate) fn use_item_body(object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(object_id);
    w.write_i32(0); // ctrl
    w.into_bytes()
}

/// A whole `UseItem` packet — [`use_item_body`] behind its opcode, for the
/// tests that go in through `on_packet` rather than calling the handler.
pub(crate) fn use_item_packet(object_id: i32) -> Vec<u8> {
    [vec![cop::USE_ITEM], use_item_body(object_id)].concat()
}

pub(crate) fn action_body(object_id: i32, action_id: u8) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(object_id);
    w.write_i32(0); // origin_x — unused
    w.write_i32(0); // origin_y — unused
    w.write_i32(0); // origin_z — unused
    w.write_u8(action_id);
    w.into_bytes()
}

pub(crate) fn target_canceld_body(target_lost: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i16(if target_lost { 1 } else { 0 });
    w.into_bytes()
}

pub(crate) fn move_body(
    target: (i32, i32, i32),
    origin: (i32, i32, i32),
    movement_mode: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(target.0);
    w.write_i32(target.1);
    w.write_i32(target.2);
    w.write_i32(origin.0);
    w.write_i32(origin.1);
    w.write_i32(origin.2);
    w.write_i32(movement_mode);
    w.into_bytes()
}

/// A client only sends a bypass or link a page offered it
/// (`validateHtmlAction`); a test skips the page, so this records `action` as
/// offered, bound to the last folk NPC when the player stands within
/// interaction distance of it (the NPC whose page it would have been), else
/// to no NPC.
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

/// `RequestBypassToServer` as the client sends it. A client only holds an
/// `npc_<objectId>_…` button after clicking that NPC, which records it as the
/// last folk NPC (`NpcClick`); the tests skip the click, so this records it
/// for them before routing — `processScriptEvent` resolves its NPC from it —
/// and offers the command ([`offer_html_action`]).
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
    let mut w = PacketWriter::new();
    w.write_string(command);
    w.into_bytes()
}

pub(crate) fn validate_position_body(x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.write_i32(0); // vehicle id
    w.into_bytes()
}

/// `RequestActionUse` body — actionId + ctrl + shift.
pub(crate) fn action_use_body(action_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(action_id);
    w.write_i32(0); // ctrl (an int, not a byte)
    w.write_u8(0); // shift
    w.into_bytes()
}

pub(crate) fn attack_request_body(object_id: i32) -> Vec<u8> {
    attack_request_body_shift(object_id, false)
}

pub(crate) fn attack_request_body_shift(object_id: i32, shift: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(object_id);
    w.write_i32(0); // origin x
    w.write_i32(0); // origin y
    w.write_i32(0); // origin z
    w.write_u8(if shift { 1 } else { 0 }); // 0 simple / 1 shift click
    w.into_bytes()
}

pub(crate) fn shortcut_reg_body(kind: i32, combined_slot: i32, id: i32, level: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(kind);
    w.write_i32(combined_slot);
    w.write_i32(id);
    w.write_i16(level as i16);
    w.write_i16(0); // sub-level
    w.write_i32(1); // character type: player
    w.into_bytes()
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
    w.write_i32(0); // icon
    w.write_u8(commands.len() as u8);
    for (i, (kind, d1, d2, cmd)) in commands.iter().enumerate() {
        w.write_u8((i + 1) as u8);
        w.write_u8(*kind);
        w.write_i32(*d1);
        w.write_u8(*d2);
        w.write_string(cmd);
    }
    w.into_bytes()
}

pub(crate) fn say2_body(text: &str, chat_type: i32, target: Option<&str>) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(text);
    w.write_i32(chat_type);
    if let Some(t) = target {
        w.write_string(t);
    }
    w.into_bytes()
}

pub(crate) fn join_party_body(name: &str, loot_rule_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.write_i32(loot_rule_id);
    w.into_bytes()
}

pub(crate) fn int_body(v: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(v);
    w.into_bytes()
}

pub(crate) fn name_body(name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(name);
    w.into_bytes()
}

pub(crate) fn ex_packet(sub: u16, body: &[u8]) -> Vec<u8> {
    let mut out = vec![cop::EX_PACKET, (sub & 0xff) as u8, (sub >> 8) as u8];
    out.extend_from_slice(body);
    out
}

pub(crate) fn acquire_skill_body(skill_id: i32, skill_level: i32, acquire_type: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.write_i32(acquire_type);
    w.into_bytes()
}

pub(crate) fn friend_answer_body(response: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0);
    w.write_i32(response);
    w.into_bytes()
}

pub(crate) fn buy_body(list_id: i32, lines: &[(i32, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(list_id);
    w.write_i32(lines.len() as i32);
    for &(item_id, count) in lines {
        w.write_i32(item_id);
        w.write_i64(count);
    }
    w.into_bytes()
}

pub(crate) fn sell_body(list_id: i32, lines: &[(i32, i32, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(list_id);
    w.write_i32(lines.len() as i32);
    for &(object_id, item_id, count) in lines {
        w.write_i32(object_id);
        w.write_i32(item_id);
        w.write_i64(count);
    }
    w.into_bytes()
}

/// `RequestRefundItem` ex-packet body (after the sub-opcode).
pub(crate) fn refund_body(list_id: i32, indexes: &[i32]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(list_id);
    w.write_i32(indexes.len() as i32);
    for &idx in indexes {
        w.write_i32(idx);
    }
    w.into_bytes()
}

/// `SendBypassBuildCmd` (0x74) body — the raw `//command` text (no `admin_`).
pub(crate) fn build_cmd_body(command: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(command);
    w.into_bytes()
}

pub(crate) fn dlg_answer_body(message_id: i32, answer: i32, requester_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(message_id);
    w.write_i32(answer);
    w.write_i32(requester_id);
    w.into_bytes()
}

/// Build a `//command` (SendBypassBuildCmd) packet from a full command line.
/// A packet as the client sends it.
pub(crate) fn send(world: &mut World, client_id: u32, opcode: u8, body: Vec<u8>) {
    on_packet(world, client_id, [vec![opcode], body].concat());
}

/// The same behind `EX_PACKET`.
pub(crate) fn send_ex(world: &mut World, client_id: u32, sub: u16, body: &[u8]) {
    on_packet(world, client_id, ex_packet(sub, body));
}

/// `//command`, as a GM types it; without the slashes.
pub(crate) fn gm(world: &mut World, client_id: u32, command: &str) {
    send(
        world,
        client_id,
        cop::SEND_BYPASS_BUILD_CMD,
        build_cmd_body(command),
    );
}

/// A click on a page's button. See [`handle_request_bypass_to_server`].
pub(crate) fn bypass(world: &mut World, client_id: u32, command: &str) {
    handle_request_bypass_to_server(world, client_id, &bypass_body(command));
}

pub(crate) fn build_admin(command_line: &str) -> Vec<u8> {
    [
        vec![cop::SEND_BYPASS_BUILD_CMD],
        build_cmd_body(command_line),
    ]
    .concat()
}

pub(crate) fn user_cmd_body(id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(id);
    w.into_bytes()
}

/// `RequestDropItem` body.
pub(crate) fn drop_packet_for(item_oid: i32, count: i64, x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_DROP_ITEM);
    w.write_i32(item_oid);
    w.write_i64(count);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

pub(crate) fn say(world: &mut World, text: &str) {
    on_packet(
        world,
        1,
        [vec![cop::SAY2], say2_body(text, 0, None)].concat(),
    );
}

pub(crate) fn drop_packet(oid: i32, count: i64) -> Vec<u8> {
    let mut p = vec![network::client_packets::opcodes::REQUEST_DROP_ITEM];
    p.extend_from_slice(&oid.to_le_bytes());
    p.extend_from_slice(&count.to_le_bytes());
    for v in [1010i32, 1000, -3000] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    p
}

/// The body all three crest-setting requests share: length, then bitmap.
pub(crate) fn crest_body(data: &[u8]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(data.len() as i32);
    w.write_bytes(data);
    w.into_bytes()
}

/// A `/command` of a player, by its number.
pub(crate) fn user_cmd(world: &mut World, client_id: u32, id: i32) {
    game_loop::client::user_commands::handle_bypass_user_cmd(world, client_id, &user_cmd_body(id));
}
