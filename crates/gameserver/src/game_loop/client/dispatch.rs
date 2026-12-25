//! Opcode dispatch: route an inbound client packet (or `0xD0` ex-packet) to
//! its handler — the Rust face of Java's one-class-per-packet
//! `network/clientpackets` registry. Handlers small enough not to warrant a
//! module of their own live inline here.

use super::lobby;
use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::party;
use crate::game_loop::session::ClientSession;
use crate::game_loop::social::friends;
use crate::game_loop::world::World;
use network::client_packets::{self as cp, ex_opcodes as exop, opcodes as cop};
use network::server_packets;
use tracing::trace;

use super::bypass::handle_request_bypass_to_server;
use super::flood;
use super::probes::Probe;
use crate::game_loop::combat::death::{handle_appearing, handle_request_restart_point};
use crate::game_loop::combat::{duel, handle_attack_request};
use crate::game_loop::social::chat::{block_list, handle_say2};

use crate::game_loop::items::{
    augment, enchant, ground_items, handle_request_item_list, handle_request_save_inventory_order,
    handle_request_un_equip_item, handle_use_item, item_auction,
};

use crate::game_loop::net::{handle_logout, handle_request_restart};

use super::shortcuts::{
    handle_request_delete_macro, handle_request_make_macro, handle_request_short_cut_del,
    handle_request_short_cut_reg,
};
use crate::game_loop::combat::target::{handle_action, handle_request_target_canceld};
use crate::game_loop::skills::ability;
use crate::game_loop::skills::acquire::handle_request_acquire_skill;
use crate::game_loop::skills::cast::handle_request_magic_skill_use;
use crate::game_loop::skills::handle_request_dispel;
use crate::game_loop::space::position::{
    handle_ex_send_selected_quest_zone_id, handle_move_to_location, handle_request_stop_move,
    handle_validate_position,
};

/// Dispatch one decrypted client packet body (opcode + payload) on the game
/// thread, gated by the client's session state (Java's per-`ConnectionState`
/// validity).
pub(crate) fn on_packet(world: &mut World, client_id: u32, data: Vec<u8>) {
    dispatch_packet(world, client_id, data);
    // Java drops a request the moment an item it holds leaves the bag; the
    // bag notes the ids and the requests go once the packet is handled.
    if let Some(player) = world.player_oid(client_id) {
        crate::game_loop::items::item_lock::drop_requests_of_removed(world, player);
    }
}

fn dispatch_packet(world: &mut World, client_id: u32, data: Vec<u8>) {
    let Some(&opcode) = data.first() else { return };
    let body = &data[1..];
    trace!(
        "client {client_id} → opcode 0x{opcode:02x} ({} B)",
        data.len()
    );
    // `ClientPackets.newPacket`'s `Config.DEBUG_CLIENT_PACKETS` trace — the
    // opcode stands in for Java's packet class name, see `log_client_packet`.
    log_client_packet(world, opcode as u16, false);
    // The GM Debug panel's packet toggle (Java `Config.DEBUG_CLIENT_PACKETS`,
    // flipped at runtime by `//debug packets on|off`).
    if world.debug_packets {
        tracing::info!(
            "[packet-debug] client {client_id} → opcode 0x{opcode:02x} ({} B)",
            data.len()
        );
    }
    // `GamePacketHandler`: a packet outside its `ConnectionState` set is
    // dropped before anything else runs. Every opcode but the handshake,
    // lobby, `EnterWorld` and the ex-packet envelope is `IN_GAME`-only; the
    // others keep their own state checks in their handlers.
    if !opcode_is_pre_game(opcode) && !is_in_game(world, client_id) {
        return;
    }
    // Java calls the flood protector from inside each of 41 packet handlers;
    // this port has one dispatch site, so the check is table-driven here
    // (`flood::action_for_opcode`). Extended (`0xD0`) packets are charged in
    // `on_ex_packet`, once their sub-opcode is known.
    // The two recipe packets test `IS_CRAFTING_ENABLED` before
    // `canManufacture`, so with crafting off every request gets the
    // "disabled" text and none charges the slot.
    if let Some(action) = flood::action_for_opcode(opcode)
        && (action != data::config::flood_protector::FloodAction::Manufacture
            || world.cfg.character.crafting_enabled)
        && !flood::gate(world, client_id, action)
    {
        flood::refuse_opcode(world, client_id, opcode);
        return;
    }
    match opcode {
        cop::AUTH_LOGIN
        | cop::NEW_CHARACTER
        | cop::CHARACTER_CREATE
        | cop::CHARACTER_DELETE
        | cop::CHARACTER_RESTORE
        | cop::CHARACTER_SELECT
        | cop::ENTER_WORLD
        | cop::NET_PING
        | cop::LOGOUT
        | cop::REQUEST_RESTART => dispatch_session_packet(world, client_id, opcode, body),
        cop::REQUEST_GET_ON_VEHICLE
        | cop::REQUEST_GET_OFF_VEHICLE
        | cop::REQUEST_MOVE_TO_LOCATION_IN_VEHICLE
        | cop::MOVE_TO_LOCATION
        | cop::VALIDATE_POSITION
        | cop::CANNOT_MOVE_ANYMORE
        | cop::OBSERVER_RETURN
        | cop::START_ROTATING
        | cop::FINISH_ROTATING
        | cop::CANNOT_MOVE_ANYMORE_IN_VEHICLE => {
            dispatch_movement_packet(world, client_id, opcode, body)
        }
        cop::ACTION
        | cop::ATTACK
        | cop::ATTACK_REQUEST
        | cop::APPEARING
        | cop::REQUEST_RESTART_POINT
        | cop::REQUEST_TARGET_CANCELD => dispatch_combat_packet(world, client_id, opcode, body),
        cop::REQUEST_SKILL_COOL_TIME
        | cop::REQUEST_SKILL_LIST
        | cop::REQUEST_MAGIC_SKILL_USE
        | cop::REQUEST_ACQUIRE_SKILL
        | cop::REQUEST_ACQUIRE_SKILL_INFO
        | cop::REQUEST_MAGIC_SKILL_LIST => dispatch_skill_packet(world, client_id, opcode, body),
        cop::REQUEST_ITEM_LIST
        | cop::USE_ITEM
        | cop::REQUEST_UN_EQUIP_ITEM
        | cop::REQUEST_DESTROY_ITEM
        | cop::REQUEST_CRYSTALLIZE_ITEM
        | cop::REQUEST_DROP_ITEM
        | cop::REQUEST_ENCHANT_ITEM => dispatch_item_packet(world, client_id, opcode, body),
        cop::REQUEST_SHORT_CUT_REG
        | cop::REQUEST_SHORT_CUT_DEL
        | cop::REQUEST_MAKE_MACRO
        | cop::REQUEST_DELETE_MACRO
        | cop::REQUEST_ACTION_USE
        | cop::REQUEST_SHOW_MINI_MAP
        | cop::REQUEST_HENNA_ITEM_LIST
        | cop::REQUEST_HENNA_REMOVE_LIST
        | cop::REQUEST_HENNA_ITEM_INFO
        | cop::REQUEST_HENNA_ITEM_REMOVE_INFO
        | cop::REQUEST_HENNA_EQUIP
        | cop::REQUEST_HENNA_REMOVE => dispatch_character_packet(world, client_id, opcode, body),
        cop::REQUEST_CHANGE_PET_NAME
        | cop::REQUEST_GIVE_ITEM_TO_PET
        | cop::REQUEST_GET_ITEM_FROM_PET
        | cop::REQUEST_PET_USE_ITEM
        | cop::REQUEST_PET_GET_ITEM => dispatch_servitor_packet(world, client_id, opcode, body),
        cop::REQUEST_BLOCK
        | cop::SAY2
        | cop::REQUEST_PETITION
        | cop::REQUEST_PETITION_CANCEL
        | cop::REQUEST_PETITION_FEEDBACK
        | cop::REQUEST_JOIN_PARTY
        | cop::REQUEST_ANSWER_JOIN_PARTY
        | cop::REQUEST_WITH_DRAWAL_PARTY
        | cop::REQUEST_OUST_PARTY_MEMBER
        | cop::REQUEST_PARTY_MATCH_CONFIG
        | cop::REQUEST_PARTY_MATCH_LIST
        | cop::REQUEST_PARTY_MATCH_DETAIL
        | cop::REQUEST_FRIEND_INVITE
        | cop::REQUEST_ANSWER_FRIEND_INVITE
        | cop::REQUEST_FRIEND_LIST
        | cop::REQUEST_FRIEND_DEL
        | cop::REQUEST_SEND_FRIEND_MSG => dispatch_social_packet(world, client_id, opcode, body),
        cop::REQUEST_SIEGE_ATTACKER_LIST
        | cop::REQUEST_SIEGE_DEFENDER_LIST
        | cop::REQUEST_JOIN_SIEGE
        | cop::REQUEST_CONFIRM_SIEGE_WAITING_LIST
        | cop::REQUEST_SET_CASTLE_SIEGE_TIME
        | cop::REQUEST_PLEDGE_INFO
        | cop::REQUEST_JOIN_PLEDGE
        | cop::REQUEST_ANSWER_JOIN_PLEDGE
        | cop::REQUEST_WITHDRAWAL_PLEDGE
        | cop::REQUEST_OUST_PLEDGE_MEMBER
        | cop::REQUEST_PLEDGE_POWER
        | cop::REQUEST_START_PLEDGE_WAR
        | cop::REQUEST_STOP_PLEDGE_WAR
        | cop::REQUEST_SURRENDER_PLEDGE_WAR
        | cop::REQUEST_PLEDGE_MEMBER_LIST
        | cop::REQUEST_GIVE_NICK_NAME
        | cop::REQUEST_ALLY_INFO
        | cop::REQUEST_SET_PLEDGE_CREST
        | cop::REQUEST_PLEDGE_CREST
        | cop::REQUEST_SET_ALLY_CREST
        | cop::REQUEST_ALLY_CREST
        | cop::REQUEST_JOIN_ALLY
        | cop::REQUEST_ANSWER_JOIN_ALLY
        | cop::ALLY_LEAVE
        | cop::ALLY_DISMISS
        | cop::REQUEST_DISMISS_ALLY => dispatch_clan_siege_packet(world, client_id, opcode, body),
        cop::REQUEST_PACKAGE_SENDABLE_ITEM_LIST
        | cop::REQUEST_PACKAGE_SEND
        | cop::SEND_WARE_HOUSE_DEPOSIT_LIST
        | cop::SEND_WARE_HOUSE_WITH_DRAW_LIST
        | cop::REQUEST_BUY_ITEM
        | cop::REQUEST_SELL_ITEM
        | cop::MULTI_SELL_CHOOSE
        | cop::REQUEST_PRIVATE_STORE_MANAGE_SELL
        | cop::SET_PRIVATE_STORE_LIST_SELL
        | cop::REQUEST_PRIVATE_STORE_QUIT_SELL
        | cop::REQUEST_PRIVATE_STORE_BUY
        | cop::REQUEST_PRIVATE_STORE_MANAGE_BUY
        | cop::SET_PRIVATE_STORE_LIST_BUY
        | cop::REQUEST_PRIVATE_STORE_QUIT_BUY
        | cop::REQUEST_PRIVATE_STORE_SELL
        | cop::SET_PRIVATE_STORE_MSG_SELL
        | cop::SET_PRIVATE_STORE_MSG_BUY
        | cop::TRADE_REQUEST
        | cop::ANSWER_TRADE_REQUEST
        | cop::ADD_TRADE_ITEM
        | cop::TRADE_DONE
        | cop::REQUEST_PREVIEW_ITEM
        | cop::REQUEST_RECIPE_SHOP_MANAGE_PREV
        | cop::REQUEST_RECIPE_BOOK_OPEN
        | cop::REQUEST_RECIPE_BOOK_DESTROY
        | cop::REQUEST_RECIPE_ITEM_MAKE_INFO
        | cop::REQUEST_RECIPE_ITEM_MAKE_SELF
        | cop::REQUEST_RECIPE_SHOP_MANAGE_LIST
        | cop::REQUEST_RECIPE_SHOP_MESSAGE_SET
        | cop::REQUEST_RECIPE_SHOP_LIST_SET
        | cop::REQUEST_RECIPE_SHOP_MANAGE_QUIT
        | cop::REQUEST_RECIPE_SHOP_MAKE_INFO
        | cop::REQUEST_RECIPE_SHOP_MAKE_ITEM => {
            dispatch_commerce_packet(world, client_id, opcode, body)
        }
        cop::REQUEST_BYPASS_TO_SERVER
        | cop::REQUEST_SHOW_BOARD
        | cop::REQUEST_BBS_WRITE
        | cop::BYPASS_USER_CMD
        | cop::DLG_ANSWER
        | cop::REQUEST_QUEST_LIST
        | cop::REQUEST_QUEST_ABORT
        | cop::REQUEST_TUTORIAL_LINK_HTML
        | cop::REQUEST_TUTORIAL_PASS_CMD_TO_SERVER
        | cop::REQUEST_TUTORIAL_QUESTION_MARK
        | cop::REQUEST_LINK_HTML => dispatch_npc_packet(world, client_id, opcode, body),
        cop::SEND_BYPASS_BUILD_CMD
        | cop::REQUEST_GM_LIST
        | cop::SNOOP_QUIT
        | cop::REQUEST_GM_COMMAND => dispatch_admin_packet(world, client_id, opcode, body),
        // `RequestSiegeInfo` is an **empty handler** in this Java build (both
        // `readImpl` and `runImpl` are no-ops) — the `SiegeInfo` window is
        // pushed by the castle Siege Manager's bypass instead. Accepted and
        // dropped, exactly as Java does.
        cop::REQUEST_SIEGE_INFO => {}
        // `RequestPledgeExtendedInfo` reads a name and does nothing.
        cop::REQUEST_PLEDGE_EXTENDED_INFO => {}
        // F122: the three pledge-war replies. Java answers whatever
        // transaction request is pending (a trade, a party invite) as if it
        // were a war proposal, so a member answering an enemy's trade request
        // with "stop" ended the war. Salvation never sends a war proposal
        // (`RequestStartPledgeWar` declares outright), so there is no request
        // these can answer.
        cop::REQUEST_REPLY_START_PLEDGE_WAR
        | cop::REQUEST_REPLY_STOP_PLEDGE_WAR
        | cop::REQUEST_REPLY_SURRENDER_PLEDGE_WAR => {}
        // RequestBuySeed (IN_GAME): a player buys seeds at a Manor Manager.
        // Gated on `AllowManor` (off on this dist) like the rest of the system.
        cop::REQUEST_BUY_SEED if world.cfg.general.allow_manor => {
            crate::game_loop::manor::handle_request_buy_seed(world, client_id, body)
        }
        cop::REQUEST_TUTORIAL_CLIENT_EVENT => {}
        cop::EX_PACKET => on_ex_packet(world, client_id, body),
        // No arm claims it. Every opcode this chronicle defines has one, so
        // this is a client sending something else — bounded and warned rather
        // than logged per packet at `error!`, see `probes`.
        _ => report_probe(world, client_id, Probe::Opcode(opcode, body)),
    }
}

/// The character lobby, entering the world, secondary password, client settings
/// and leaving.
fn dispatch_session_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::AUTH_LOGIN => lobby::handle_auth_login(world, client_id, body),
        cop::NEW_CHARACTER => lobby::handle_new_character(world, client_id),
        cop::CHARACTER_CREATE => lobby::handle_character_create(world, client_id, body),
        cop::CHARACTER_DELETE => lobby::handle_character_delete(world, client_id, body),
        cop::CHARACTER_RESTORE => lobby::handle_character_restore(world, client_id, body),
        cop::CHARACTER_SELECT => lobby::handle_character_select(world, client_id, body),
        cop::ENTER_WORLD => {
            crate::game_loop::net::send_client_tracert(world, client_id, body);
            lobby::handle_enter_world(world, client_id)
        }
        // `RequestNetPing` (base 0xB1): answer `NetPing` with the game time.
        cop::NET_PING => {
            if world.player_oid(client_id).is_some() {
                let game_time = data::model::game_time::game_time_minutes_at(world.now_millis());
                crate::game_loop::helpers::send_to_client(
                    world,
                    client_id,
                    server_packets::net_ping(game_time),
                );
            }
        }
        cop::LOGOUT => handle_logout(world, client_id),
        cop::REQUEST_RESTART => handle_request_restart(world, client_id),
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_session_packet`"),
    }
}

/// Moving, rotating, vehicles, Sayune jumps and observation.
fn dispatch_movement_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        // Boats (G24.5): board / step off a ferry — boatId + (x, y, z).
        cop::REQUEST_GET_ON_VEHICLE => {
            crate::game_loop::space::boats::handle_get_on_off_vehicle(world, client_id, body, true)
        }
        cop::REQUEST_GET_OFF_VEHICLE => {
            crate::game_loop::space::boats::handle_get_on_off_vehicle(world, client_id, body, false)
        }
        // Boats: walk around on deck — boatId + target (x,y,z) + origin (x,y,z).
        cop::REQUEST_MOVE_TO_LOCATION_IN_VEHICLE => {
            crate::game_loop::space::boats::handle_move_in_vehicle(world, client_id, body)
        }
        cop::MOVE_TO_LOCATION => handle_move_to_location(world, client_id, body),
        cop::VALIDATE_POSITION => handle_validate_position(world, client_id, body),
        cop::CANNOT_MOVE_ANYMORE => {
            crate::game_loop::space::position::handle_cannot_move_anymore(world, client_id, body)
        }
        // ObserverReturn (IN_GAME): leave the Broadcasting Tower's spectator
        // mode. The Olympiad's viewer answers `RequestOlympiadObserverEnd`
        // instead, and each handler ignores the other's state.
        cop::OBSERVER_RETURN => {
            if let Some(player) = world.player_oid(client_id) {
                crate::game_loop::space::observation::handle_observer_return(
                    world, client_id, player,
                );
            }
        }
        cop::START_ROTATING => {
            crate::game_loop::space::position::handle_start_rotating(world, client_id, body)
        }
        cop::FINISH_ROTATING => {
            crate::game_loop::space::position::handle_finish_rotating(world, client_id, body)
        }
        cop::CANNOT_MOVE_ANYMORE_IN_VEHICLE => {
            crate::game_loop::space::position::handle_cannot_move_anymore_in_vehicle(
                world, client_id, body,
            )
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_movement_packet`"),
    }
}

/// Targeting, attacking, dying and restarting, and duels.
fn dispatch_combat_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::ACTION => handle_action(world, client_id, body),
        cop::ATTACK | cop::ATTACK_REQUEST => handle_attack_request(world, client_id, body),
        cop::APPEARING => handle_appearing(world, client_id),
        cop::REQUEST_RESTART_POINT => handle_request_restart_point(world, client_id, body),
        cop::REQUEST_TARGET_CANCELD => handle_request_target_canceld(world, client_id, body),
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_combat_packet`"),
    }
}

/// Skill use, lists, learning, enchanting and abilities.
fn dispatch_skill_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        // RequestSkillCoolTime (IN_GAME): resend the reuse timers.
        cop::REQUEST_SKILL_COOL_TIME => {
            if let Some(cs @ ClientSession::InGame(session)) = world.clients.get(&client_id)
                && let Some(reuses) = world
                    .objects
                    .get_component::<data::model::components::skills::Reuses>(
                        &session.player_object_id(),
                    )
            {
                cs.send(server_packets::skill_cool_time(
                    reuses,
                    world.tick,
                    &world.data.skill_data,
                ));
            }
        }
        // RequestSkillList (IN_GAME): empty body, just `player.sendSkillList()`.
        cop::REQUEST_SKILL_LIST => {
            if let Some(ClientSession::InGame(session)) = world.clients.get(&client_id) {
                refresh_skill_list(world, session.player_object_id());
            }
        }
        cop::REQUEST_MAGIC_SKILL_USE => handle_request_magic_skill_use(world, client_id, body),
        cop::REQUEST_ACQUIRE_SKILL => handle_request_acquire_skill(world, client_id, body),
        cop::REQUEST_ACQUIRE_SKILL_INFO => {
            let mut r = commons::network::PacketReader::new(body);
            if let (Some(id), Some(level), Some(kind)) = (r.read_i32(), r.read_i32(), r.read_i32())
            {
                crate::game_loop::skills::acquire::handle_request_acquire_skill_info(
                    world, client_id, id, level, kind,
                );
            }
        }
        cop::REQUEST_MAGIC_SKILL_LIST => {
            crate::game_loop::skills::handle_request_magic_skill_list(world, client_id, body)
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_skill_packet`"),
    }
}

/// The inventory: using, dropping, destroying, enchanting, augmenting and the
/// other item-upgrade windows.
fn dispatch_item_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::REQUEST_ITEM_LIST => handle_request_item_list(world, client_id),
        cop::USE_ITEM => handle_use_item(world, client_id, body),
        cop::REQUEST_UN_EQUIP_ITEM => handle_request_un_equip_item(world, client_id, body),
        cop::REQUEST_DESTROY_ITEM => {
            crate::game_loop::items::handle_request_destroy_item(world, client_id, body)
        }
        cop::REQUEST_CRYSTALLIZE_ITEM => {
            crate::game_loop::items::crystallize::handle_request_crystallize_item(
                world, client_id, body,
            )
        }
        cop::REQUEST_DROP_ITEM => ground_items::handle_request_drop_item(world, client_id, body),
        cop::REQUEST_ENCHANT_ITEM => enchant::handle_enchant(world, client_id, body),
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_item_packet`"),
    }
}

/// The character itself: shortcuts and macros, henna, beauty shop, bookmarks,
/// nickname and the other personal windows.
fn dispatch_character_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::REQUEST_SHORT_CUT_REG => handle_request_short_cut_reg(world, client_id, body),
        cop::REQUEST_SHORT_CUT_DEL => handle_request_short_cut_del(world, client_id, body),
        cop::REQUEST_MAKE_MACRO => handle_request_make_macro(world, client_id, body),
        cop::REQUEST_DELETE_MACRO => handle_request_delete_macro(world, client_id, body),
        // RequestActionUse (IN_GAME): the action bar's non-skill buttons,
        // dispatched through `ActionData.xml`'s handler table
        // (`player_actions`) exactly as Java's `PlayerActionHandler` map is.
        cop::REQUEST_ACTION_USE => {
            super::actions::handle_request_action_use(world, client_id, body)
        }
        // RequestShowMiniMap (IN_GAME): empty body; open the world map.
        cop::REQUEST_SHOW_MINI_MAP => {
            if let Some(cs @ ClientSession::InGame(_)) = world.clients.get(&client_id) {
                cs.send(server_packets::show_mini_map(0));
            }
        }
        // Henna / dye symbols (G16).
        cop::REQUEST_HENNA_ITEM_LIST => {
            crate::game_loop::character::henna::handle_item_list(world, client_id)
        }
        cop::REQUEST_HENNA_REMOVE_LIST => {
            crate::game_loop::character::henna::handle_remove_list(world, client_id)
        }
        cop::REQUEST_HENNA_ITEM_INFO => {
            if let Some(id) = cp::combat::read_symbol_id(body) {
                crate::game_loop::character::henna::handle_item_info(world, client_id, id);
            }
        }
        cop::REQUEST_HENNA_ITEM_REMOVE_INFO => {
            if let Some(id) = cp::combat::read_symbol_id(body) {
                crate::game_loop::character::henna::handle_item_remove_info(world, client_id, id);
            }
        }
        cop::REQUEST_HENNA_EQUIP => {
            if let Some(id) = cp::combat::read_symbol_id(body) {
                crate::game_loop::character::henna::handle_equip(world, client_id, id);
            }
        }
        cop::REQUEST_HENNA_REMOVE => {
            if let Some(id) = cp::combat::read_symbol_id(body) {
                crate::game_loop::character::henna::handle_remove(world, client_id, id);
            }
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_character_packet`"),
    }
}

/// Pets and summons.
fn dispatch_servitor_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::REQUEST_CHANGE_PET_NAME => {
            crate::game_loop::servitor::pet_name::handle_request_change_pet_name(
                world, client_id, body,
            )
        }
        cop::REQUEST_GIVE_ITEM_TO_PET => {
            crate::game_loop::servitor::handle_give_item_to_pet(world, client_id, body)
        }
        cop::REQUEST_GET_ITEM_FROM_PET => {
            crate::game_loop::servitor::handle_get_item_from_pet(world, client_id, body)
        }
        cop::REQUEST_PET_USE_ITEM => {
            crate::game_loop::servitor::handle_pet_use_item(world, client_id, body)
        }
        cop::REQUEST_PET_GET_ITEM => {
            crate::game_loop::servitor::handle_request_pet_get_item(world, client_id, body)
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_servitor_packet`"),
    }
}

/// Chat, block list, friends, contacts, party and party rooms, command
/// channels, mentoring, mail and petitions.
fn dispatch_social_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::REQUEST_BLOCK => block_list::handle_request_block(world, client_id, body),
        cop::SAY2 => handle_say2(world, client_id, body),
        cop::REQUEST_PETITION => {
            crate::game_loop::moderation::petition::on_request_petition(world, client_id, body)
        }
        cop::REQUEST_PETITION_CANCEL => {
            crate::game_loop::moderation::petition::on_request_petition_cancel(world, client_id)
        }
        cop::REQUEST_PETITION_FEEDBACK => {
            crate::game_loop::moderation::petition::on_request_petition_feedback(
                world, client_id, body,
            )
        }
        cop::REQUEST_JOIN_PARTY => party::handle_request_join_party(world, client_id, body),
        cop::REQUEST_ANSWER_JOIN_PARTY => {
            party::handle_request_answer_join_party(world, client_id, body)
        }
        cop::REQUEST_WITH_DRAWAL_PARTY => party::handle_request_withdrawal_party(world, client_id),
        cop::REQUEST_OUST_PARTY_MEMBER => {
            party::handle_request_oust_party_member(world, client_id, body)
        }
        cop::REQUEST_PARTY_MATCH_CONFIG => {
            crate::game_loop::party::rooms::handle_request_party_match_config(
                world, client_id, body,
            )
        }
        cop::REQUEST_PARTY_MATCH_LIST => {
            crate::game_loop::party::rooms::handle_request_party_match_list(world, client_id, body)
        }
        cop::REQUEST_PARTY_MATCH_DETAIL => {
            crate::game_loop::party::rooms::handle_request_party_match_detail(
                world, client_id, body,
            )
        }
        cop::REQUEST_FRIEND_INVITE => friends::handle_request_friend_invite(world, client_id, body),
        cop::REQUEST_ANSWER_FRIEND_INVITE => {
            friends::handle_request_answer_friend_invite(world, client_id, body)
        }
        cop::REQUEST_FRIEND_LIST => friends::handle_request_friend_list(world, client_id),
        cop::REQUEST_FRIEND_DEL => friends::handle_request_friend_del(world, client_id, body),
        cop::REQUEST_SEND_FRIEND_MSG => {
            friends::handle_request_send_friend_msg(world, client_id, body)
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_social_packet`"),
    }
}

/// Clans, alliances, crests, recruitment, clan halls, sieges and fortresses.
fn dispatch_clan_siege_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        // RequestSiegeAttackerList / RequestSiegeDefenderList (G24): view a
        // castle's registered attackers / owner + defenders.
        cop::REQUEST_SIEGE_ATTACKER_LIST => {
            crate::game_loop::siege::handle_request_siege_attacker_list(world, client_id, body)
        }
        cop::REQUEST_SIEGE_DEFENDER_LIST => {
            crate::game_loop::siege::handle_request_siege_defender_list(world, client_id, body)
        }
        // RequestJoinSiege (G24): a clan leader registers/cancels for a siege.
        cop::REQUEST_JOIN_SIEGE => {
            crate::game_loop::siege::handle_request_join_siege(world, client_id, body)
        }
        // RequestConfirmSiegeWaitingList (G24): the owner approves/rejects a
        // pending defender clan.
        cop::REQUEST_CONFIRM_SIEGE_WAITING_LIST => {
            crate::game_loop::siege::handle_request_confirm_siege_waiting_list(
                world, client_id, body,
            )
        }
        // RequestSetCastleSiegeTime (G24): the owner picks the siege hour.
        cop::REQUEST_SET_CASTLE_SIEGE_TIME => {
            crate::game_loop::siege::handle_request_set_castle_siege_time(world, client_id, body)
        }
        cop::REQUEST_PLEDGE_INFO => {
            crate::game_loop::clans::handle_request_pledge_info(world, client_id, body)
        }
        cop::REQUEST_JOIN_PLEDGE => {
            crate::game_loop::clans::handle_request_join_pledge(world, client_id, body)
        }
        cop::REQUEST_ANSWER_JOIN_PLEDGE => {
            crate::game_loop::clans::handle_request_answer_join_pledge(world, client_id, body)
        }
        cop::REQUEST_WITHDRAWAL_PLEDGE => {
            crate::game_loop::clans::handle_request_withdrawal_pledge(world, client_id)
        }
        cop::REQUEST_OUST_PLEDGE_MEMBER => {
            crate::game_loop::clans::handle_request_oust_pledge_member(world, client_id, body)
        }
        cop::REQUEST_PLEDGE_POWER => {
            crate::game_loop::clans::handle_request_pledge_power(world, client_id, body)
        }
        cop::REQUEST_START_PLEDGE_WAR => {
            crate::game_loop::clans::handle_request_start_pledge_war(world, client_id, body)
        }
        cop::REQUEST_STOP_PLEDGE_WAR => {
            crate::game_loop::clans::handle_request_stop_pledge_war(world, client_id, body)
        }
        cop::REQUEST_SURRENDER_PLEDGE_WAR => {
            crate::game_loop::clans::handle_request_surrender_pledge_war(world, client_id, body)
        }
        cop::REQUEST_PLEDGE_MEMBER_LIST => {
            crate::game_loop::clans::handle_request_pledge_member_list(world, client_id)
        }
        cop::REQUEST_GIVE_NICK_NAME => {
            crate::game_loop::clans::handle_request_give_nick_name(world, client_id, body)
        }
        cop::REQUEST_ALLY_INFO => {
            crate::game_loop::clans::handle_request_ally_info(world, client_id)
        }
        cop::REQUEST_SET_PLEDGE_CREST => {
            crate::game_loop::clans::handle_request_set_pledge_crest(world, client_id, body)
        }
        cop::REQUEST_PLEDGE_CREST => {
            crate::game_loop::clans::handle_request_pledge_crest(world, client_id, body)
        }
        cop::REQUEST_SET_ALLY_CREST => {
            crate::game_loop::clans::handle_request_set_ally_crest(world, client_id, body)
        }
        cop::REQUEST_ALLY_CREST => {
            crate::game_loop::clans::handle_request_ally_crest(world, client_id, body)
        }
        cop::REQUEST_JOIN_ALLY => {
            crate::game_loop::clans::handle_request_join_ally(world, client_id, body)
        }
        cop::REQUEST_ANSWER_JOIN_ALLY => {
            crate::game_loop::clans::handle_request_answer_join_ally(world, client_id, body)
        }
        cop::ALLY_LEAVE => crate::game_loop::clans::handle_ally_leave(world, client_id),
        cop::ALLY_DISMISS => crate::game_loop::clans::handle_ally_dismiss(world, client_id, body),
        cop::REQUEST_DISMISS_ALLY => {
            crate::game_loop::clans::handle_request_dismiss_ally(world, client_id)
        }
        _ => {
            unreachable!("`dispatch_packet` routed another opcode to `dispatch_clan_siege_packet`")
        }
    }
}

/// Shops, warehouses and freight, private stores, trade, crafting, multisell,
/// commission, item auctions and the manor.
fn dispatch_commerce_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::REQUEST_PACKAGE_SENDABLE_ITEM_LIST => {
            crate::game_loop::commerce::warehouse::handle_package_sendable_list(
                world, client_id, body,
            )
        }
        cop::REQUEST_PACKAGE_SEND => {
            crate::game_loop::commerce::warehouse::handle_package_send(world, client_id, body)
        }
        cop::SEND_WARE_HOUSE_DEPOSIT_LIST => {
            crate::game_loop::commerce::warehouse::handle_deposit(world, client_id, body)
        }
        cop::SEND_WARE_HOUSE_WITH_DRAW_LIST => {
            crate::game_loop::commerce::warehouse::handle_withdraw(world, client_id, body)
        }
        cop::REQUEST_BUY_ITEM => {
            crate::game_loop::commerce::shop::handle_request_buy_item(world, client_id, body)
        }
        cop::REQUEST_SELL_ITEM => {
            crate::game_loop::commerce::shop::handle_request_sell_item(world, client_id, body)
        }
        cop::MULTI_SELL_CHOOSE => {
            crate::game_loop::commerce::multisell::handle_multi_sell_choose(world, client_id, body)
        }
        cop::REQUEST_PRIVATE_STORE_MANAGE_SELL => {
            crate::game_loop::commerce::private_store::handle_manage_sell(world, client_id)
        }
        cop::SET_PRIVATE_STORE_LIST_SELL => {
            crate::game_loop::commerce::private_store::handle_set_list(world, client_id, body)
        }
        cop::REQUEST_PRIVATE_STORE_QUIT_SELL => {
            crate::game_loop::commerce::private_store::handle_quit(world, client_id)
        }
        cop::REQUEST_PRIVATE_STORE_BUY => {
            crate::game_loop::commerce::private_store::handle_buy(world, client_id, body)
        }
        // The buy-store half (G15's deferred sibling, landed with the
        // remaining-ports audit's row 6).
        cop::REQUEST_PRIVATE_STORE_MANAGE_BUY => {
            crate::game_loop::commerce::private_store::open_manage_buy(world, client_id)
        }
        cop::SET_PRIVATE_STORE_LIST_BUY => {
            crate::game_loop::commerce::private_store::handle_set_list_buy(world, client_id, body)
        }
        cop::REQUEST_PRIVATE_STORE_QUIT_BUY => {
            crate::game_loop::commerce::private_store::handle_quit(world, client_id)
        }
        cop::REQUEST_PRIVATE_STORE_SELL => {
            crate::game_loop::commerce::private_store::handle_store_sell(world, client_id, body)
        }
        // Store titles, both kinds.
        cop::SET_PRIVATE_STORE_MSG_SELL => {
            crate::game_loop::commerce::private_store::handle_set_msg(world, client_id, body, false)
        }
        cop::SET_PRIVATE_STORE_MSG_BUY => {
            crate::game_loop::commerce::private_store::handle_set_msg(world, client_id, body, true)
        }
        cop::TRADE_REQUEST => {
            crate::game_loop::commerce::trade::handle_request(world, client_id, body)
        }
        cop::ANSWER_TRADE_REQUEST => {
            crate::game_loop::commerce::trade::handle_answer(world, client_id, body)
        }
        cop::ADD_TRADE_ITEM => {
            crate::game_loop::commerce::trade::handle_add_item(world, client_id, body)
        }
        cop::TRADE_DONE => crate::game_loop::commerce::trade::handle_done(world, client_id, body),
        cop::REQUEST_PREVIEW_ITEM => {
            crate::game_loop::commerce::shop::handle_request_preview_item(world, client_id, body)
        }
        cop::REQUEST_RECIPE_SHOP_MANAGE_PREV => {
            crate::game_loop::commerce::crafting::handle_request_recipe_shop_manage_prev(
                world, client_id,
            )
        }
        // RequestRecipeBookOpen (IN_GAME): the "Common Craft" / "Dwarven Craft"
        // action. Body is one int (`0` = dwarven).
        cop::REQUEST_RECIPE_BOOK_OPEN => {
            let is_dwarven = body
                .get(..4)
                .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) == 0)
                .unwrap_or(true);
            crate::game_loop::commerce::crafting::request_book_open(world, client_id, is_dwarven);
        }
        cop::REQUEST_RECIPE_BOOK_DESTROY => {
            if let Some(id) = cp::commerce::read_recipe_single_int(body) {
                crate::game_loop::commerce::crafting::handle_book_destroy(world, client_id, id);
            }
        }
        cop::REQUEST_RECIPE_ITEM_MAKE_INFO => {
            if let Some(id) = cp::commerce::read_recipe_single_int(body) {
                crate::game_loop::commerce::crafting::handle_make_info(world, client_id, id);
            }
        }
        cop::REQUEST_RECIPE_ITEM_MAKE_SELF => {
            if let Some((id, offerings)) = cp::commerce::read_recipe_item_make_self(body) {
                crate::game_loop::commerce::crafting::handle_make_self(
                    world, client_id, id, &offerings,
                );
            }
        }
        cop::REQUEST_RECIPE_SHOP_MANAGE_LIST => {
            crate::game_loop::commerce::crafting::open_manage(world, client_id)
        }
        cop::REQUEST_RECIPE_SHOP_MESSAGE_SET => {
            if let Some(name) = cp::commerce::read_recipe_shop_message_set(body) {
                crate::game_loop::commerce::crafting::handle_message_set(world, client_id, name);
            }
        }
        cop::REQUEST_RECIPE_SHOP_LIST_SET => {
            // `None` is Java's null list, which the handler answers.
            let lines = cp::commerce::read_recipe_shop_list_set(body);
            crate::game_loop::commerce::crafting::handle_list_set(world, client_id, lines);
        }
        cop::REQUEST_RECIPE_SHOP_MANAGE_QUIT => {
            crate::game_loop::commerce::crafting::handle_manage_quit(world, client_id)
        }
        cop::REQUEST_RECIPE_SHOP_MAKE_INFO => {
            if let Some((shop, recipe)) = cp::commerce::read_recipe_shop_make_info(body) {
                crate::game_loop::commerce::crafting::handle_shop_make_info(
                    world, client_id, shop, recipe,
                );
            }
        }
        cop::REQUEST_RECIPE_SHOP_MAKE_ITEM => {
            if let Some(req) = cp::commerce::read_recipe_shop_make_item(body) {
                crate::game_loop::commerce::crafting::handle_shop_make_item(world, client_id, &req);
            }
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_commerce_packet`"),
    }
}

/// NPC dialogs, bypasses, quests and tutorials, user commands and the community
/// board.
fn dispatch_npc_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::REQUEST_BYPASS_TO_SERVER => handle_request_bypass_to_server(world, client_id, body),
        // RequestShowBoard (IN_GAME): the community-board button → open at
        // `BBSDefault` (`_bbshome`). Body is one unused int.
        cop::REQUEST_SHOW_BOARD => {
            let command = world.cfg.community_board.bbs_default.clone();
            crate::game_loop::community_board::handle_parse_command(world, client_id, &command);
        }
        // RequestBBSwrite (IN_GAME): a board write/submit.
        cop::REQUEST_BBS_WRITE => {
            if let Some([url, a1, a2, a3, a4, a5]) = cp::social::read_bbs_write(body) {
                crate::game_loop::community_board::handle_write_command(
                    world,
                    client_id,
                    &url,
                    &[a1, a2, a3, a4, a5],
                );
            }
        }
        // BypassUserCmd (IN_GAME): the client `/command` bar (`/loc`,
        // `/unstuck`, …).
        cop::BYPASS_USER_CMD => {
            super::user_commands::handle_bypass_user_cmd(world, client_id, body)
        }
        // DlgAnswer (IN_GAME): reply to a ConfirmDlg. Several flows share the
        // packet — a resurrection proposal, a Summon Friend prompt, `.offline`
        // and the admin confirm — so each claimant reports whether the reply
        // was its own and the admin handler takes what is left.
        cop::DLG_ANSWER => dispatch_dlg_answer(world, client_id, body),
        cop::REQUEST_QUEST_LIST => {
            crate::game_loop::quests::handle_request_quest_list(world, client_id)
        }
        cop::REQUEST_QUEST_ABORT => {
            crate::game_loop::quests::handle_request_quest_abort(world, client_id, body)
        }
        // Tutorial windows: link clicks and bypass presses run the same
        // handlers, and only a bypass press fires `ON_PLAYER_BYPASS`;
        // question-mark clicks fire the global mark event; the client-event
        // echo is dead in this build (its Java handler looks the quest up
        // under a wrong name and always misses) — consumed silently.
        cop::REQUEST_TUTORIAL_LINK_HTML => {
            if let Some(pkt) = cp::quests::RequestTutorialLinkHtml::read(body) {
                crate::game_loop::quests::handle_tutorial_bypass(
                    world,
                    client_id,
                    &pkt.bypass,
                    false,
                );
            }
        }
        cop::REQUEST_TUTORIAL_PASS_CMD_TO_SERVER => {
            if let Some(pkt) = cp::quests::RequestTutorialPassCmd::read(body) {
                crate::game_loop::quests::handle_tutorial_bypass(
                    world,
                    client_id,
                    &pkt.bypass,
                    true,
                );
            }
        }
        cop::REQUEST_TUTORIAL_QUESTION_MARK => {
            if let Some(pkt) = cp::quests::RequestTutorialQuestionMark::read(body)
                && let Some(ClientSession::InGame(s)) = world.clients.get(&client_id)
            {
                let player = s.player_object_id();
                crate::game_loop::quests::notify_tutorial_mark(
                    world, client_id, player, pkt.number,
                );
            }
        }
        cop::REQUEST_LINK_HTML => super::bypass::handle_request_link_html(world, client_id, body),
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_npc_packet`"),
    }
}

/// GM commands, the GM list, snooping and scene playback.
fn dispatch_admin_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        // SendBypassBuildCmd (IN_GAME): the `//command` GM bar → admin command
        // with the `admin_` prefix Java prepends. An empty command still goes
        // through: a GM is told the command '' does not exist.
        cop::SEND_BYPASS_BUILD_CMD => {
            if let Some(cmd) = cp::social::read_build_command(body) {
                crate::game_loop::admin::use_admin_command(
                    world,
                    client_id,
                    &format!("admin_{cmd}"),
                    true,
                );
            }
        }
        cop::REQUEST_GM_LIST => crate::game_loop::admin::handle_request_gm_list(world, client_id),
        cop::SNOOP_QUIT => {
            crate::game_loop::social::chat::handle_snoop_quit(world, client_id, body)
        }
        cop::REQUEST_GM_COMMAND => {
            crate::game_loop::admin::handle_request_gm_command(world, client_id, body)
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_admin_packet`"),
    }
}

/// Whether the client's session is `ConnectionState.IN_GAME`.
fn is_in_game(world: &World, client_id: u32) -> bool {
    matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InGame(_))
    )
}

/// The `ClientPackets` entries whose state set is not `IN_GAME` alone:
/// `CONNECTED` (`AuthLogin`, `ProtocolVersion`), `AUTHENTICATED` (the
/// character lobby), `ENTERING` (`EnterWorld`) and the `0xD0` envelope.
fn opcode_is_pre_game(opcode: u8) -> bool {
    matches!(
        opcode,
        cop::AUTH_LOGIN
            | cop::PROTOCOL_VERSION
            | cop::CHARACTER_CREATE
            | cop::CHARACTER_DELETE
            | cop::CHARACTER_SELECT
            | cop::NEW_CHARACTER
            | cop::CHARACTER_RESTORE
            | cop::ENTER_WORLD
            | cop::EX_PACKET
    )
}

/// The `ExClientPackets` entries whose state set is not `IN_GAME` alone:
/// the `AUTHENTICATED` lobby requests, `RequestKeyMapping` (`ENTERING` too)
/// and `RequestHardWareInfo` (every state), and the three secondary-password
/// packets (0xA6-0xA8, `AUTHENTICATED`).
fn ex_opcode_is_pre_game(sub: u16) -> bool {
    matches!(
        sub,
        exop::REQUEST_GOTO_LOBBY
            | exop::REQUEST_CHARACTER_NAME_CREATABLE
            | exop::REQUEST_EX_2ND_PASSWORD_CHECK
            | exop::REQUEST_EX_2ND_PASSWORD_VERIFY
            | exop::REQUEST_EX_2ND_PASSWORD_REQ
            | exop::EX_SEND_CLIENT_INI
            | exop::REQUEST_KEY_MAPPING
            | exop::REQUEST_HARDWARE_INFO
    )
}

/// Dispatch an extended (`0xD0`) client packet by its 2-byte sub-opcode.
pub(crate) fn on_ex_packet(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((sub, ex_body)) = cp::session::read_ex_opcode(body) else {
        return;
    };
    // `DEBUG_EX_CLIENT_PACKETS`, the extended half of the trace above.
    log_client_packet(world, sub, true);
    trace!(
        "client {client_id} → ex-opcode 0x{sub:04x} ({} B)",
        ex_body.len()
    );
    // `GamePacketHandler`'s ex-packet state check, ahead of the handler and
    // its flood gate: all but the lobby, key-mapping and hardware-info
    // packets are `IN_GAME`-only.
    if !ex_opcode_is_pre_game(sub) && !is_in_game(world, client_id) {
        return;
    }
    if let Some(action) = flood::action_for_ex_opcode(sub)
        && !flood::gate(world, client_id, action)
    {
        flood::refuse_ex_opcode(world, client_id, sub);
        return;
    }
    match sub {
        exop::REQUEST_CHARACTER_NAME_CREATABLE
        | exop::REQUEST_EX_2ND_PASSWORD_CHECK
        | exop::REQUEST_EX_2ND_PASSWORD_VERIFY
        | exop::REQUEST_EX_2ND_PASSWORD_REQ
        | exop::REQUEST_HARDWARE_INFO
        | exop::REQUEST_GOTO_LOBBY => dispatch_session_ex_packet(world, client_id, sub, ex_body),
        exop::MOVE_TO_LOCATION_IN_AIR_SHIP
        | exop::MOVE_TO_LOCATION_AIR_SHIP
        | exop::REQUEST_SHUTTLE_GET_ON
        | exop::REQUEST_SHUTTLE_GET_OFF
        | exop::MOVE_TO_LOCATION_IN_SHUTTLE
        | exop::CANNOT_MOVE_ANYMORE_IN_SHUTTLE
        | exop::REQUEST_FLY_MOVE_START
        | exop::REQUEST_FLY_MOVE
        | exop::REQUEST_STOP_MOVE
        | exop::EX_SEND_SELECTED_QUEST_ZONE_ID => {
            dispatch_movement_ex_packet(world, client_id, sub, ex_body)
        }
        exop::REQUEST_DUEL_START
        | exop::REQUEST_DUEL_ANSWER_START
        | exop::REQUEST_DUEL_SURRENDER
        | exop::REQUEST_TARGET_ACTION_MENU => {
            dispatch_combat_ex_packet(world, client_id, sub, ex_body)
        }
        exop::REQUEST_EX_MAGIC_SKILL_USE_GROUND
        | exop::REQUEST_EX_ENCHANT_SKILL_INFO
        | exop::REQUEST_EX_ENCHANT_SKILL
        | exop::REQUEST_EX_ENCHANT_SKILL_INFO_DETAIL
        | exop::REQUEST_ACQUIRE_ABILITY_LIST
        | exop::REQUEST_ABILITY_LIST
        | exop::REQUEST_RESET_ABILITY_POINT
        | exop::REQUEST_ABILITY_WND_OPEN
        | exop::REQUEST_ABILITY_WND_CLOSE
        | exop::REQUEST_DISPEL => dispatch_skill_ex_packet(world, client_id, sub, ex_body),
        exop::REQUEST_CONFIRM_TARGET_ITEM
        | exop::REQUEST_CONFIRM_GEMSTONE
        | exop::REQUEST_CONFIRM_CANCEL_ITEM
        | exop::REQUEST_CURSED_WEAPON_LIST
        | exop::REQUEST_CURSED_WEAPON_LOCATION
        | exop::REQUEST_SAVE_INVENTORY_ORDER
        | exop::REQUEST_AUTO_SOULSHOT
        | exop::REQUEST_EX_ADD_ENCHANT_SCROLL_ITEM
        | exop::REQUEST_EX_TRY_TO_PUT_SHAPE_SHIFTING_TARGET_ITEM
        | exop::REQUEST_EX_TRY_TO_PUT_SHAPE_SHIFTING_ENCHANT_SUPPORT_ITEM
        | exop::REQUEST_EX_CANCEL_SHAPE_SHIFTING_ITEM
        | exop::REQUEST_SHAPE_SHIFTING_ITEM
        | exop::REQUEST_EX_ENCHANT_ITEM_ATTRIBUTE
        | exop::REQUEST_EX_REMOVE_ITEM_ATTRIBUTE
        | exop::SEND_CHANGE_ATTRIBUTE_TARGET_ITEM
        | exop::REQUEST_CHANGE_ATTRIBUTE_ITEM
        | exop::REQUEST_CHANGE_ATTRIBUTE_CANCEL
        | exop::REQUEST_NEW_ENCHANT_PUSH_ONE
        | exop::REQUEST_NEW_ENCHANT_REMOVE_ONE
        | exop::REQUEST_NEW_ENCHANT_PUSH_TWO
        | exop::REQUEST_NEW_ENCHANT_REMOVE_TWO
        | exop::REQUEST_NEW_ENCHANT_CLOSE
        | exop::REQUEST_NEW_ENCHANT_TRY
        | exop::REQUEST_NEW_ENCHANT_RETRY_TO_PUT_ITEMS
        | exop::REQUEST_ALCHEMY_SKILL_LIST
        | exop::REQUEST_ALCHEMY_TRY_MIX_CUBE
        | exop::REQUEST_ALCHEMY_CONVERSION
        | exop::REQUEST_ITEM_ENSOUL
        | exop::REQUEST_TRY_EN_SOUL_EXTRACTION
        | exop::REQUEST_EX_TRY_TO_PUT_ENCHANT_TARGET_ITEM
        | exop::REQUEST_EX_CANCEL_ENCHANT_ITEM
        | exop::REQUEST_EX_TRY_TO_PUT_ENCHANT_SUPPORT_ITEM
        | exop::REQUEST_EX_REMOVE_ENCHANT_SUPPORT_ITEM
        | exop::REQUEST_CONFIRM_REFINER_ITEM
        | exop::REQUEST_REFINE
        | exop::REQUEST_REFINE_CANCEL
        | exop::REQUEST_CRYSTALLIZE_ESTIMATE
        | exop::REQUEST_CRYSTALLIZE_ITEM_CANCEL
        | exop::REQUEST_WITHDRAW_PREMIUM_ITEM => {
            dispatch_item_ex_packet(world, client_id, sub, ex_body)
        }
        exop::EX_BOOKMARK_PACKET
        | exop::REQUEST_USER_FACTION_INFO
        | exop::REQUEST_SHOW_BEAUTY_LIST
        | exop::REQUEST_REGIST_BEAUTY
        | exop::REQUEST_SHOW_RESET_SHOP_LIST
        | exop::NOTIFY_EXIT_BEAUTY_SHOP
        | exop::NOTIFY_TRAINING_ROOM_END
        | exop::REQUEST_MONSTER_BOOK_OPEN
        | exop::REQUEST_MONSTER_BOOK_CLOSE
        | exop::REQUEST_MONSTER_BOOK_REWARD
        | exop::REQUEST_IN_ZONE_WAITING_TIME
        | exop::REQUEST_CHANGE_NICKNAME_COLOR
        | exop::REQUEST_RESET_NICKNAME => {
            dispatch_character_ex_packet(world, client_id, sub, ex_body)
        }
        exop::REQUEST_EX_RQ_ITEM_LINK
        | exop::REQUEST_POST_ITEM_LIST
        | exop::REQUEST_RECEIVED_POST_LIST
        | exop::REQUEST_SENT_POST_LIST
        | exop::REQUEST_SEND_POST
        | exop::REQUEST_RECEIVED_POST
        | exop::REQUEST_SENT_POST
        | exop::REQUEST_DELETE_RECEIVED_POST
        | exop::REQUEST_DELETE_SENT_POST
        | exop::REQUEST_POST_ATTACHMENT
        | exop::REQUEST_REJECT_POST_ATTACHMENT
        | exop::REQUEST_CANCEL_POST_ATTACHMENT
        | exop::REQUEST_OUST_FROM_PARTY_ROOM
        | exop::REQUEST_DISMISS_PARTY_ROOM
        | exop::REQUEST_WITHDRAW_PARTY_ROOM
        | exop::REQUEST_ASK_JOIN_PARTY_ROOM
        | exop::ANSWER_JOIN_PARTY_ROOM
        | exop::REQUEST_EXIT_PARTY_MATCHING_WAITING_ROOM
        | exop::REQUEST_LIST_PARTY_MATCHING_WAITING_ROOM
        | exop::CONFIRM_MENTEE_ADD
        | exop::REQUEST_MENTOR_CANCEL
        | exop::REQUEST_MENTOR_LIST
        | exop::REQUEST_MENTEE_ADD
        | exop::REQUEST_MENTEE_WAITING_LIST
        | exop::REQUEST_CHANGE_PARTY_LEADER
        | exop::REQUEST_PARTY_LOOT_MODIFICATION
        | exop::ANSWER_PARTY_LOOT_MODIFICATION
        | exop::REQUEST_VOTE_NEW
        | exop::REQUEST_EX_ASK_JOIN_MPCC
        | exop::REQUEST_EX_ACCEPT_JOIN_MPCC
        | exop::REQUEST_EX_OUST_FROM_MPCC
        | exop::REQUEST_EX_MPCC_SHOW_PARTY_MEMBERS_INFO
        | exop::REQUEST_EX_LIST_MPCC_WAITING
        | exop::REQUEST_EX_MANAGE_MPCC_ROOM
        | exop::REQUEST_EX_JOIN_MPCC_ROOM
        | exop::REQUEST_EX_OUST_FROM_MPCC_ROOM
        | exop::REQUEST_EX_DISMISS_MPCC_ROOM
        | exop::REQUEST_EX_WITHDRAW_MPCC_ROOM
        | exop::REQUEST_EX_MPCC_PARTYMASTER_LIST
        | exop::REQUEST_EX_FRIEND_LIST_EXTENDED
        | exop::REQUEST_FRIEND_DETAIL_INFO
        | exop::REQUEST_BLOCK_MEMO_INFO
        | exop::REQUEST_UPDATE_FRIEND_MEMO
        | exop::REQUEST_UPDATE_BLOCK_MEMO
        | exop::REQUEST_PARTY_MATCHING_HISTORY
        | exop::REQUEST_DIVIDE_ADENA_START
        | exop::REQUEST_DIVIDE_ADENA_CANCEL
        | exop::REQUEST_DIVIDE_ADENA
        | exop::ANSWER_COUPLE_ACTION
        | exop::REQUEST_EX_SHOW_CONTACT_LIST
        | exop::REQUEST_EX_ADD_CONTACT_TO_CONTACT_LIST
        | exop::REQUEST_EX_DELETE_CONTACT_FROM_CONTACT_LIST => {
            dispatch_social_ex_packet(world, client_id, sub, ex_body)
        }
        exop::REQUEST_ALL_CASTLE_INFO
        | exop::REQUEST_ALL_FORTRESS_INFO
        | exop::REQUEST_FORTRESS_SIEGE_INFO
        | exop::REQUEST_FORTRESS_MAP_INFO
        | exop::EX_PLEDGE_CONTRIBUTION_RANK
        | exop::EX_PLEDGE_CONTRIBUTION_INFO
        | exop::EX_PLEDGE_CONTRIBUTION_REWARD
        | exop::EX_PLEDGE_MISSION_INFO
        | exop::EX_PLEDGE_MISSION_REWARD
        | exop::EX_PLEDGE_LEVEL_UP
        | exop::EX_PLEDGE_MASTERY_INFO
        | exop::EX_PLEDGE_MASTERY_SET
        | exop::EX_PLEDGE_MASTERY_RESET
        | exop::EX_PLEDGE_SKILL_INFO
        | exop::EX_PLEDGE_SKILL_ACTIVATE
        | exop::EX_PLEDGE_ITEM_LIST
        | exop::EX_PLEDGE_ANNOUNCE
        | exop::EX_PLEDGE_ANNOUNCE_SET
        | exop::EX_PLEDGE_ITEM_BUY
        | exop::REQUEST_PLEDGE_POWER_GRADE_LIST
        | exop::REQUEST_PLEDGE_MEMBER_POWER_INFO
        | exop::REQUEST_PLEDGE_SET_ACADEMY_MASTER
        | exop::REQUEST_PLEDGE_SET_MEMBER_POWER_GRADE
        | exop::REQUEST_PLEDGE_MEMBER_INFO
        | exop::REQUEST_PLEDGE_REORGANIZE_MEMBER
        | exop::REQUEST_PLEDGE_WAR_LIST
        | exop::REQUEST_EX_PLEDGE_CREST_LARGE
        | exop::REQUEST_EX_SET_PLEDGE_CREST_LARGE
        | exop::REQUEST_PLEDGE_RECRUIT_INFO
        | exop::REQUEST_PLEDGE_RECRUIT_BOARD_SEARCH
        | exop::REQUEST_PLEDGE_RECRUIT_BOARD_ACCESS
        | exop::REQUEST_PLEDGE_RECRUIT_BOARD_DETAIL
        | exop::REQUEST_PLEDGE_WAITING_APPLY
        | exop::REQUEST_PLEDGE_WAITING_LIST
        | exop::REQUEST_PLEDGE_WAITING_USER
        | exop::REQUEST_PLEDGE_WAITING_USER_ACCEPT
        | exop::REQUEST_PLEDGE_DRAFT_LIST_SEARCH
        | exop::REQUEST_PLEDGE_DRAFT_LIST_APPLY
        | exop::REQUEST_PLEDGE_SIGN_IN_FOR_OPEN_JOINING_METHOD
        | exop::REQUEST_PLEDGE_RECRUIT_APPLY_INFO
        | exop::REQUEST_PLEDGE_WAITING_APPLIED
        | exop::REQUEST_ALL_AGIT_INFO
        | exop::REQUEST_CLAN_ASK_JOIN_BY_NAME => {
            dispatch_clan_siege_ex_packet(world, client_id, sub, ex_body)
        }
        exop::REQUEST_MANOR_LIST
        | exop::SET_PRIVATE_STORE_WHOLE_MSG
        | exop::REQUEST_BID_ITEM_AUCTION
        | exop::REQUEST_INFO_ITEM_AUCTION
        | exop::REQUEST_COMMISSION_REGISTRABLE_ITEM_LIST
        | exop::REQUEST_COMMISSION_INFO
        | exop::REQUEST_COMMISSION_REGISTER
        | exop::REQUEST_COMMISSION_CANCEL
        | exop::REQUEST_COMMISSION_DELETE
        | exop::REQUEST_COMMISSION_LIST
        | exop::REQUEST_COMMISSION_BUY_INFO
        | exop::REQUEST_COMMISSION_BUY_ITEM
        | exop::REQUEST_COMMISSION_REGISTERED_ITEM
        | exop::REQUEST_BUY_SELL_UI_CLOSE
        | exop::REQUEST_REFUND_ITEM
        | exop::REQUEST_ITEM_AUCTION_STATUS => {
            dispatch_commerce_ex_packet(world, client_id, sub, ex_body)
        }
        exop::REQUEST_CALL_TO_CHANGE_CLASS
        | exop::REQUEST_CHANGE_TO_AWAKENED_CLASS
        | exop::REQUEST_SEED_PHASE
        | exop::REQUEST_ADD_EXPAND_QUEST_ALARM
        | exop::REQUEST_RAIDBOSS_SPAWN_INFO => {
            dispatch_npc_ex_packet(world, client_id, sub, ex_body)
        }
        exop::REQUEST_JOIN_CURIOUS_HOUSE
        | exop::REQUEST_CANCEL_CURIOUS_HOUSE
        | exop::REQUEST_LEAVE_CURIOUS_HOUSE
        | exop::REQUEST_CURIOUS_HOUSE_HTML
        | exop::REQUEST_EX_CUBE_GAME_CHANGE_TEAM
        | exop::REQUEST_EX_CUBE_GAME_READY_ANSWER
        | exop::REQUEST_OLYMPIAD_OBSERVER_END
        | exop::REQUEST_OLYMPIAD_MATCH_LIST
        | exop::REQUEST_EX_OLYMPIAD_MATCH_LIST_REFRESH
        | exop::REQUEST_EX_AUTO_FISH
        | exop::BR_EVENT_RANKER_LIST
        | exop::REQUEST_WRITE_HERO_WORDS => {
            dispatch_event_ex_packet(world, client_id, sub, ex_body)
        }
        exop::END_SCENE_PLAYER | exop::REQUEST_EX_ESCAPE_SCENE => {
            dispatch_admin_ex_packet(world, client_id, sub, ex_body)
        }
        // `RequestKeyMapping` (ENTERING + IN_GAME): replay the stored UI key
        // mapping. Java answers nothing at all when `StoreCharUiSettings` is
        // off — not an empty layout — so the whole reply is gated, not just its
        // contents. A character who never saved one gets Java's empty payload.
        exop::REQUEST_KEY_MAPPING if world.cfg.character.store_ui_settings => {
            let mapping = super::settings::stored_key_mapping(world, client_id);
            if let Some(cs) = world.clients.get(&client_id)
                && matches!(cs, ClientSession::Entering(_) | ClientSession::InGame(_))
            {
                cs.send(server_packets::ex_ui_setting(&mapping));
            }
        }
        // `RequestSaveKeyMapping` opens with `if (!STORE_UI_SETTINGS … ) return`
        // — with the key off the layout is dropped rather than stored.
        exop::REQUEST_SAVE_KEY_MAPPING if world.cfg.character.store_ui_settings => {
            super::settings::handle_save_key_mapping(world, client_id, ex_body)
        }
        // RequestProcureCropList (IN_GAME): a player sells crops at a Manor
        // Manager.
        exop::REQUEST_PROCURE_CROP_LIST if world.cfg.general.allow_manor => {
            crate::game_loop::manor::handle_request_procure_crop_list(world, client_id, ex_body);
        }
        // RequestSetSeed / RequestSetCrop (IN_GAME): the manor owner submits the
        // next-period seed/crop setup through the chamberlain's edit windows.
        // Gated on `AllowManor` (off on this dist) like the rest of the system.
        exop::REQUEST_SET_SEED if world.cfg.general.allow_manor => {
            crate::game_loop::manor::handle_request_set_seed(world, client_id, ex_body);
        }
        exop::REQUEST_SET_CROP if world.cfg.general.allow_manor => {
            crate::game_loop::manor::handle_request_set_crop(world, client_id, ex_body);
        }
        // RequestUserBanInfo (IN_GAME): consumed silently, which is exactly
        // what Java does — `ExClientPackets` registers it as
        // `REQUEST_USER_BAN_INFO(0x138, null, IN_GAME)`, a **null** handler
        // factory. Its answer `ExUserBanInfo` (0xFE 0x1D1) exists only as a
        // `ServerPackets` enum entry: no such class is in the tree, so nothing
        // upstream ever builds or sends one. There is nothing here to port
        // (verified 2026-08-07).
        exop::REQUEST_USER_BAN_INFO => {}
        // ExSendClientIni (AUTHENTICATED): the client reports its client.ini
        // after auth; Mobius registers a null handler, so consume it silently.
        exop::EX_SEND_CLIENT_INI => {}
        // Java reads nothing and does nothing.
        exop::REQUEST_CHANGE_ABILITY_POINT => {}
        // R12. Read and dropped, as Java does: `RequestPVPMatchRecord`,
        // `RequestRaidServerInfo` and `RequestGetBossRecord` have empty
        // handlers (the last only logs), `RequestExFishRanking` and
        // `RequestExChangeName` only log what they read.
        exop::REQUEST_PVP_MATCH_RECORD
        | exop::REQUEST_RAID_SERVER_INFO
        | exop::REQUEST_GET_BOSS_RECORD
        | exop::REQUEST_EX_FISH_RANKING
        | exop::REQUEST_EX_CHANGE_NAME => {}
        _ => report_probe(world, client_id, Probe::ExOpcode(sub, ex_body)),
    }
}

/// The character lobby, entering the world, secondary password, client settings
/// and leaving.
fn dispatch_session_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        exop::REQUEST_CHARACTER_NAME_CREATABLE => {
            lobby::handle_request_character_name_creatable(world, client_id, ex_body)
        }
        exop::REQUEST_EX_2ND_PASSWORD_CHECK => {
            super::secondary_auth::handle_check(world, client_id)
        }
        exop::REQUEST_EX_2ND_PASSWORD_VERIFY => {
            super::secondary_auth::handle_verify(world, client_id, ex_body)
        }
        exop::REQUEST_EX_2ND_PASSWORD_REQ => {
            super::secondary_auth::handle_req(world, client_id, ex_body)
        }
        // RequestHardWareInfo (G31): store the client's hardware fingerprint,
        // then apply any HWID punishment now known to match (the packet can
        // arrive after enter-world, so re-check here rather than only on login).
        exop::REQUEST_HARDWARE_INFO => {
            if let Some(hw) = cp::session::HardwareInfo::read(ex_body) {
                world.hwids.insert(client_id, hw);
                crate::game_loop::moderation::punishment::on_hwid_received(world, client_id);
            }
        }
        exop::REQUEST_GOTO_LOBBY => {
            let maybe_session = world.clients.get(&client_id);
            if let Some(ClientSession::InLobby(session)) = maybe_session {
                let body = server_packets::char_selection_info(
                    &session.state.account,
                    session.play_ok1(),
                    &session.state.chars,
                    -1,
                    &server_packets::CharSelectCtx {
                        max_characters: world.max_characters_per_account,
                        exp: &world.data.experience,
                        olympiad: &world.olympiad,
                        rate_vitality_exp_multiplier: world.cfg.rates.rate_vitality_exp_multiplier,
                        balthus_knights: crate::game_loop::admin::premium::may_start_balthus_knight(
                            world,
                            &session.state.account,
                        ),
                    },
                );
                session.send(body);
            }
        }
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_session_ex_packet`"),
    }
}

/// Moving, rotating, vehicles, Sayune jumps and observation.
fn dispatch_movement_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        // An airship rider walking on deck (IN_GAME).
        exop::MOVE_TO_LOCATION_IN_AIR_SHIP => {
            crate::game_loop::space::airships::handle_move_in_air_ship(world, client_id, ex_body);
        }
        // The captain steering (IN_GAME).
        exop::MOVE_TO_LOCATION_AIR_SHIP => {
            crate::game_loop::space::clan_airships::handle_move_air_ship(world, client_id, ex_body);
        }
        // The lifts (IN_GAME).
        exop::REQUEST_SHUTTLE_GET_ON => {
            crate::game_loop::space::shuttles::handle_get_on(world, client_id, ex_body);
        }
        exop::REQUEST_SHUTTLE_GET_OFF => {
            crate::game_loop::space::shuttles::handle_get_off(world, client_id, ex_body);
        }
        exop::MOVE_TO_LOCATION_IN_SHUTTLE => {
            crate::game_loop::space::shuttles::handle_move(world, client_id, ex_body);
        }
        exop::CANNOT_MOVE_ANYMORE_IN_SHUTTLE => {
            crate::game_loop::space::shuttles::handle_cannot_move(world, client_id, ex_body);
        }
        // Sayune (IN_GAME): the jump button, and each hop after it.
        exop::REQUEST_FLY_MOVE_START => {
            crate::game_loop::space::sayune::handle_request_fly_move_start(world, client_id);
        }
        exop::REQUEST_FLY_MOVE => {
            crate::game_loop::space::sayune::handle_request_fly_move(world, client_id, ex_body);
        }
        // RequestStopMove (IN_GAME): empty body; stop the walk at the current spot.
        exop::REQUEST_STOP_MOVE => handle_request_stop_move(world, client_id),
        // ExSendSelectedQuestZoneID (IN_GAME): store the selected quest zone id.
        exop::EX_SEND_SELECTED_QUEST_ZONE_ID => {
            handle_ex_send_selected_quest_zone_id(world, client_id, ex_body)
        }
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_movement_ex_packet`"),
    }
}

/// Targeting, attacking, dying and restarting, and duels.
fn dispatch_combat_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        exop::REQUEST_DUEL_START => duel::handle_request_duel_start(world, client_id, ex_body),
        exop::REQUEST_DUEL_ANSWER_START => {
            duel::handle_request_duel_answer(world, client_id, ex_body)
        }
        exop::REQUEST_DUEL_SURRENDER => duel::handle_request_duel_surrender(world, client_id),
        exop::REQUEST_TARGET_ACTION_MENU => {
            crate::game_loop::combat::target::handle_request_target_action_menu(
                world, client_id, ex_body,
            )
        }
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_combat_ex_packet`"),
    }
}

/// Skill use, lists, learning, enchanting and abilities.
fn dispatch_skill_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        exop::REQUEST_EX_MAGIC_SKILL_USE_GROUND => {
            crate::game_loop::skills::cast::handle_request_magic_skill_use_ground(
                world, client_id, ex_body,
            )
        }
        // Skill enchanting (G19): the enchant window's info/detail queries and
        // the enchant itself.
        exop::REQUEST_EX_ENCHANT_SKILL_INFO => {
            crate::game_loop::skills::enchant::handle_request_enchant_skill_info(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_ENCHANT_SKILL => {
            crate::game_loop::skills::enchant::handle_request_enchant_skill(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_ENCHANT_SKILL_INFO_DETAIL => {
            crate::game_loop::skills::enchant::handle_request_enchant_skill_info_detail(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_ACQUIRE_ABILITY_LIST => {
            ability::handle_request_acquire_ability_list(world, client_id, ex_body)
        }
        exop::REQUEST_ABILITY_LIST => ability::handle_request_ability_list(world, client_id),
        exop::REQUEST_RESET_ABILITY_POINT => {
            ability::handle_request_reset_ability_point(world, client_id)
        }
        exop::REQUEST_ABILITY_WND_OPEN => {
            ability::handle_request_ability_wnd(world, client_id, true)
        }
        exop::REQUEST_ABILITY_WND_CLOSE => {
            ability::handle_request_ability_wnd(world, client_id, false)
        }
        // RequestDispel (IN_GAME): alt+click a buff icon to cancel the buff.
        exop::REQUEST_DISPEL => handle_request_dispel(world, client_id, ex_body),
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_skill_ex_packet`"),
    }
}

/// The inventory: using, dropping, destroying, enchanting, augmenting and the
/// other item-upgrade windows.
fn dispatch_item_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        exop::REQUEST_CONFIRM_TARGET_ITEM => {
            augment::handle_confirm_target_item(world, client_id, ex_body)
        }
        exop::REQUEST_CONFIRM_GEMSTONE => {
            augment::handle_confirm_gemstone(world, client_id, ex_body)
        }
        exop::REQUEST_CONFIRM_CANCEL_ITEM => {
            augment::handle_confirm_cancel_item(world, client_id, ex_body)
        }
        // RequestExMagicSkillUseGround (IN_GAME): a GROUND-target cast aimed
        // at a world position (G19).
        exop::REQUEST_CURSED_WEAPON_LIST => {
            crate::game_loop::items::cursed_weapon::handle_request_list(world, client_id)
        }
        exop::REQUEST_CURSED_WEAPON_LOCATION => {
            crate::game_loop::items::cursed_weapon::handle_request_location(world, client_id)
        }
        exop::REQUEST_SAVE_INVENTORY_ORDER => {
            handle_request_save_inventory_order(world, client_id, ex_body)
        }
        exop::REQUEST_AUTO_SOULSHOT => {
            crate::game_loop::items::handle_request_auto_soul_shot(world, client_id, ex_body)
        }
        exop::REQUEST_EX_ADD_ENCHANT_SCROLL_ITEM => {
            enchant::handle_add_scroll(world, client_id, ex_body)
        }
        exop::REQUEST_EX_TRY_TO_PUT_SHAPE_SHIFTING_TARGET_ITEM => {
            crate::game_loop::items::appearance::handle_put_target(world, client_id, ex_body)
        }
        exop::REQUEST_EX_TRY_TO_PUT_SHAPE_SHIFTING_ENCHANT_SUPPORT_ITEM => {
            crate::game_loop::items::appearance::handle_put_extract(world, client_id, ex_body)
        }
        exop::REQUEST_EX_CANCEL_SHAPE_SHIFTING_ITEM => {
            crate::game_loop::items::appearance::handle_cancel(world, client_id)
        }
        exop::REQUEST_SHAPE_SHIFTING_ITEM => {
            crate::game_loop::items::appearance::handle_apply(world, client_id, ex_body)
        }
        exop::REQUEST_EX_ENCHANT_ITEM_ATTRIBUTE => {
            crate::game_loop::items::attributes::handle_enchant_item_attribute(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_REMOVE_ITEM_ATTRIBUTE => {
            crate::game_loop::items::attributes::handle_remove_item_attribute(
                world, client_id, ex_body,
            )
        }
        exop::SEND_CHANGE_ATTRIBUTE_TARGET_ITEM => {
            crate::game_loop::items::attributes::handle_send_change_attribute_target_item(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_CHANGE_ATTRIBUTE_ITEM => {
            crate::game_loop::items::attributes::handle_change_attribute_item(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_CHANGE_ATTRIBUTE_CANCEL => {
            crate::game_loop::items::attributes::handle_change_attribute_cancel(world, client_id)
        }
        exop::REQUEST_NEW_ENCHANT_PUSH_ONE => {
            crate::game_loop::items::compound::handle_push_one(world, client_id, ex_body)
        }
        exop::REQUEST_NEW_ENCHANT_REMOVE_ONE => {
            crate::game_loop::items::compound::handle_remove_one(world, client_id, ex_body)
        }
        exop::REQUEST_NEW_ENCHANT_PUSH_TWO => {
            crate::game_loop::items::compound::handle_push_two(world, client_id, ex_body)
        }
        exop::REQUEST_NEW_ENCHANT_REMOVE_TWO => {
            crate::game_loop::items::compound::handle_remove_two(world, client_id, ex_body)
        }
        exop::REQUEST_NEW_ENCHANT_CLOSE => {
            crate::game_loop::items::compound::handle_close(world, client_id, ex_body)
        }
        exop::REQUEST_NEW_ENCHANT_TRY => {
            crate::game_loop::items::compound::handle_try(world, client_id, ex_body)
        }
        exop::REQUEST_NEW_ENCHANT_RETRY_TO_PUT_ITEMS => {
            crate::game_loop::items::compound::handle_retry_to_put_items(world, client_id, ex_body)
        }
        exop::REQUEST_ALCHEMY_SKILL_LIST => {
            crate::game_loop::items::alchemy::handle_skill_list(world, client_id)
        }
        exop::REQUEST_ALCHEMY_TRY_MIX_CUBE => {
            crate::game_loop::items::alchemy::handle_mix_cube(world, client_id, ex_body)
        }
        exop::REQUEST_ALCHEMY_CONVERSION => {
            crate::game_loop::items::alchemy::handle_conversion(world, client_id, ex_body)
        }
        exop::REQUEST_ITEM_ENSOUL => {
            crate::game_loop::items::ensoul::handle_request_item_ensoul(world, client_id, ex_body)
        }
        exop::REQUEST_TRY_EN_SOUL_EXTRACTION => {
            crate::game_loop::items::ensoul::handle_request_try_ensoul_extraction(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_TRY_TO_PUT_ENCHANT_TARGET_ITEM => {
            enchant::handle_put_target(world, client_id, ex_body)
        }
        exop::REQUEST_EX_CANCEL_ENCHANT_ITEM => enchant::handle_cancel(world, client_id),
        exop::REQUEST_EX_TRY_TO_PUT_ENCHANT_SUPPORT_ITEM => {
            enchant::handle_put_support(world, client_id, ex_body)
        }
        exop::REQUEST_EX_REMOVE_ENCHANT_SUPPORT_ITEM => {
            enchant::handle_remove_support(world, client_id)
        }
        exop::REQUEST_CONFIRM_REFINER_ITEM => {
            augment::handle_confirm_refiner(world, client_id, ex_body)
        }
        exop::REQUEST_REFINE => augment::handle_refine(world, client_id, ex_body),
        exop::REQUEST_REFINE_CANCEL => augment::handle_refine_cancel(world, client_id, ex_body),
        exop::REQUEST_CRYSTALLIZE_ESTIMATE => {
            crate::game_loop::items::crystallize::handle_request_crystallize_estimate(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_CRYSTALLIZE_ITEM_CANCEL => {
            crate::game_loop::items::crystallize::handle_request_crystallize_item_cancel(
                world, client_id,
            )
        }
        exop::REQUEST_WITHDRAW_PREMIUM_ITEM => {
            crate::game_loop::items::premium_items::handle_request_withdraw_premium_item(
                world, client_id, ex_body,
            )
        }
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_item_ex_packet`"),
    }
}

/// The character itself: shortcuts and macros, henna, beauty shop, bookmarks,
/// nickname and the other personal windows.
fn dispatch_character_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        // My Teleports (IN_GAME): sub-dispatched on the body's first int.
        exop::EX_BOOKMARK_PACKET => {
            crate::game_loop::character::bookmarks::handle_request(world, client_id, ex_body);
        }
        exop::REQUEST_USER_FACTION_INFO => {
            crate::game_loop::character::faction::handle_request_info(world, client_id, ex_body)
        }
        exop::REQUEST_SHOW_BEAUTY_LIST => {
            crate::game_loop::character::beauty_shop::handle_show_list(world, client_id, ex_body)
        }
        exop::REQUEST_REGIST_BEAUTY => {
            crate::game_loop::character::beauty_shop::handle_regist(world, client_id, ex_body)
        }
        exop::REQUEST_SHOW_RESET_SHOP_LIST => {
            crate::game_loop::character::beauty_shop::handle_reset(world, client_id, ex_body)
        }
        exop::NOTIFY_EXIT_BEAUTY_SHOP => {
            crate::game_loop::character::beauty_shop::handle_exit(world, client_id)
        }
        exop::NOTIFY_TRAINING_ROOM_END => {
            crate::game_loop::character::training_camp::handle_room_end(world, client_id)
        }
        exop::REQUEST_MONSTER_BOOK_OPEN => {
            crate::game_loop::character::monster_book::handle_open(world, client_id)
        }
        exop::REQUEST_MONSTER_BOOK_CLOSE => {
            crate::game_loop::character::monster_book::handle_close(world, client_id)
        }
        exop::REQUEST_MONSTER_BOOK_REWARD => {
            crate::game_loop::character::monster_book::handle_reward(world, client_id, ex_body)
        }
        // `RequestInzoneWaitingTime`: `_hide = readByte() == 0`.
        exop::REQUEST_IN_ZONE_WAITING_TIME => {
            if let (Some(&flag), Some(player)) = (ex_body.first(), world.player_oid(client_id)) {
                crate::game_loop::client::user_commands::send_inzone_waiting(
                    world,
                    client_id,
                    player,
                    flag == 0,
                );
            }
        }
        exop::REQUEST_CHANGE_NICKNAME_COLOR => {
            crate::game_loop::character::nickname::handle_request_change_nickname_color(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_RESET_NICKNAME => {
            crate::game_loop::character::nickname::handle_request_reset_nickname(world, client_id)
        }
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_character_ex_packet`"),
    }
}

/// Chat, block list, friends, contacts, party and party rooms, command
/// channels, mentoring, mail and petitions.
fn dispatch_social_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        // RequestExRqItemLink (IN_GAME): the "?" on a shift-clicked item link
        // in chat was clicked; answer with that item's row.
        exop::REQUEST_EX_RQ_ITEM_LINK => {
            crate::game_loop::social::chat::handle_request_item_link(world, client_id, ex_body)
        }
        // Item auction (G30.5): bid on / request info about an auction.
        exop::REQUEST_POST_ITEM_LIST => {
            crate::game_loop::mail::handle_post_item_list(world, client_id)
        }
        exop::REQUEST_RECEIVED_POST_LIST => {
            crate::game_loop::mail::handle_received_post_list(world, client_id)
        }
        exop::REQUEST_SENT_POST_LIST => {
            crate::game_loop::mail::handle_sent_post_list(world, client_id)
        }
        exop::REQUEST_SEND_POST => {
            crate::game_loop::mail::handle_send_post(world, client_id, ex_body)
        }
        exop::REQUEST_RECEIVED_POST => {
            crate::game_loop::mail::handle_received_post(world, client_id, ex_body)
        }
        exop::REQUEST_SENT_POST => {
            crate::game_loop::mail::handle_sent_post(world, client_id, ex_body)
        }
        exop::REQUEST_DELETE_RECEIVED_POST => {
            crate::game_loop::mail::handle_delete_received_post(world, client_id, ex_body)
        }
        exop::REQUEST_DELETE_SENT_POST => {
            crate::game_loop::mail::handle_delete_sent_post(world, client_id, ex_body)
        }
        exop::REQUEST_POST_ATTACHMENT => {
            crate::game_loop::mail::handle_post_attachment(world, client_id, ex_body)
        }
        exop::REQUEST_REJECT_POST_ATTACHMENT => {
            crate::game_loop::mail::handle_reject_post_attachment(world, client_id, ex_body)
        }
        exop::REQUEST_CANCEL_POST_ATTACHMENT => {
            crate::game_loop::mail::handle_cancel_post_attachment(world, client_id, ex_body)
        }
        exop::REQUEST_OUST_FROM_PARTY_ROOM => {
            crate::game_loop::party::rooms::handle_oust_from_party_room(world, client_id, ex_body)
        }
        exop::REQUEST_DISMISS_PARTY_ROOM => {
            crate::game_loop::party::rooms::handle_dismiss_party_room(world, client_id, ex_body)
        }
        exop::REQUEST_WITHDRAW_PARTY_ROOM => {
            crate::game_loop::party::rooms::handle_withdraw_party_room(world, client_id, ex_body)
        }
        exop::REQUEST_ASK_JOIN_PARTY_ROOM => {
            crate::game_loop::party::rooms::handle_ask_join_party_room(world, client_id, ex_body)
        }
        exop::ANSWER_JOIN_PARTY_ROOM => {
            crate::game_loop::party::rooms::handle_answer_join_party_room(world, client_id, ex_body)
        }
        exop::REQUEST_EXIT_PARTY_MATCHING_WAITING_ROOM => {
            crate::game_loop::party::rooms::handle_exit_waiting_room(world, client_id)
        }
        exop::REQUEST_LIST_PARTY_MATCHING_WAITING_ROOM => {
            crate::game_loop::party::rooms::handle_list_waiting_room(world, client_id, ex_body)
        }
        exop::CONFIRM_MENTEE_ADD => crate::game_loop::social::mentoring::handle_confirm_mentee_add(
            world, client_id, ex_body,
        ),
        exop::REQUEST_MENTOR_CANCEL => {
            crate::game_loop::social::mentoring::handle_request_mentor_cancel(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_MENTOR_LIST => {
            crate::game_loop::social::mentoring::handle_request_mentor_list(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_MENTEE_ADD => crate::game_loop::social::mentoring::handle_request_mentee_add(
            world, client_id, ex_body,
        ),
        exop::REQUEST_MENTEE_WAITING_LIST => {
            crate::game_loop::social::mentoring::handle_request_mentee_waiting_list(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_CHANGE_PARTY_LEADER => {
            party::handle_request_change_party_leader(world, client_id, ex_body)
        }
        exop::REQUEST_PARTY_LOOT_MODIFICATION => {
            party::handle_request_party_loot_modification(world, client_id, ex_body)
        }
        exop::ANSWER_PARTY_LOOT_MODIFICATION => {
            party::handle_answer_party_loot_modification(world, client_id, ex_body)
        }
        exop::REQUEST_VOTE_NEW => {
            crate::game_loop::character::reco::handle_request_vote_new(world, client_id, ex_body)
        }
        // Command channels (MPCC).
        exop::REQUEST_EX_ASK_JOIN_MPCC => {
            crate::game_loop::party::command_channel::handle_request_ex_ask_join_mpcc(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_ACCEPT_JOIN_MPCC => {
            crate::game_loop::party::command_channel::handle_request_ex_accept_join_mpcc(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_OUST_FROM_MPCC => {
            crate::game_loop::party::command_channel::handle_request_ex_oust_from_mpcc(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_MPCC_SHOW_PARTY_MEMBERS_INFO => {
            crate::game_loop::party::command_channel::handle_request_ex_mpcc_show_party_members_info(
                world, client_id, ex_body,
            )
        }
        // MPCC matching rooms.
        exop::REQUEST_EX_LIST_MPCC_WAITING => {
            crate::game_loop::party::command_channel::handle_request_ex_list_mpcc_waiting(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_MANAGE_MPCC_ROOM => {
            crate::game_loop::party::command_channel::handle_request_ex_manage_mpcc_room(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_JOIN_MPCC_ROOM => {
            crate::game_loop::party::command_channel::handle_request_ex_join_mpcc_room(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_OUST_FROM_MPCC_ROOM => {
            crate::game_loop::party::command_channel::handle_request_ex_oust_from_mpcc_room(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_DISMISS_MPCC_ROOM => {
            crate::game_loop::party::command_channel::handle_request_ex_dismiss_mpcc_room(
                world, client_id,
            )
        }
        exop::REQUEST_EX_WITHDRAW_MPCC_ROOM => {
            crate::game_loop::party::command_channel::handle_request_ex_withdraw_mpcc_room(
                world, client_id,
            )
        }
        exop::REQUEST_EX_MPCC_PARTYMASTER_LIST => {
            crate::game_loop::party::command_channel::handle_request_ex_mpcc_partymaster_list(
                world, client_id,
            )
        }
        exop::REQUEST_EX_FRIEND_LIST_EXTENDED => {
            crate::game_loop::social::friends::handle_request_ex_friend_list_extended(
                world, client_id,
            )
        }
        exop::REQUEST_FRIEND_DETAIL_INFO | exop::REQUEST_BLOCK_MEMO_INFO => {
            crate::game_loop::social::friends::handle_request_detail_info(world, client_id, ex_body)
        }
        exop::REQUEST_UPDATE_FRIEND_MEMO | exop::REQUEST_UPDATE_BLOCK_MEMO => {
            crate::game_loop::social::friends::handle_request_update_memo(world, client_id, ex_body)
        }
        exop::REQUEST_PARTY_MATCHING_HISTORY => {
            crate::game_loop::party::rooms::handle_request_party_matching_history(world, client_id)
        }
        exop::REQUEST_DIVIDE_ADENA_START => {
            crate::game_loop::party::divide_adena::handle_request_divide_adena_start(
                world, client_id,
            )
        }
        exop::REQUEST_DIVIDE_ADENA_CANCEL => {
            crate::game_loop::party::divide_adena::handle_request_divide_adena_cancel(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_DIVIDE_ADENA => {
            crate::game_loop::party::divide_adena::handle_request_divide_adena(
                world, client_id, ex_body,
            )
        }
        exop::ANSWER_COUPLE_ACTION => {
            crate::game_loop::social::couple_action::handle_answer_couple_action(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_SHOW_CONTACT_LIST => {
            crate::game_loop::social::contacts::handle_request_ex_show_contact_list(
                world, client_id,
            )
        }
        exop::REQUEST_EX_ADD_CONTACT_TO_CONTACT_LIST => {
            crate::game_loop::social::contacts::handle_request_ex_add_contact(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_DELETE_CONTACT_FROM_CONTACT_LIST => {
            crate::game_loop::social::contacts::handle_request_ex_delete_contact(
                world, client_id, ex_body,
            )
        }
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_social_ex_packet`"),
    }
}

/// Clans, alliances, crests, recruitment, clan halls, sieges and fortresses.
fn dispatch_clan_siege_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        // RequestAllCastleInfo / RequestAllFortressInfo (IN_GAME): the world
        // map window asking for the ownership overlays. Java also refreshes
        // the requester's PartyMemberPosition on the castle request (the map
        // shows party member dots).
        exop::REQUEST_ALL_CASTLE_INFO => {
            if let Some(cs @ ClientSession::InGame(session)) = world.clients.get(&client_id) {
                cs.send(crate::game_loop::siege::residence_info::ex_show_castle_info(world));
                let player_id = session.player_object_id();
                if let Some(&data::model::components::social::PartyRef(party_id)) =
                    world.objects.get_component(&player_id)
                    && let Some(party) = world.parties.get(&party_id)
                {
                    let locations: Vec<(i32, i32, i32, i32)> = party
                        .members
                        .iter()
                        .filter_map(|&m| {
                            world
                                .objects
                                .get_component::<data::model::components::space::Position>(&m)
                                .map(|p| (m, p.x, p.y, p.z))
                        })
                        .collect();
                    cs.send(server_packets::party_member_position(&locations));
                }
            }
        }
        exop::REQUEST_ALL_FORTRESS_INFO => {
            if let Some(cs @ ClientSession::InGame(_)) = world.clients.get(&client_id) {
                cs.send(crate::game_loop::siege::residence_info::ex_show_fortress_info(world));
            }
        }
        exop::REQUEST_FORTRESS_SIEGE_INFO => {
            if let Some(cs @ ClientSession::InGame(_)) = world.clients.get(&client_id) {
                for fort in world.forts.values() {
                    if crate::game_loop::fort::is_under_siege(world, fort.id) {
                        cs.send(
                            crate::game_loop::siege::residence_info::ex_show_fortress_siege_info(
                                world, fort,
                            ),
                        );
                    }
                }
            }
        }
        exop::REQUEST_FORTRESS_MAP_INFO => {
            let fort = commons::network::PacketReader::new(ex_body)
                .read_i32()
                .and_then(|id| world.forts.get(&id));
            if let Some(cs @ ClientSession::InGame(_)) = world.clients.get(&client_id) {
                cs.send(match fort {
                    Some(fort) => {
                        crate::game_loop::siege::residence_info::ex_show_fortress_map_info(
                            world, fort,
                        )
                    }
                    None => server_packets::action_failed(),
                });
            }
        }
        exop::EX_PLEDGE_CONTRIBUTION_RANK => {
            crate::game_loop::clans::contribution::handle_rank(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_CONTRIBUTION_INFO => {
            crate::game_loop::clans::contribution::handle_info(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_CONTRIBUTION_REWARD => {
            crate::game_loop::clans::contribution::handle_reward(world, client_id)
        }
        exop::EX_PLEDGE_MISSION_INFO => {
            crate::game_loop::clans::mission::handle_info(world, client_id)
        }
        exop::EX_PLEDGE_MISSION_REWARD => {
            crate::game_loop::clans::mission::handle_reward(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_LEVEL_UP => {
            crate::game_loop::clans::handle_ex_pledge_level_up(world, client_id)
        }
        exop::EX_PLEDGE_MASTERY_INFO => {
            crate::game_loop::clans::mastery::handle_mastery_info(world, client_id)
        }
        exop::EX_PLEDGE_MASTERY_SET => {
            crate::game_loop::clans::mastery::handle_mastery_set(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_MASTERY_RESET => {
            crate::game_loop::clans::mastery::handle_mastery_reset(world, client_id)
        }
        exop::EX_PLEDGE_SKILL_INFO => {
            crate::game_loop::clans::mastery::handle_skill_info(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_SKILL_ACTIVATE => {
            crate::game_loop::clans::mastery::handle_skill_activate(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_ITEM_LIST => {
            crate::game_loop::clans::shop::handle_item_list(world, client_id)
        }
        exop::EX_PLEDGE_ANNOUNCE => {
            crate::game_loop::clans::announce::handle_announce(world, client_id)
        }
        exop::EX_PLEDGE_ANNOUNCE_SET => {
            crate::game_loop::clans::announce::handle_announce_set(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_ITEM_BUY => {
            crate::game_loop::clans::shop::handle_item_buy(world, client_id, ex_body)
        }
        // Clan ranks & power grades (G18 slice 3).
        exop::REQUEST_PLEDGE_POWER_GRADE_LIST => {
            crate::game_loop::clans::handle_request_pledge_power_grade_list(world, client_id)
        }
        exop::REQUEST_PLEDGE_MEMBER_POWER_INFO => {
            crate::game_loop::clans::handle_request_pledge_member_power_info(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_PLEDGE_SET_ACADEMY_MASTER => {
            crate::game_loop::clans::academy::handle_set_academy_master(world, client_id, ex_body)
        }
        exop::REQUEST_PLEDGE_SET_MEMBER_POWER_GRADE => {
            crate::game_loop::clans::handle_request_pledge_set_member_power_grade(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_PLEDGE_MEMBER_INFO => {
            crate::game_loop::clans::handle_request_pledge_member_info(world, client_id, ex_body)
        }
        exop::REQUEST_PLEDGE_REORGANIZE_MEMBER => {
            crate::game_loop::clans::handle_request_pledge_reorganize_member(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_PLEDGE_WAR_LIST => {
            crate::game_loop::clans::handle_request_pledge_war_list(world, client_id, ex_body)
        }
        exop::REQUEST_EX_PLEDGE_CREST_LARGE => {
            crate::game_loop::clans::handle_request_ex_pledge_crest_large(world, client_id, ex_body)
        }
        exop::REQUEST_EX_SET_PLEDGE_CREST_LARGE => {
            crate::game_loop::clans::handle_request_ex_set_pledge_crest_large(
                world, client_id, ex_body,
            )
        }
        // Clan recruitment registry (G18 slice 8): the board (browse/search/
        // register/detail), the applicant queue (view/accept/reject), the
        // global waiting list (browse/register), and open-joining sign-in.
        exop::REQUEST_PLEDGE_RECRUIT_INFO => {
            crate::game_loop::clans::handle_request_pledge_recruit_info(world, client_id, ex_body)
        }
        exop::REQUEST_PLEDGE_RECRUIT_BOARD_SEARCH => {
            crate::game_loop::clans::handle_request_pledge_recruit_board_search(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_PLEDGE_RECRUIT_BOARD_ACCESS => {
            crate::game_loop::clans::handle_request_pledge_recruit_board_access(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_PLEDGE_RECRUIT_BOARD_DETAIL => {
            crate::game_loop::clans::handle_request_pledge_recruit_board_detail(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_PLEDGE_WAITING_APPLY => {
            crate::game_loop::clans::handle_request_pledge_waiting_apply(world, client_id, ex_body)
        }
        exop::REQUEST_PLEDGE_WAITING_LIST => {
            crate::game_loop::clans::handle_request_pledge_waiting_list(world, client_id, ex_body)
        }
        exop::REQUEST_PLEDGE_WAITING_USER => {
            crate::game_loop::clans::handle_request_pledge_waiting_user(world, client_id, ex_body)
        }
        exop::REQUEST_PLEDGE_WAITING_USER_ACCEPT => {
            crate::game_loop::clans::handle_request_pledge_waiting_user_accept(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_PLEDGE_DRAFT_LIST_SEARCH => {
            crate::game_loop::clans::handle_request_pledge_draft_list_search(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_PLEDGE_DRAFT_LIST_APPLY => {
            crate::game_loop::clans::handle_request_pledge_draft_list_apply(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_PLEDGE_SIGN_IN_FOR_OPEN_JOINING_METHOD => {
            crate::game_loop::clans::handle_request_pledge_sign_in_for_open_joining_method(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_PLEDGE_RECRUIT_APPLY_INFO => {
            crate::game_loop::clans::handle_request_pledge_recruit_apply_info(world, client_id)
        }
        exop::REQUEST_PLEDGE_WAITING_APPLIED => {
            crate::game_loop::clans::handle_request_pledge_waiting_applied(world, client_id)
        }
        exop::REQUEST_ALL_AGIT_INFO => {
            crate::game_loop::clans::hall_auction::handle_request_all_agit_info(world, client_id)
        }
        exop::REQUEST_CLAN_ASK_JOIN_BY_NAME => {
            crate::game_loop::clans::handle_request_clan_ask_join_by_name(world, client_id, ex_body)
        }
        _ => {
            unreachable!("`on_ex_packet` routed another opcode to `dispatch_clan_siege_ex_packet`")
        }
    }
}

/// Shops, warehouses and freight, private stores, trade, crafting, multisell,
/// commission, item auctions and the manor.
fn dispatch_commerce_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        // RequestManorList (IN_GAME): `ExSendManorList.STATIC_PACKET` — every
        // castle, whether or not the manor is enabled.
        exop::REQUEST_MANOR_LIST => {
            let mut castle_ids: Vec<i32> = world.castles.iter().map(|c| c.id).collect();
            castle_ids.sort_unstable();
            if let Some(cs @ ClientSession::InGame(_)) = world.clients.get(&client_id) {
                cs.send(server_packets::ex_send_manor_list(&castle_ids));
            }
        }
        exop::SET_PRIVATE_STORE_WHOLE_MSG => {
            crate::game_loop::commerce::private_store::handle_set_whole_msg(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_BID_ITEM_AUCTION => item_auction::on_request_bid(world, client_id, ex_body),
        exop::REQUEST_INFO_ITEM_AUCTION => item_auction::on_request_info(world, client_id, ex_body),
        exop::REQUEST_COMMISSION_REGISTRABLE_ITEM_LIST => {
            crate::game_loop::commerce::commission::handle_registrable_item_list(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_COMMISSION_INFO => {
            crate::game_loop::commerce::commission::handle_info(world, client_id, ex_body)
        }
        exop::REQUEST_COMMISSION_REGISTER => {
            crate::game_loop::commerce::commission::handle_register(world, client_id, ex_body)
        }
        exop::REQUEST_COMMISSION_CANCEL => {
            crate::game_loop::commerce::commission::handle_cancel(world, client_id, ex_body)
        }
        exop::REQUEST_COMMISSION_DELETE => {
            crate::game_loop::commerce::commission::handle_delete(world, client_id, ex_body)
        }
        exop::REQUEST_COMMISSION_LIST => {
            crate::game_loop::commerce::commission::handle_list(world, client_id, ex_body)
        }
        exop::REQUEST_COMMISSION_BUY_INFO => {
            crate::game_loop::commerce::commission::handle_buy_info(world, client_id, ex_body)
        }
        exop::REQUEST_COMMISSION_BUY_ITEM => {
            crate::game_loop::commerce::commission::handle_buy_item(world, client_id, ex_body)
        }
        exop::REQUEST_COMMISSION_REGISTERED_ITEM => {
            crate::game_loop::commerce::commission::handle_registered_item(
                world, client_id, ex_body,
            )
        }
        // RequestBuySellUIClose: Java answers `sendItemList(true)`, i.e. the
        // same refresh as RequestItemList — including its
        // `isInventoryDisabled()` gate, which `handle_request_item_list`
        // applies for both.
        exop::REQUEST_BUY_SELL_UI_CLOSE => handle_request_item_list(world, client_id),
        // RequestRefundItem (IN_GAME): buy back from the sell window's refund tab.
        exop::REQUEST_REFUND_ITEM => {
            crate::game_loop::commerce::shop::handle_request_refund_item(world, client_id, ex_body)
        }
        exop::REQUEST_ITEM_AUCTION_STATUS => {
            crate::game_loop::items::item_auction::handle_request_item_auction_status(
                world, client_id,
            )
        }
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_commerce_ex_packet`"),
    }
}

/// NPC dialogs, bypasses, quests and tutorials, user commands and the community
/// board.
fn dispatch_npc_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        exop::REQUEST_CALL_TO_CHANGE_CLASS => {
            crate::game_loop::quests::dispatch::handle_request_call_to_change_class(
                world, client_id,
            );
        }
        // RequestChangeToAwakenedClass (IN_GAME): the awakening dialog's answer.
        exop::REQUEST_CHANGE_TO_AWAKENED_CLASS => {
            crate::game_loop::quests::dispatch::handle_request_change_to_awakened_class(
                world, client_id, ex_body,
            );
        }
        // `RequestSeedPhase`.
        exop::REQUEST_SEED_PHASE => {
            let state = (world.script_hooks.sod_state)(world);
            let packet = network::server_packets::ex_show_seed_map_info(state);
            crate::game_loop::helpers::send_to_client(world, client_id, packet);
        }
        exop::REQUEST_ADD_EXPAND_QUEST_ALARM => {
            let quest_id = commons::network::PacketReader::new(ex_body).read_i32();
            if let (Some(quest_id), Some(player)) = (quest_id, world.player_oid(client_id)) {
                crate::game_loop::quests::send_npc_log_list(world, client_id, player, quest_id);
            }
        }
        exop::REQUEST_RAIDBOSS_SPAWN_INFO => {
            crate::game_loop::npc::bosses::boss_respawn::handle_request_raid_boss_spawn_info(
                world, client_id, ex_body,
            )
        }
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_npc_ex_packet`"),
    }
}

/// Olympiad, Ceremony of Chaos, Block Checker, fishing and event rankings.
fn dispatch_event_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        // The Ceremony of Chaos (IN_GAME).
        exop::REQUEST_JOIN_CURIOUS_HOUSE => {
            crate::game_loop::events::ceremony_of_chaos::handle_join(world, client_id);
        }
        exop::REQUEST_CANCEL_CURIOUS_HOUSE => {
            crate::game_loop::events::ceremony_of_chaos::handle_cancel(world, client_id);
        }
        exop::REQUEST_LEAVE_CURIOUS_HOUSE => {
            crate::game_loop::events::ceremony_of_chaos::handle_leave(world, client_id);
        }
        exop::REQUEST_CURIOUS_HOUSE_HTML => {
            crate::game_loop::events::ceremony_of_chaos::handle_html(world, client_id);
        }
        // Handy's Block Checker lobby (IN_GAME).
        exop::REQUEST_EX_CUBE_GAME_CHANGE_TEAM => {
            crate::game_loop::events::block_checker::handle_change_team(world, client_id, ex_body);
        }
        exop::REQUEST_EX_CUBE_GAME_READY_ANSWER => {
            crate::game_loop::events::block_checker::handle_ready_answer(world, client_id, ex_body);
        }
        // Olympiad observer mode (G25): leave observing, or (re)open the
        // ongoing-match list. The list request/refresh just re-sends it.
        exop::REQUEST_OLYMPIAD_OBSERVER_END => {
            if let Some(ClientSession::InGame(session)) = world.clients.get(&client_id) {
                let player = session.player_object_id();
                // Java's `if player.inObserverMode()` guard.
                if crate::game_loop::olympiad::is_observing(world, player) {
                    crate::game_loop::olympiad::leave_observer(world, client_id, player);
                }
            }
        }
        exop::REQUEST_OLYMPIAD_MATCH_LIST | exop::REQUEST_EX_OLYMPIAD_MATCH_LIST_REFRESH => {
            crate::game_loop::olympiad::send_match_list(world, client_id);
        }
        // ExRequestAutoFish (IN_GAME): `readByte() != 0` starts, 0 stops.
        exop::REQUEST_EX_AUTO_FISH => {
            if let Some(ClientSession::InGame(s)) = world.clients.get(&client_id)
                && let Some(&start) = ex_body.first()
            {
                let player = s.player_object_id();
                crate::game_loop::activities::fishing::request_auto_fish(world, player, start != 0);
            }
        }
        // `BrEventRankerList` (eventId, day, ranking): Java's TODO answers
        // with a count and both scores of 0.
        exop::BR_EVENT_RANKER_LIST => {
            let mut r = commons::network::PacketReader::new(ex_body);
            if world.player_oid(client_id).is_some()
                && let (Some(event_id), Some(day), Some(_ranking)) =
                    (r.read_i32(), r.read_i32(), r.read_i32())
            {
                crate::game_loop::helpers::send_to_client(
                    world,
                    client_id,
                    server_packets::ex_br_load_event_top_rankers(event_id, day, 0, 0, 0),
                );
            }
        }
        exop::REQUEST_WRITE_HERO_WORDS => {
            crate::game_loop::olympiad::handle_request_write_hero_words(world, client_id, ex_body)
        }
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_event_ex_packet`"),
    }
}

/// GM commands, the GM list, snooping and scene playback.
fn dispatch_admin_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
    match sub {
        // EndScenePlayer / RequestExEscapeScene (IN_GAME): a cinematic ended
        // on its own, or the player pressed Esc during an escapable one
        // (`//playmovie` is the only movie route on this dist).
        exop::END_SCENE_PLAYER => {
            crate::game_loop::admin::effects::handle_end_scene_player(world, client_id, ex_body);
        }
        exop::REQUEST_EX_ESCAPE_SCENE => {
            crate::game_loop::admin::effects::handle_escape_scene(world, client_id);
        }
        _ => unreachable!("`on_ex_packet` routed another opcode to `dispatch_admin_ex_packet`"),
    }
}

/// Log an unrecognised request once per connection (see
/// [`super::probes`]). A missing session drops it: the connection is already
/// gone, so there is nothing to rate-limit and nobody to tell.
pub(crate) fn report_probe(world: &mut World, client_id: u32, probe: Probe<'_>) {
    if let Some(session) = world.clients.get_mut(&client_id) {
        session.probes_mut().report(client_id, probe);
    }
}

/// A request the server understood and refused because no honest client
/// sends it. The client chooses what it names and how often it comes, so it
/// is bounded per connection like the unknown opcodes (docs/LOGGING.md, "What
/// a client is allowed to write").
pub(crate) fn report_refused(world: &mut World, client_id: u32, kind: &'static str, detail: &str) {
    report_probe(world, client_id, Probe::Refused { kind, detail });
}

/// The `DlgAnswer` claim chain: which system does a `ConfirmDlg` answer
/// belong to? `MercTicket`'s `OnPlayerDlgAnswer` listener runs first on every
/// answer and never terminates, so a pending mercenary placement is settled
/// by whatever dialog is answered and the answer still goes on to Java's own
/// branches. Then, in order, the revive request and the message-id-matched
/// prompts (Summon Friend, the gates, `.offline`'s exit confirm), and on
/// `S1_3` the zone save and the admin command confirm.
///
/// The revive handler is tried only for the two message ids a resurrection
/// dialog goes out with, as Java's `DlgAnswer` routes `reviveAnswer`:
/// `C1_IS_ATTEMPTING_TO_RESURRECT_YOU_AND_RESTORE_YOUR_XP_S2_S3_ACCEPT` and
/// Charm of Courage's own string. The answer to any other prompt — an admin
/// confirm's `S1_3` included — does not consume a pending proposal.
fn dispatch_dlg_answer(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(answer) = cp::social::DlgAnswer::read(body) else {
        return;
    };
    let oid = match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => Some(s.player_object_id()),
        _ => None,
    };
    let revive_dialog = answer.message_id
        == server_packets::sm_ids::C1_IS_ATTEMPTING_TO_RESURRECT_YOU_AND_RESTORE_YOUR_XP_S2_S3_ACCEPT
            as i32
        || answer.message_id
            == server_packets::sm_ids::YOUR_CHARM_OF_COURAGE_IS_TRYING_TO_RESURRECT_YOU_WOULD_YOU_LIKE_TO_RESURRECT_NOW
                as i32;
    if let Some(oid) = oid {
        crate::game_loop::siege::handle_mercenary_confirm(world, oid, answer.answer == 1);
    }
    let claimed = (revive_dialog
        && oid.is_some_and(|oid| {
            crate::game_loop::death::handle_revive_answer(world, oid, answer.answer == 1)
        }))
        // Summon Friend, matched by the echoed message id as Java's
        // `DlgAnswer` does. `requester_id` is checked inside: the client
        // echoes which summoner it is answering, and a prompt must not be
        // answered into a *different* summoner's teleport.
        || (answer.message_id
            == server_packets::sm_ids::C1_WISHES_TO_SUMMON_YOU_FROM_S2_DO_YOU_ACCEPT as i32
            && oid.is_some_and(|oid| {
                crate::game_loop::skills::effects::summoning::accept_summon_request(
                    world,
                    oid,
                    answer.requester_id,
                    answer.answer == 1,
                )
            }))
        // `DoorClick`'s "Would you like to open / close the gate?", matched
        // by the echoed message id as Java's `DlgAnswer` does.
        || ((answer.message_id
            == server_packets::sm_ids::WOULD_YOU_LIKE_TO_OPEN_THE_GATE as i32
            || answer.message_id
                == server_packets::sm_ids::WOULD_YOU_LIKE_TO_CLOSE_THE_GATE as i32)
            && oid.is_some_and(|oid| {
                crate::game_loop::combat::target::doors::answer_door_request(
                    world,
                    oid,
                    answer.message_id
                        == server_packets::sm_ids::WOULD_YOU_LIKE_TO_OPEN_THE_GATE as i32,
                    answer.answer == 1,
                )
            }))
        // `.offline`'s "Do you wish to exit the game?" — matched by the
        // echoed message id, as Java's `DlgAnswer` does.
        || (answer.message_id == server_packets::sm_ids::DO_YOU_WISH_TO_EXIT_THE_GAME as i32
            && crate::game_loop::commerce::offline_trade::handle_exit_game_answer(world, client_id, answer.answer == 1))
        // `//zone_build_save`'s "Do you wish to save the zone?", claimed by
        // the pending save as Java's `removeAction(ADMIN_SAVE_ZONE)` is —
        // only on the `S1_3` dialog it went out with, and ahead of the
        // admin-command confirm, as in Java.
        || (answer.message_id == server_packets::S1_3_MESSAGE_ID
            && oid.is_some_and(|oid| {
                crate::game_loop::admin::zone_build::handle_save_answer(world, oid, client_id, answer.answer == 1)
            }));
    if !claimed {
        crate::game_loop::admin::handle_dlg_answer(world, client_id, answer);
    }
}

/// `Config.DEBUG_CLIENT_PACKETS` / `DEBUG_EX_CLIENT_PACKETS`: trace one inbound
/// packet, honouring `ExcludedPacketList`.
///
/// **One documented difference from Java, and it is visible to an operator.**
/// Java logs the packet's *class* name (`Say2`, `RequestBypassToServer`) and
/// matches `ExcludedPacketList` against that. The port has no per-packet type —
/// packets are opcodes dispatched to functions — and the two opcode tables hold
/// 514 constants between them, so a hand-written name table would be large and
/// would rot silently the first time an opcode moved. The trace therefore names
/// the **opcode**, and the exclusion list matches the same text
/// (`0x49`, `0xD0:0x005F`), case-insensitively.
///
/// Java's `else if (DEBUG_UNKNOWN_PACKETS)` is **nested inside** the trace
/// switch, so an unknown opcode is logged only while tracing is on at all —
/// which is why `DebugUnknownPackets = True` is inert on this dist. Reproduced
/// as written; the port's separate unconditional `error!` for an unhandled
/// opcode is a deliberate deviation documented on the config field.
pub(crate) fn client_packet_trace_line(
    world: &World,
    opcode: u16,
    extended: bool,
) -> Option<String> {
    let on = if extended {
        world.cfg.general.debug_ex_client_packets
    } else {
        world.cfg.general.debug_client_packets
    };
    if !on {
        return None;
    }
    let (tag, label) = if extended {
        ("[C-Ex]", format!("0xD0:0x{opcode:04X}"))
    } else {
        ("[C]", format!("0x{opcode:02X}"))
    };
    if world
        .cfg
        .general
        .excluded_packets
        .iter()
        .any(|e| e.eq_ignore_ascii_case(&label))
    {
        return None;
    }
    Some(format!("{tag} {label}"))
}

fn log_client_packet(world: &World, opcode: u16, extended: bool) {
    if let Some(line) = client_packet_trace_line(world, opcode, extended) {
        tracing::info!("{line}");
    }
}

/// `Config.DEBUG_SERVER_PACKETS`: the outbound half, same shape and same
/// opcode-instead-of-name caveat as [`log_client_packet`].
pub(crate) fn server_packet_trace_line(world: &World, opcode: u8) -> Option<String> {
    if !world.cfg.general.debug_server_packets {
        return None;
    }
    let label = format!("0x{opcode:02X}");
    if world
        .cfg
        .general
        .excluded_packets
        .iter()
        .any(|e| e.eq_ignore_ascii_case(&label))
    {
        return None;
    }
    Some(format!("[S] {label}"))
}

pub(crate) fn log_server_packet(world: &World, opcode: u8) {
    if let Some(line) = server_packet_trace_line(world, opcode) {
        tracing::info!("{line}");
    }
}
