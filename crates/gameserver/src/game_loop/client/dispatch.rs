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

pub(crate) fn on_packet(world: &mut World, client_id: u32, data: &[u8]) {
    dispatch_packet(world, client_id, data);
    // A pending request that holds an item is dropped once the item leaves the
    // bag: the bag notes the ids, and they are handled after the packet.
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
    log_client_packet(world, u16::from(opcode), false);
    if world.debug_packets {
        tracing::info!(
            "[packet-debug] client {client_id} → opcode 0x{opcode:02x} ({} B)",
            data.len()
        );
    }
    if !opcode_is_pre_game(opcode) && !is_in_game(world, client_id) {
        return;
    }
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
        cop::REQUEST_SIEGE_INFO => {}
        cop::REQUEST_PLEDGE_EXTENDED_INFO => {}
        // These pledge-war replies are dropped on purpose: no war proposal is
        // ever sent, and answering another pending request with them let a
        // member end a war.
        cop::REQUEST_REPLY_START_PLEDGE_WAR
        | cop::REQUEST_REPLY_STOP_PLEDGE_WAR
        | cop::REQUEST_REPLY_SURRENDER_PLEDGE_WAR => {}
        cop::REQUEST_BUY_SEED if world.cfg.general.allow_manor => {
            crate::game_loop::manor::handle_request_buy_seed(world, client_id, body);
        }
        cop::REQUEST_TUTORIAL_CLIENT_EVENT => {}
        cop::EX_PACKET => on_ex_packet(world, client_id, body),
        _ => report_probe(world, client_id, Probe::Opcode(opcode, body)),
    }
}

fn is_in_game(world: &World, client_id: u32) -> bool {
    matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InGame(_))
    )
}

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

/// `0xD0` ex-packet sub-opcodes that are allowed outside the in-game state.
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

#[expect(
    clippy::match_same_arms,
    reason = "each empty arm carries its own note on what Java does with the packet"
)]
pub(crate) fn on_ex_packet(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((sub, ex_body)) = cp::session::read_ex_opcode(body) else {
        return;
    };
    log_client_packet(world, sub, true);
    trace!(
        "client {client_id} → ex-opcode 0x{sub:04x} ({} B)",
        ex_body.len()
    );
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
        exop::REQUEST_KEY_MAPPING if world.cfg.character.store_ui_settings => {
            let mapping = super::settings::stored_key_mapping(world, client_id);
            if let Some(cs) = world.clients.get(&client_id)
                && matches!(cs, ClientSession::Entering(_) | ClientSession::InGame(_))
            {
                cs.send(server_packets::ex_ui_setting(&mapping));
            }
        }
        exop::REQUEST_SAVE_KEY_MAPPING if world.cfg.character.store_ui_settings => {
            super::settings::handle_save_key_mapping(world, client_id, ex_body);
        }
        exop::REQUEST_PROCURE_CROP_LIST if world.cfg.general.allow_manor => {
            crate::game_loop::manor::handle_request_procure_crop_list(world, client_id, ex_body);
        }
        exop::REQUEST_SET_SEED if world.cfg.general.allow_manor => {
            crate::game_loop::manor::handle_request_set_seed(world, client_id, ex_body);
        }
        exop::REQUEST_SET_CROP if world.cfg.general.allow_manor => {
            crate::game_loop::manor::handle_request_set_crop(world, client_id, ex_body);
        }
        exop::REQUEST_USER_BAN_INFO => {}
        exop::EX_SEND_CLIENT_INI => {}
        exop::REQUEST_CHANGE_ABILITY_POINT => {}
        exop::REQUEST_PVP_MATCH_RECORD
        | exop::REQUEST_RAID_SERVER_INFO
        | exop::REQUEST_GET_BOSS_RECORD
        | exop::REQUEST_EX_FISH_RANKING
        | exop::REQUEST_EX_CHANGE_NAME => {}
        _ => report_probe(world, client_id, Probe::ExOpcode(sub, ex_body)),
    }
}

pub(crate) fn report_probe(world: &mut World, client_id: u32, probe: Probe<'_>) {
    if let Some(session) = world.clients.get_mut(&client_id) {
        session.probes_mut().report(client_id, probe);
    }
}

pub(crate) fn report_refused(world: &mut World, client_id: u32, kind: &'static str, detail: &str) {
    report_probe(world, client_id, Probe::Refused { kind, detail });
}

/// Every `ConfirmDlg` answer comes here and each claimant tests whether it is
/// its own; a mercenary ticket placement settles on any answer and lets it pass
/// on. The revive handler takes only the two resurrection message ids, so
/// another prompt's answer does not consume a pending proposal.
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
        // The client echoes which summoner it answers, so a prompt cannot
        // teleport to a different summoner.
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
        || (answer.message_id == i32::from(server_packets::sm_ids::DO_YOU_WISH_TO_EXIT_THE_GAME)
            && crate::game_loop::commerce::offline_trade::handle_exit_game_answer(world, client_id, answer.accepted))
        // The zone save claims only its own `S1_3` dialog and must be tried
        // before the admin command confirm.
        || (answer.message_id == server_packets::S1_3_MESSAGE_ID
            && oid.is_some_and(|oid| {
                crate::game_loop::admin::zone_build::handle_save_answer(world, oid, client_id, answer.accepted)
            }));
    if !claimed {
        crate::game_loop::admin::handle_dlg_answer(world, client_id, answer);
    }
}

/// Traces one inbound packet by opcode (`0x49`, `0xD0:0x005F`), which is also
/// what the exclusion list matches.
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
