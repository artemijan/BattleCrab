//! The per-domain dispatchers for the `0xD0` ex-packet sub-opcodes.

use crate::game_loop::client::lobby;
use crate::game_loop::party;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use network::client_packets::{self as cp, ex_opcodes as exop};
use network::server_packets;

use crate::game_loop::combat::duel;

use crate::game_loop::items::{
    augment, enchant, handle_request_item_list, handle_request_save_inventory_order, item_auction,
};

use crate::game_loop::skills::ability;
use crate::game_loop::skills::handle_request_dispel;
use crate::game_loop::space::position::{
    requests::handle_ex_send_selected_quest_zone_id, requests::handle_request_stop_move,
};

/// The character lobby, entering the world, secondary password, client settings
/// and leaving.
pub(super) fn dispatch_session_ex_packet(
    world: &mut World,
    client_id: u32,
    sub: u16,
    ex_body: &[u8],
) {
    match sub {
        exop::REQUEST_CHARACTER_NAME_CREATABLE => {
            lobby::create::handle_request_character_name_creatable(world, client_id, ex_body)
        }
        exop::REQUEST_EX_2ND_PASSWORD_CHECK => {
            crate::game_loop::client::secondary_auth::handle_check(world, client_id)
        }
        exop::REQUEST_EX_2ND_PASSWORD_VERIFY => {
            crate::game_loop::client::secondary_auth::handle_verify(world, client_id, ex_body)
        }
        exop::REQUEST_EX_2ND_PASSWORD_REQ => {
            crate::game_loop::client::secondary_auth::handle_req(world, client_id, ex_body)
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
pub(super) fn dispatch_movement_ex_packet(
    world: &mut World,
    client_id: u32,
    sub: u16,
    ex_body: &[u8],
) {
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
pub(super) fn dispatch_combat_ex_packet(
    world: &mut World,
    client_id: u32,
    sub: u16,
    ex_body: &[u8],
) {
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
pub(super) fn dispatch_skill_ex_packet(
    world: &mut World,
    client_id: u32,
    sub: u16,
    ex_body: &[u8],
) {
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
pub(super) fn dispatch_item_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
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
pub(super) fn dispatch_character_ex_packet(
    world: &mut World,
    client_id: u32,
    sub: u16,
    ex_body: &[u8],
) {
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
pub(super) fn dispatch_social_ex_packet(
    world: &mut World,
    client_id: u32,
    sub: u16,
    ex_body: &[u8],
) {
    match sub {
        // RequestExRqItemLink (IN_GAME): the "?" on a shift-clicked item link
        // in chat was clicked; answer with that item's row.
        exop::REQUEST_EX_RQ_ITEM_LINK => {
            crate::game_loop::social::chat::item_link::handle_request_item_link(
                world, client_id, ex_body,
            )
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
pub(super) fn dispatch_clan_siege_ex_packet(
    world: &mut World,
    client_id: u32,
    sub: u16,
    ex_body: &[u8],
) {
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
pub(super) fn dispatch_commerce_ex_packet(
    world: &mut World,
    client_id: u32,
    sub: u16,
    ex_body: &[u8],
) {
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
pub(super) fn dispatch_npc_ex_packet(world: &mut World, client_id: u32, sub: u16, ex_body: &[u8]) {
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
pub(super) fn dispatch_event_ex_packet(
    world: &mut World,
    client_id: u32,
    sub: u16,
    ex_body: &[u8],
) {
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
pub(super) fn dispatch_admin_ex_packet(
    world: &mut World,
    client_id: u32,
    sub: u16,
    ex_body: &[u8],
) {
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
