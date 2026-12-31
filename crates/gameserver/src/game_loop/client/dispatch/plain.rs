//! The per-domain dispatchers for the one-byte client opcodes.

use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::client::lobby;
use crate::game_loop::party;
use crate::game_loop::session::ClientSession;
use crate::game_loop::social::friends;
use crate::game_loop::world::World;
use network::client_packets::{self as cp, opcodes as cop};
use network::server_packets;

use crate::game_loop::client::bypass::handle_request_bypass_to_server;
use crate::game_loop::combat::death::{handle_appearing, handle_request_restart_point};
use crate::game_loop::combat::handle_attack_request;
use crate::game_loop::social::chat::{block_list, handle_say2};

use crate::game_loop::items::{
    enchant, ground_items, handle_request_item_list, handle_request_un_equip_item, handle_use_item,
};

use crate::game_loop::net::{handle_logout, handle_request_restart};

use super::dispatch_dlg_answer;
use crate::game_loop::client::shortcuts::{
    handle_request_delete_macro, handle_request_make_macro, handle_request_short_cut_del,
    handle_request_short_cut_reg,
};
use crate::game_loop::combat::target::{handle_action, handle_request_target_canceld};
use crate::game_loop::skills::acquire::handle_request_acquire_skill;
use crate::game_loop::skills::cast::handle_request_magic_skill_use;
use crate::game_loop::space::position::{
    requests::handle_move_to_location, requests::handle_validate_position,
};

/// The character lobby, entering the world, secondary password, client settings
/// and leaving.
pub(super) fn dispatch_session_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::AUTH_LOGIN => lobby::handle_auth_login(world, client_id, body),
        cop::NEW_CHARACTER => lobby::create::handle_new_character(world, client_id),
        cop::CHARACTER_CREATE => lobby::create::handle_character_create(world, client_id, body),
        cop::CHARACTER_DELETE => lobby::delete::handle_character_delete(world, client_id, body),
        cop::CHARACTER_RESTORE => lobby::delete::handle_character_restore(world, client_id, body),
        cop::CHARACTER_SELECT => lobby::select::handle_character_select(world, client_id, body),
        cop::ENTER_WORLD => {
            crate::game_loop::net::send_client_tracert(world, client_id, body);
            lobby::enter_world::handle_enter_world(world, client_id);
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
pub(super) fn dispatch_movement_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        // Boats (G24.5): board / step off a ferry — boatId + (x, y, z).
        cop::REQUEST_GET_ON_VEHICLE => {
            crate::game_loop::space::boats::handle_get_on_off_vehicle(world, client_id, body, true);
        }
        cop::REQUEST_GET_OFF_VEHICLE => {
            crate::game_loop::space::boats::handle_get_on_off_vehicle(
                world, client_id, body, false,
            );
        }
        // Boats: walk around on deck — boatId + target (x,y,z) + origin (x,y,z).
        cop::REQUEST_MOVE_TO_LOCATION_IN_VEHICLE => {
            crate::game_loop::space::boats::handle_move_in_vehicle(world, client_id, body);
        }
        cop::MOVE_TO_LOCATION => handle_move_to_location(world, client_id, body),
        cop::VALIDATE_POSITION => handle_validate_position(world, client_id, body),
        cop::CANNOT_MOVE_ANYMORE => {
            crate::game_loop::space::position::move_to::handle_cannot_move_anymore(
                world, client_id, body,
            );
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
        cop::START_ROTATING => crate::game_loop::space::position::requests::handle_start_rotating(
            world, client_id, body,
        ),
        cop::FINISH_ROTATING => {
            crate::game_loop::space::position::requests::handle_finish_rotating(
                world, client_id, body,
            );
        }
        cop::CANNOT_MOVE_ANYMORE_IN_VEHICLE => {
            crate::game_loop::space::position::move_to::handle_cannot_move_anymore_in_vehicle(
                world, client_id, body,
            );
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_movement_packet`"),
    }
}

/// Targeting, attacking, dying and restarting, and duels.
pub(super) fn dispatch_combat_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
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
pub(super) fn dispatch_skill_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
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
            crate::game_loop::skills::handle_request_magic_skill_list(world, client_id, body);
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_skill_packet`"),
    }
}

/// The inventory: using, dropping, destroying, enchanting, augmenting and the
/// other item-upgrade windows.
pub(super) fn dispatch_item_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::REQUEST_ITEM_LIST => handle_request_item_list(world, client_id),
        cop::USE_ITEM => handle_use_item(world, client_id, body),
        cop::REQUEST_UN_EQUIP_ITEM => handle_request_un_equip_item(world, client_id, body),
        cop::REQUEST_DESTROY_ITEM => {
            crate::game_loop::items::handle_request_destroy_item(world, client_id, body);
        }
        cop::REQUEST_CRYSTALLIZE_ITEM => {
            crate::game_loop::items::crystallize::handle_request_crystallize_item(
                world, client_id, body,
            );
        }
        cop::REQUEST_DROP_ITEM => ground_items::handle_request_drop_item(world, client_id, body),
        cop::REQUEST_ENCHANT_ITEM => enchant::handle_enchant(world, client_id, body),
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_item_packet`"),
    }
}

/// The character itself: shortcuts and macros, henna, beauty shop, bookmarks,
/// nickname and the other personal windows.
pub(super) fn dispatch_character_packet(
    world: &mut World,
    client_id: u32,
    opcode: u8,
    body: &[u8],
) {
    match opcode {
        cop::REQUEST_SHORT_CUT_REG => handle_request_short_cut_reg(world, client_id, body),
        cop::REQUEST_SHORT_CUT_DEL => handle_request_short_cut_del(world, client_id, body),
        cop::REQUEST_MAKE_MACRO => handle_request_make_macro(world, client_id, body),
        cop::REQUEST_DELETE_MACRO => handle_request_delete_macro(world, client_id, body),
        // RequestActionUse (IN_GAME): the action bar's non-skill buttons,
        // dispatched through `ActionData.xml`'s handler table
        // (`player_actions`) exactly as Java's `PlayerActionHandler` map is.
        cop::REQUEST_ACTION_USE => {
            crate::game_loop::client::actions::handle_request_action_use(world, client_id, body);
        }
        // RequestShowMiniMap (IN_GAME): empty body; open the world map.
        cop::REQUEST_SHOW_MINI_MAP => {
            if let Some(cs @ ClientSession::InGame(_)) = world.clients.get(&client_id) {
                cs.send(server_packets::show_mini_map(0));
            }
        }
        // Henna / dye symbols (G16).
        cop::REQUEST_HENNA_ITEM_LIST => {
            crate::game_loop::character::henna::handle_item_list(world, client_id);
        }
        cop::REQUEST_HENNA_REMOVE_LIST => {
            crate::game_loop::character::henna::handle_remove_list(world, client_id);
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
pub(super) fn dispatch_servitor_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::REQUEST_CHANGE_PET_NAME => {
            crate::game_loop::servitor::pet_name::handle_request_change_pet_name(
                world, client_id, body,
            );
        }
        cop::REQUEST_GIVE_ITEM_TO_PET => {
            crate::game_loop::servitor::handle_give_item_to_pet(world, client_id, body);
        }
        cop::REQUEST_GET_ITEM_FROM_PET => {
            crate::game_loop::servitor::handle_get_item_from_pet(world, client_id, body);
        }
        cop::REQUEST_PET_USE_ITEM => {
            crate::game_loop::servitor::handle_pet_use_item(world, client_id, body);
        }
        cop::REQUEST_PET_GET_ITEM => {
            crate::game_loop::servitor::handle_request_pet_get_item(world, client_id, body);
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_servitor_packet`"),
    }
}

/// Chat, block list, friends, contacts, party and party rooms, command
/// channels, mentoring, mail and petitions.
pub(super) fn dispatch_social_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::REQUEST_BLOCK => block_list::handle_request_block(world, client_id, body),
        cop::SAY2 => handle_say2(world, client_id, body),
        cop::REQUEST_PETITION => {
            crate::game_loop::moderation::petition::on_request_petition(world, client_id, body);
        }
        cop::REQUEST_PETITION_CANCEL => {
            crate::game_loop::moderation::petition::on_request_petition_cancel(world, client_id);
        }
        cop::REQUEST_PETITION_FEEDBACK => {
            crate::game_loop::moderation::petition::on_request_petition_feedback(
                world, client_id, body,
            );
        }
        cop::REQUEST_JOIN_PARTY => party::handle_request_join_party(world, client_id, body),
        cop::REQUEST_ANSWER_JOIN_PARTY => {
            party::handle_request_answer_join_party(world, client_id, body);
        }
        cop::REQUEST_WITH_DRAWAL_PARTY => party::handle_request_withdrawal_party(world, client_id),
        cop::REQUEST_OUST_PARTY_MEMBER => {
            party::handle_request_oust_party_member(world, client_id, body);
        }
        cop::REQUEST_PARTY_MATCH_CONFIG => {
            crate::game_loop::party::rooms::handle_request_party_match_config(
                world, client_id, body,
            );
        }
        cop::REQUEST_PARTY_MATCH_LIST => {
            crate::game_loop::party::rooms::handle_request_party_match_list(world, client_id, body);
        }
        cop::REQUEST_PARTY_MATCH_DETAIL => {
            crate::game_loop::party::rooms::handle_request_party_match_detail(
                world, client_id, body,
            );
        }
        cop::REQUEST_FRIEND_INVITE => friends::handle_request_friend_invite(world, client_id, body),
        cop::REQUEST_ANSWER_FRIEND_INVITE => {
            friends::handle_request_answer_friend_invite(world, client_id, body);
        }
        cop::REQUEST_FRIEND_LIST => friends::handle_request_friend_list(world, client_id),
        cop::REQUEST_FRIEND_DEL => friends::handle_request_friend_del(world, client_id, body),
        cop::REQUEST_SEND_FRIEND_MSG => {
            friends::handle_request_send_friend_msg(world, client_id, body);
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_social_packet`"),
    }
}

/// Clans, alliances, crests, recruitment, clan halls, sieges and fortresses.
pub(super) fn dispatch_clan_siege_packet(
    world: &mut World,
    client_id: u32,
    opcode: u8,
    body: &[u8],
) {
    match opcode {
        // RequestSiegeAttackerList / RequestSiegeDefenderList (G24): view a
        // castle's registered attackers / owner + defenders.
        cop::REQUEST_SIEGE_ATTACKER_LIST => {
            crate::game_loop::siege::handle_request_siege_attacker_list(world, client_id, body);
        }
        cop::REQUEST_SIEGE_DEFENDER_LIST => {
            crate::game_loop::siege::handle_request_siege_defender_list(world, client_id, body);
        }
        // RequestJoinSiege (G24): a clan leader registers/cancels for a siege.
        cop::REQUEST_JOIN_SIEGE => {
            crate::game_loop::siege::handle_request_join_siege(world, client_id, body);
        }
        // RequestConfirmSiegeWaitingList (G24): the owner approves/rejects a
        // pending defender clan.
        cop::REQUEST_CONFIRM_SIEGE_WAITING_LIST => {
            crate::game_loop::siege::handle_request_confirm_siege_waiting_list(
                world, client_id, body,
            );
        }
        // RequestSetCastleSiegeTime (G24): the owner picks the siege hour.
        cop::REQUEST_SET_CASTLE_SIEGE_TIME => {
            crate::game_loop::siege::handle_request_set_castle_siege_time(world, client_id, body);
        }
        cop::REQUEST_PLEDGE_INFO => {
            crate::game_loop::clans::handle_request_pledge_info(world, client_id, body);
        }
        cop::REQUEST_JOIN_PLEDGE => {
            crate::game_loop::clans::handle_request_join_pledge(world, client_id, body);
        }
        cop::REQUEST_ANSWER_JOIN_PLEDGE => {
            crate::game_loop::clans::handle_request_answer_join_pledge(world, client_id, body);
        }
        cop::REQUEST_WITHDRAWAL_PLEDGE => {
            crate::game_loop::clans::handle_request_withdrawal_pledge(world, client_id);
        }
        cop::REQUEST_OUST_PLEDGE_MEMBER => {
            crate::game_loop::clans::handle_request_oust_pledge_member(world, client_id, body);
        }
        cop::REQUEST_PLEDGE_POWER => {
            crate::game_loop::clans::handle_request_pledge_power(world, client_id, body);
        }
        cop::REQUEST_START_PLEDGE_WAR => {
            crate::game_loop::clans::handle_request_start_pledge_war(world, client_id, body);
        }
        cop::REQUEST_STOP_PLEDGE_WAR => {
            crate::game_loop::clans::handle_request_stop_pledge_war(world, client_id, body);
        }
        cop::REQUEST_SURRENDER_PLEDGE_WAR => {
            crate::game_loop::clans::handle_request_surrender_pledge_war(world, client_id, body);
        }
        cop::REQUEST_PLEDGE_MEMBER_LIST => {
            crate::game_loop::clans::handle_request_pledge_member_list(world, client_id);
        }
        cop::REQUEST_GIVE_NICK_NAME => {
            crate::game_loop::clans::handle_request_give_nick_name(world, client_id, body);
        }
        cop::REQUEST_ALLY_INFO => {
            crate::game_loop::clans::handle_request_ally_info(world, client_id);
        }
        cop::REQUEST_SET_PLEDGE_CREST => {
            crate::game_loop::clans::handle_request_set_pledge_crest(world, client_id, body);
        }
        cop::REQUEST_PLEDGE_CREST => {
            crate::game_loop::clans::handle_request_pledge_crest(world, client_id, body);
        }
        cop::REQUEST_SET_ALLY_CREST => {
            crate::game_loop::clans::handle_request_set_ally_crest(world, client_id, body);
        }
        cop::REQUEST_ALLY_CREST => {
            crate::game_loop::clans::handle_request_ally_crest(world, client_id, body);
        }
        cop::REQUEST_JOIN_ALLY => {
            crate::game_loop::clans::handle_request_join_ally(world, client_id, body);
        }
        cop::REQUEST_ANSWER_JOIN_ALLY => {
            crate::game_loop::clans::handle_request_answer_join_ally(world, client_id, body);
        }
        cop::ALLY_LEAVE => crate::game_loop::clans::handle_ally_leave(world, client_id),
        cop::ALLY_DISMISS => crate::game_loop::clans::handle_ally_dismiss(world, client_id, body),
        cop::REQUEST_DISMISS_ALLY => {
            crate::game_loop::clans::handle_request_dismiss_ally(world, client_id);
        }
        _ => {
            unreachable!("`dispatch_packet` routed another opcode to `dispatch_clan_siege_packet`")
        }
    }
}

/// Shops, warehouses and freight, private stores, trade, crafting, multisell,
/// commission, item auctions and the manor.
pub(super) fn dispatch_commerce_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
    match opcode {
        cop::REQUEST_PACKAGE_SENDABLE_ITEM_LIST => {
            crate::game_loop::commerce::warehouse::handle_package_sendable_list(
                world, client_id, body,
            );
        }
        cop::REQUEST_PACKAGE_SEND => {
            crate::game_loop::commerce::warehouse::handle_package_send(world, client_id, body);
        }
        cop::SEND_WARE_HOUSE_DEPOSIT_LIST => {
            crate::game_loop::commerce::warehouse::handle_deposit(world, client_id, body);
        }
        cop::SEND_WARE_HOUSE_WITH_DRAW_LIST => {
            crate::game_loop::commerce::warehouse::handle_withdraw(world, client_id, body);
        }
        cop::REQUEST_BUY_ITEM => {
            crate::game_loop::commerce::shop::handle_request_buy_item(world, client_id, body);
        }
        cop::REQUEST_SELL_ITEM => {
            crate::game_loop::commerce::shop::handle_request_sell_item(world, client_id, body);
        }
        cop::MULTI_SELL_CHOOSE => {
            crate::game_loop::commerce::multisell::handle_multi_sell_choose(world, client_id, body);
        }
        cop::REQUEST_PRIVATE_STORE_MANAGE_SELL => {
            crate::game_loop::commerce::private_store::sell::handle_manage_sell(world, client_id);
        }
        cop::SET_PRIVATE_STORE_LIST_SELL => {
            crate::game_loop::commerce::private_store::sell::handle_set_list(
                world, client_id, body,
            );
        }
        cop::REQUEST_PRIVATE_STORE_QUIT_SELL => {
            crate::game_loop::commerce::private_store::handle_quit(world, client_id);
        }
        cop::REQUEST_PRIVATE_STORE_BUY => {
            crate::game_loop::commerce::private_store::sell::handle_buy(world, client_id, body);
        }
        // The buy-store half (G15's deferred sibling, landed with the
        // remaining-ports audit's row 6).
        cop::REQUEST_PRIVATE_STORE_MANAGE_BUY => {
            crate::game_loop::commerce::private_store::buy::open_manage_buy(world, client_id);
        }
        cop::SET_PRIVATE_STORE_LIST_BUY => {
            crate::game_loop::commerce::private_store::buy::handle_set_list_buy(
                world, client_id, body,
            );
        }
        cop::REQUEST_PRIVATE_STORE_QUIT_BUY => {
            crate::game_loop::commerce::private_store::handle_quit(world, client_id);
        }
        cop::REQUEST_PRIVATE_STORE_SELL => {
            crate::game_loop::commerce::private_store::buy::handle_store_sell(
                world, client_id, body,
            );
        }
        // Store titles, both kinds.
        cop::SET_PRIVATE_STORE_MSG_SELL => {
            crate::game_loop::commerce::private_store::handle_set_msg(
                world, client_id, body, false,
            );
        }
        cop::SET_PRIVATE_STORE_MSG_BUY => {
            crate::game_loop::commerce::private_store::handle_set_msg(world, client_id, body, true);
        }
        cop::TRADE_REQUEST => {
            crate::game_loop::commerce::trade::handle_request(world, client_id, body);
        }
        cop::ANSWER_TRADE_REQUEST => {
            crate::game_loop::commerce::trade::handle_answer(world, client_id, body);
        }
        cop::ADD_TRADE_ITEM => {
            crate::game_loop::commerce::trade::handle_add_item(world, client_id, body);
        }
        cop::TRADE_DONE => crate::game_loop::commerce::trade::handle_done(world, client_id, body),
        cop::REQUEST_PREVIEW_ITEM => {
            crate::game_loop::commerce::shop::handle_request_preview_item(world, client_id, body);
        }
        cop::REQUEST_RECIPE_SHOP_MANAGE_PREV => {
            crate::game_loop::commerce::crafting::handle_request_recipe_shop_manage_prev(
                world, client_id,
            );
        }
        // RequestRecipeBookOpen (IN_GAME): the "Common Craft" / "Dwarven Craft"
        // action. Body is one int (`0` = dwarven).
        cop::REQUEST_RECIPE_BOOK_OPEN => {
            let is_dwarven = body
                .get(..4)
                .is_none_or(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) == 0);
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
            crate::game_loop::commerce::crafting::open_manage(world, client_id);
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
            crate::game_loop::commerce::crafting::handle_manage_quit(world, client_id);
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
pub(super) fn dispatch_npc_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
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
            crate::game_loop::client::user_commands::handle_bypass_user_cmd(world, client_id, body);
        }
        // DlgAnswer (IN_GAME): reply to a ConfirmDlg. Several flows share the
        // packet — a resurrection proposal, a Summon Friend prompt, `.offline`
        // and the admin confirm — so each claimant reports whether the reply
        // was its own and the admin handler takes what is left.
        cop::DLG_ANSWER => dispatch_dlg_answer(world, client_id, body),
        cop::REQUEST_QUEST_LIST => {
            crate::game_loop::quests::handle_request_quest_list(world, client_id);
        }
        cop::REQUEST_QUEST_ABORT => {
            crate::game_loop::quests::handle_request_quest_abort(world, client_id, body);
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
        cop::REQUEST_LINK_HTML => {
            crate::game_loop::client::bypass::handle_request_link_html(world, client_id, body);
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_npc_packet`"),
    }
}

/// GM commands, the GM list, snooping and scene playback.
pub(super) fn dispatch_admin_packet(world: &mut World, client_id: u32, opcode: u8, body: &[u8]) {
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
            crate::game_loop::social::chat::snoop::handle_snoop_quit(world, client_id, body);
        }
        cop::REQUEST_GM_COMMAND => {
            crate::game_loop::admin::gm_panel::handle_request_gm_command(world, client_id, body);
        }
        _ => unreachable!("`dispatch_packet` routed another opcode to `dispatch_admin_packet`"),
    }
}
