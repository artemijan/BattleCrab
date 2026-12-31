//! Opcode dispatch: route an inbound client packet (or `0xD0` ex-packet) to
//! its handler — the Rust face of Java's one-class-per-packet
//! `network/clientpackets` registry. Handlers small enough not to warrant a
//! module of their own live inline here.

use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use network::client_packets::{self as cp, ex_opcodes as exop, opcodes as cop};
use network::server_packets;
use tracing::trace;

use super::flood;
use super::probes::Probe;

mod ex;
mod plain;

use ex::{
    dispatch_admin_ex_packet, dispatch_character_ex_packet, dispatch_clan_siege_ex_packet,
    dispatch_combat_ex_packet, dispatch_commerce_ex_packet, dispatch_event_ex_packet,
    dispatch_item_ex_packet, dispatch_movement_ex_packet, dispatch_npc_ex_packet,
    dispatch_session_ex_packet, dispatch_skill_ex_packet, dispatch_social_ex_packet,
};
use plain::{
    dispatch_admin_packet, dispatch_character_packet, dispatch_clan_siege_packet,
    dispatch_combat_packet, dispatch_commerce_packet, dispatch_item_packet,
    dispatch_movement_packet, dispatch_npc_packet, dispatch_servitor_packet,
    dispatch_session_packet, dispatch_skill_packet, dispatch_social_packet,
};

/// Dispatch one decrypted client packet body (opcode + payload) on the game
/// thread, gated by the client's session state (Java's per-`ConnectionState`
/// validity).
pub(crate) fn on_packet(world: &mut World, client_id: u32, data: &[u8]) {
    dispatch_packet(world, client_id, data);
    // Java drops a request the moment an item it holds leaves the bag; the
    // bag notes the ids and the requests go once the packet is handled.
    if let Some(player) = world.player_oid(client_id) {
        crate::game_loop::items::item_lock::drop_requests_of_removed(world, player);
    }
}

#[expect(
    clippy::match_same_arms,
    reason = "each empty arm carries its own note on what Java does with the packet"
)]
fn dispatch_packet(world: &mut World, client_id: u32, data: &[u8]) {
    let Some(&opcode) = data.first() else { return };
    let body = &data[1..];
    trace!(
        "client {client_id} → opcode 0x{opcode:02x} ({} B)",
        data.len()
    );
    // `ClientPackets.newPacket`'s `Config.DEBUG_CLIENT_PACKETS` trace — the
    // opcode stands in for Java's packet class name, see `log_client_packet`.
    log_client_packet(world, u16::from(opcode), false);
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
            dispatch_movement_packet(world, client_id, opcode, body);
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
            dispatch_commerce_packet(world, client_id, opcode, body);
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
            crate::game_loop::manor::handle_request_buy_seed(world, client_id, body);
        }
        cop::REQUEST_TUTORIAL_CLIENT_EVENT => {}
        cop::EX_PACKET => on_ex_packet(world, client_id, body),
        // No arm claims it. Every opcode this chronicle defines has one, so
        // this is a client sending something else — bounded and warned rather
        // than logged per packet at `error!`, see `probes`.
        _ => report_probe(world, client_id, Probe::Opcode(opcode, body)),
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
#[expect(
    clippy::match_same_arms,
    reason = "each empty arm carries its own note on what Java does with the packet"
)]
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
            dispatch_movement_ex_packet(world, client_id, sub, ex_body);
        }
        exop::REQUEST_DUEL_START
        | exop::REQUEST_DUEL_ANSWER_START
        | exop::REQUEST_DUEL_SURRENDER
        | exop::REQUEST_TARGET_ACTION_MENU => {
            dispatch_combat_ex_packet(world, client_id, sub, ex_body);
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
            dispatch_item_ex_packet(world, client_id, sub, ex_body);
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
            dispatch_character_ex_packet(world, client_id, sub, ex_body);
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
            dispatch_social_ex_packet(world, client_id, sub, ex_body);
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
            dispatch_clan_siege_ex_packet(world, client_id, sub, ex_body);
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
            dispatch_commerce_ex_packet(world, client_id, sub, ex_body);
        }
        exop::REQUEST_CALL_TO_CHANGE_CLASS
        | exop::REQUEST_CHANGE_TO_AWAKENED_CLASS
        | exop::REQUEST_SEED_PHASE
        | exop::REQUEST_ADD_EXPAND_QUEST_ALARM
        | exop::REQUEST_RAIDBOSS_SPAWN_INFO => {
            dispatch_npc_ex_packet(world, client_id, sub, ex_body);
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
            dispatch_event_ex_packet(world, client_id, sub, ex_body);
        }
        exop::END_SCENE_PLAYER | exop::REQUEST_EX_ESCAPE_SCENE => {
            dispatch_admin_ex_packet(world, client_id, sub, ex_body);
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
            super::settings::handle_save_key_mapping(world, client_id, ex_body);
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
        == i32::from(server_packets::sm_ids::C1_IS_ATTEMPTING_TO_RESURRECT_YOU_AND_RESTORE_YOUR_XP_S2_S3_ACCEPT)
        || answer.message_id
            == i32::from(server_packets::sm_ids::YOUR_CHARM_OF_COURAGE_IS_TRYING_TO_RESURRECT_YOU_WOULD_YOU_LIKE_TO_RESURRECT_NOW);
    if let Some(oid) = oid {
        crate::game_loop::siege::handle_mercenary_confirm(world, oid, answer.accepted);
    }
    let claimed = (revive_dialog
        && oid.is_some_and(|oid| {
            crate::game_loop::death::handle_revive_answer(world, oid, answer.accepted)
        }))
        // Summon Friend, matched by the echoed message id as Java's
        // `DlgAnswer` does. `requester_id` is checked inside: the client
        // echoes which summoner it is answering, and a prompt must not be
        // answered into a *different* summoner's teleport.
        || (answer.message_id
            == i32::from(server_packets::sm_ids::C1_WISHES_TO_SUMMON_YOU_FROM_S2_DO_YOU_ACCEPT)
            && oid.is_some_and(|oid| {
                crate::game_loop::skills::effects::summoning::accept_summon_request(
                    world,
                    oid,
                    answer.requester_id,
                    answer.accepted,
                )
            }))
        // `DoorClick`'s "Would you like to open / close the gate?", matched
        // by the echoed message id as Java's `DlgAnswer` does.
        || ((answer.message_id
            == i32::from(server_packets::sm_ids::WOULD_YOU_LIKE_TO_OPEN_THE_GATE)
            || answer.message_id
                == i32::from(server_packets::sm_ids::WOULD_YOU_LIKE_TO_CLOSE_THE_GATE))
            && oid.is_some_and(|oid| {
                crate::game_loop::combat::target::doors::answer_door_request(
                    world,
                    oid,
                    answer.message_id
                        == i32::from(server_packets::sm_ids::WOULD_YOU_LIKE_TO_OPEN_THE_GATE),
                    answer.accepted,
                )
            }))
        // `.offline`'s "Do you wish to exit the game?" — matched by the
        // echoed message id, as Java's `DlgAnswer` does.
        || (answer.message_id == i32::from(server_packets::sm_ids::DO_YOU_WISH_TO_EXIT_THE_GAME)
            && crate::game_loop::commerce::offline_trade::handle_exit_game_answer(world, client_id, answer.accepted))
        // `//zone_build_save`'s "Do you wish to save the zone?", claimed by
        // the pending save as Java's `removeAction(ADMIN_SAVE_ZONE)` is —
        // only on the `S1_3` dialog it went out with, and ahead of the
        // admin-command confirm, as in Java.
        || (answer.message_id == server_packets::S1_3_MESSAGE_ID
            && oid.is_some_and(|oid| {
                crate::game_loop::admin::zone_build::handle_save_answer(world, oid, client_id, answer.accepted)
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
