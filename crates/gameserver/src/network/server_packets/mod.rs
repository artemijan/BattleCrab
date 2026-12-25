//! Outbound (server → client) packets. Ported 1:1 from
//! `gameserver/network/serverpackets`. Each builder returns the serialized body
//! (opcode + payload, unencrypted); the connection task encrypts and frames it.
//!
//! G1 covers only `KeyPacket`; the rest arrive with their milestones.
//!
//! The builders are split into per-domain submodules but flattened back into
//! this module via glob re-exports, so every call site keeps referring to them
//! as `server_packets::<name>` regardless of which file they live in.

pub mod opcodes;

mod alchemy;
mod appearance;
mod attribute;
mod beauty;
mod char_info;
mod chat;
mod clan;
mod combat;
mod command_channel;
mod commission;
mod community_board;
mod compound;
mod door;
mod effect;
mod enchant;
mod ensoul;
mod faction;
mod fishing;
mod friend;
mod games;
mod gm_view;
mod ground_item;
mod henna;
mod lobby;
mod mail;
mod manor;
mod mentoring;
mod monster_book;
mod movement;
mod multisell;
mod npc;
mod olympiad;
mod party;
mod party_room;
mod player_trade;
mod private_store;
mod quest;
mod recipe;
mod residence;
mod shortcut;
mod siege;
mod skill;
mod status;
mod system_message;
mod target;
mod training;
mod variation;
mod vehicle;
mod warehouse;

pub use alchemy::{CubeOutcome, CubeShare, ex_alchemy_conversion, ex_try_mix_cube};
pub use appearance::{
    SHAPE_SHIFTING_CLOSE, SHAPE_SHIFTING_FAILED, SHAPE_SHIFTING_SUCCESS,
    ex_choose_shape_shifting_item, ex_put_shape_shifting_extraction_item_result,
    ex_put_shape_shifting_target_item_result, ex_shape_shifting_result,
};
pub use attribute::{
    ex_attribute_enchant_result, ex_base_attribute_cancel_result, ex_change_attribute_fail,
    ex_change_attribute_info, ex_change_attribute_item_list, ex_change_attribute_ok,
    ex_choose_inventory_attribute_item, ex_show_base_attribute_cancel_window,
};
pub use beauty::{
    BEAUTY_CHANGE, BEAUTY_FAILURE, BEAUTY_MODIFY_APPEARANCE, BEAUTY_RESTORE,
    BEAUTY_RESTORE_APPEARANCE, BEAUTY_SHOW_FACESHAPE, BEAUTY_SHOW_HAIRSTYLE, BEAUTY_SUCCESS,
    ex_beauty_item_list, ex_response_beauty_list, ex_response_beauty_regist_reset,
    ex_response_reset_list, ex_show_beauty_menu,
};
pub use char_info::{
    CHAR_INFO_PAPERDOLL_ORDER_VISUAL_ID, CharInfoState, char_info, delete_object,
    ex_new_skill_to_learn_by_level_up, ex_vote_system_info, fake_player_info,
};
pub use chat::{
    creature_say, creature_say_npc_string, creature_say_system, ex_world_chat_cnt, petition_vote,
    snoop,
};
pub use clan::{
    PledgeStanding, alliance_info, ally_crest, ask_join_ally, ask_join_pledge, ex_pledge_announce,
    ex_pledge_contribution_info, ex_pledge_contribution_rank, ex_pledge_count,
    ex_pledge_draft_list_search, ex_pledge_emblem, ex_pledge_item_buy, ex_pledge_item_list,
    ex_pledge_mastery_info, ex_pledge_mission_info, ex_pledge_mission_reward_count,
    ex_pledge_recruit_apply_info, ex_pledge_recruit_board_detail, ex_pledge_recruit_board_search,
    ex_pledge_recruit_info, ex_pledge_show_info_update, ex_pledge_skill_info,
    ex_pledge_waiting_list, ex_pledge_waiting_list_alarm, ex_pledge_waiting_list_applied,
    ex_pledge_waiting_user, gm_view_pledge_info, join_pledge, manage_pledge_power, pledge_crest,
    pledge_info, pledge_power_grade_list, pledge_receive_member_info, pledge_receive_power_info,
    pledge_receive_sub_pledge_created, pledge_receive_war_list, pledge_show_info_update,
    pledge_show_member_list_add, pledge_show_member_list_all, pledge_show_member_list_delete,
    pledge_show_member_list_delete_all, pledge_show_member_list_send_all,
    pledge_show_member_list_update, pledge_skill_list, pledge_skill_list_add, surrender_pledge_war,
};
pub use combat::{
    AttackHit, DieOptions, SOCIAL_ACTION_LEVEL_UP, attack, auto_attack_start, auto_attack_stop,
    chair_sit, change_wait_type, dice, die, ex_ask_couple_action, ex_duel_ask_start, ex_duel_end,
    ex_duel_ready, ex_duel_start, ex_duel_update_user_info, ex_magic_attack_info, ex_rotation,
    magic_attack_info, revive, social_action, wait_type,
};
pub use command_channel::{
    MpccRoomListView, MpccRoomMemberView, PartyMemberInfoView, ex_ask_join_mpcc, ex_close_mpcc,
    ex_dissmiss_mpcc_room, ex_list_mpcc_waiting, ex_manage_mpcc_room_member,
    ex_mpcc_party_info_update, ex_mpcc_partymaster_list, ex_mpcc_room_info, ex_mpcc_room_member,
    ex_mpcc_show_party_member_info, ex_multi_party_command_channel_info, ex_open_mpcc,
};
pub use commission::{
    COMMISSION_LIST_AUCTIONS, COMMISSION_LIST_ITEM_DOES_NOT_EXIST, COMMISSION_LIST_PLAYER_AUCTIONS,
    COMMISSION_LIST_PLAYER_AUCTIONS_EMPTY, CommissionLine, ex_close_commission,
    ex_response_commission_buy_info, ex_response_commission_buy_item,
    ex_response_commission_delete, ex_response_commission_info, ex_response_commission_item_list,
    ex_response_commission_list, ex_response_commission_register, ex_show_commission,
};
pub use community_board::{radar_control, show_board, show_board_hide};
pub use compound::{ex_compound_bare, ex_enchant_fail, ex_enchant_sucess};
pub use door::{
    DoorSiege, door_status_update, ex_colosseum_fence_info, show_town_map, static_object_info,
    static_object_info_door,
};
pub use effect::{
    MatchTeam, PVP_MATCH_FINISH, PVP_MATCH_INITIALIZE, PVP_MATCH_UPDATE, earthquake,
    ex_br_broadcast_event_state, ex_change_client_effect_info, ex_pvp_match_cc_my_record,
    ex_pvp_match_cc_record, ex_pvp_match_cc_retire, ex_pvp_match_record, ex_pvp_match_user_die,
    ex_red_sky, ex_show_screen_message, ex_show_screen_message_npc_string,
    ex_show_screen_message_npc_string_effect, ex_show_screen_message_styled, magic_skill_use_raw,
    magic_skill_use_with_action, sun_rise, sun_set,
};
pub use enchant::{
    choose_inventory_item, enchant_result, ex_put_enchant_scroll_item_result,
    ex_put_enchant_support_item_result, ex_put_enchant_target_item_result,
    ex_remove_enchant_support_item_result,
};
pub use ensoul::{
    ex_ensoul_extraction_result, ex_ensoul_result, ex_show_ensoul_extraction_window,
    ex_show_ensoul_window,
};
pub use faction::ex_faction_info;
pub use fishing::{ex_auto_fish_available, ex_fishing_end, ex_fishing_start, ex_user_info_fishing};
pub use friend::{
    FriendDetail, FriendEntry, block_list, ex_confirm_adding_contact, ex_friend_detail_info,
    ex_show_contact_list, friend_add_request, friend_add_request_result, friend_list,
    friend_remove, friend_status, friend_status_mode, l2_friend_list, l2_friend_say,
};
pub use games::{
    CuriousMember, ex_br_load_event_top_rankers, ex_cube_game_add_player,
    ex_cube_game_change_points, ex_cube_game_change_team, ex_cube_game_change_time_to_start,
    ex_cube_game_close_ui, ex_cube_game_end, ex_cube_game_extended_change_points,
    ex_cube_game_remove_player, ex_cube_game_request_ready, ex_cube_game_team_list,
    ex_curious_house_enter, ex_curious_house_leave, ex_curious_house_member_list,
    ex_curious_house_member_update, ex_curious_house_observe_mode, ex_curious_house_remain_time,
    ex_curious_house_result, ex_curious_house_state, ex_cursed_weapon_list,
    ex_cursed_weapon_location, mon_race_info,
};
pub use gm_view::{
    gm_henna_info, gm_view_character_info, gm_view_quest_info, gm_view_skill_info,
    gm_view_warehouse_withdraw_list,
};
pub use ground_item::{GroundItemView, drop_item, get_item, spawn_item};
pub use henna::{
    HENNA_STAT_ORDER, HennaLine, HennaRemoveLine, HennaStatWire, StatPreview, henna_equip_list,
    henna_info, henna_item_draw_info, henna_item_remove_info, henna_remove_list,
};
pub use lobby::{
    CharSelectCtx, char_create_fail, char_create_ok, char_delete_fail, char_delete_success,
    char_selected, char_selection_info, ex_2nd_password_ack, ex_2nd_password_check,
    ex_2nd_password_verify, ex_is_char_name_creatable, key_packet, leave_world, login_fail,
    login_success, net_ping, new_character_success, restart_response, server_close,
};
pub use mail::{
    MESSAGE_FEE, MESSAGE_FEE_PER_SLOT, MailListView, ex_change_post_state, ex_notice_post_arrived,
    ex_notice_post_sent, ex_reply_post_item_list, ex_reply_received_post, ex_reply_sent_post,
    ex_show_received_post_list, ex_show_sent_post_list, ex_unread_mail_count,
};
pub use manor::{
    CropInfoEntry, CropSettingEntry, ManorDefaultEntry, SeedForSale, SeedInfoEntry,
    SeedSettingEntry, SellCropEntry, buy_list_seed, compass_zone, ex_auto_soul_shot,
    ex_pccafe_point_info, ex_pccafe_point_info_empty, ex_send_manor_list, ex_set_compass_zone_code,
    ex_show_crop_info, ex_show_crop_setting, ex_show_manor_default_info,
    ex_show_procure_crop_detail, ex_show_seed_info, ex_show_seed_setting, ex_show_sell_crop_list,
    ex_ui_setting, show_calculator, show_mini_map, show_xmas_seal,
};
pub use mentoring::{MentorListRow, ex_mentor_add, ex_mentor_list, list_mentee_waiting};
pub use monster_book::{ex_monster_book, ex_monster_book_open_result};
pub use movement::{
    PrimitivePoint, SAYUNE_MULTI_WAY_LOC, SAYUNE_ONE_WAY_LOC, SAYUNE_START_LOC, action_failed,
    action_failed_bar, change_move_type, ex_fly_move, ex_fly_move_broadcast,
    ex_notify_fly_move_start, ex_server_primitive, ex_server_primitive_with_points,
    ex_teleport_to_location_activate, fly_to_location, fly_to_location_timed, move_to_location,
    move_to_pawn, observation_mode, observation_return, ride, start_rotation, stop_move,
    stop_rotation, teleport_to_location, validate_location,
};
pub use multisell::{NO_ATTRIBUTES, ex_multi_sell_result, multi_sell_list};
pub use npc::{
    PetStatusView, ex_party_pet_window_add, ex_party_pet_window_delete, ex_party_pet_window_update,
    pet_delete, pet_status_show, pet_status_update,
};
pub use npc::{
    SummonInfoView, ex_change_nickname_ncolor, ex_get_crystalizing_estimation,
    ex_get_premium_item_list, ex_notify_premium_item, ex_raid_boss_spawn_info, nickname_changed,
    npc_html_message, npc_html_message_item, npc_info, npc_say, npc_say_param, npc_say_param_typed,
    npc_say_params, npc_say_text, npc_say_typed, npc_title, pet_item_list, set_summon_remain_time,
    shop_preview_info, special_camera, summon_info,
};
pub use npc::{npc_info_abnormal_visual_effect, server_object_info};
pub use olympiad::{
    HeroListRow, OlympiadMatchRow, OlympiadResultRow, ex_hero_list, ex_olympiad_match_end,
    ex_olympiad_match_list, ex_olympiad_match_result, ex_olympiad_mode, ex_olympiad_spelled_info,
    ex_olympiad_user_info,
};
pub use party::{
    PartyMemberView, PartySummonView, ask_join_party, ex_ask_modify_party_looting,
    ex_divide_adena_cancel, ex_divide_adena_done, ex_divide_adena_start, ex_inzone_waiting,
    ex_party_matching_room_history, ex_set_party_looting, ex_tactical_sign, join_party,
    party_member_position, party_small_window_add, party_small_window_all,
    party_small_window_delete, party_small_window_delete_all, party_small_window_update,
    party_spelled, party_window_flags,
};
pub use party_room::{
    ROOMS_PER_PAGE, RoomListView, RoomMemberView, WaitingPlayerView, ex_ask_join_party_room,
    ex_close_party_room, ex_list_party_matching_waiting_room, ex_party_room_member,
    list_party_waiting, party_room_info,
};
pub use player_trade::{
    TRADE_MASK_GM, send_trade_request, trade_add, trade_done, trade_other_done, trade_start,
    trade_update,
};
pub use private_store::{
    StoreLine, ex_private_store_buying_result, ex_private_store_selling_result,
    ex_private_store_whole_msg, list_buy, list_sell, manage_list_buy, manage_list_sell, msg_buy,
    msg_sell,
};
pub use quest::{
    ex_call_to_change_class, ex_change_to_awakened_class, ex_npc_quest_html_message,
    ex_quest_npc_log_list, ex_send_ui_event, ex_send_ui_event_of_type, ex_show_channeling_effect,
    ex_show_quest_info, ex_show_quest_mark, ex_show_seed_map_info, ex_show_usm,
    ex_tutorial_show_id, play_music, play_npc_voice, play_ship_sound, play_sound, play_sound_at,
    play_tutorial_voice, play_voice, quest_sounds, tutorial_close_html, tutorial_show_client_page,
    tutorial_show_html, tutorial_show_question_mark,
};
pub use recipe::{
    recipe_book_item_list, recipe_item_make_info, recipe_shop_item_info, recipe_shop_manage_list,
    recipe_shop_msg, recipe_shop_sell_list,
};
pub use residence::{
    agit_deco_info, ex_item_auction_status, ex_show_agit_info, ex_show_castle_info,
    ex_show_fortress_info, ex_show_fortress_map_info, ex_show_fortress_siege_info,
};
pub use shortcut::{send_all_macros, send_macro_list, shortcut_init, shortcut_register};
pub use siege::ex_castle_state;
pub use siege::{
    AttackerEntry, DefenderEntry, siege_attacker_list, siege_defender_list, siege_info,
};
pub use skill::{
    acquire_skill_done, acquire_skill_info, ex_acquirable_skill_list_by_class,
    ex_acquire_ap_skill_list, ex_acquire_skill_info, ex_alchemy_skill_list, ex_alter_skill_request,
    ex_ap_list_wnd, ex_spawn_emitter, ex_use_shared_group_item, magic_skill_canceld,
    magic_skill_launched, magic_skill_use, setup_gauge, setup_gauge_range,
    short_buff_status_update, skill_cool_time,
};
pub use status::{
    Relation, ex_br_premium_state, ex_regen_max, relation_changed, relation_changed_multi,
    status_update, status_update_type,
};
pub use system_message::{
    S1_3_MESSAGE_ID, SmParam, confirm_dlg, confirm_dlg_text, confirm_dlg_with, obtained_item_sm,
    sm_ids, system_message, system_message_with,
};
pub use target::{my_target_selected, target_selected, target_unselected};
pub use training::{ex_training_zone_admission, ex_training_zone_leaving};
pub use variation::{
    ex_put_commission_result_for_variation_make, ex_put_intensive_result_for_variation_make,
    ex_put_item_result_for_variation_cancel, ex_put_item_result_for_variation_make,
    ex_show_variation_cancel_window, ex_show_variation_make_window, ex_variation_cancel_result,
    ex_variation_result,
};
pub use vehicle::{
    ex_air_ship_info, ex_air_ship_teleport_list, ex_get_off_air_ship, ex_get_on_air_ship,
    ex_move_to_location_air_ship, ex_move_to_location_in_air_ship, ex_move_to_location_in_shuttle,
    ex_shuttle_get_on_off, ex_shuttle_info, ex_shuttle_move, ex_stop_move_air_ship,
    ex_stop_move_in_shuttle, get_off_vehicle, get_on_vehicle, move_to_location_in_vehicle,
    stop_move_in_vehicle, vehicle_departure, vehicle_info, vehicle_started,
};
pub use warehouse::{
    WH_TYPE_CLAN, WH_TYPE_PRIVATE, package_sendable_list, package_to_list, warehouse_deposit_list,
    warehouse_withdrawal_list,
};

/// Java `ServerPacket.PAPERDOLL_ORDER` — the 38-slot equipment write order the
/// client expects, mapped from the `InventorySlot` wire order.
///
/// It is the base-class default, so it lives here rather than in a packet that
/// inherits it: `GMViewCharacterInfo` (`gm_view`) writes it because it does not
/// override `getPaperdollOrder()`. `CharSelectionInfo` and `CharInfo` override
/// it, and those orders stay private to their own files.
///
/// `RHand` appears twice (the slot the LRHAND display component reads).
pub const PAPERDOLL_ORDER: [crate::model::inventory::PaperdollSlot; 38] = {
    use crate::model::inventory::PaperdollSlot;
    [
        PaperdollSlot::Under,
        PaperdollSlot::REar,
        PaperdollSlot::LEar,
        PaperdollSlot::Neck,
        PaperdollSlot::RFinger,
        PaperdollSlot::LFinger,
        PaperdollSlot::Head,
        PaperdollSlot::RHand,
        PaperdollSlot::LHand,
        PaperdollSlot::Gloves,
        PaperdollSlot::Chest,
        PaperdollSlot::Legs,
        PaperdollSlot::Feet,
        PaperdollSlot::Cloak,
        PaperdollSlot::RHand,
        PaperdollSlot::Hair,
        PaperdollSlot::Hair2,
        PaperdollSlot::RBracelet,
        PaperdollSlot::LBracelet,
        PaperdollSlot::Agathion1,
        PaperdollSlot::Agathion2,
        PaperdollSlot::Agathion3,
        PaperdollSlot::Agathion4,
        PaperdollSlot::Agathion5,
        PaperdollSlot::Deco1,
        PaperdollSlot::Deco2,
        PaperdollSlot::Deco3,
        PaperdollSlot::Deco4,
        PaperdollSlot::Deco5,
        PaperdollSlot::Deco6,
        PaperdollSlot::Belt,
        PaperdollSlot::Brooch,
        PaperdollSlot::BroochJewel1,
        PaperdollSlot::BroochJewel2,
        PaperdollSlot::BroochJewel3,
        PaperdollSlot::BroochJewel4,
        PaperdollSlot::BroochJewel5,
        PaperdollSlot::BroochJewel6,
    ]
};

/// An extended packet's header: the `0xFE` opcode plus its sub-opcode, ready
/// for the builder to append its own body. Every `Ex…` builder starts here, so
/// it lives beside the submodules rather than being redefined in each of them.
fn ex(sub: i16) -> commons::network::PacketWriter {
    let mut w = commons::network::PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(sub);
    w
}
