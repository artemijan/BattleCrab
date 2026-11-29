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

mod achievement_box;
mod aden_lab;
mod appearance;
mod attendance;
mod auto_peel;
mod balok;
mod balthus;
mod beauty;
mod black_coupon;
mod captcha;
mod castle_war;
mod char_info;
mod character_style;
mod chat;
mod clan;
mod class_change;
mod collection;
mod combat;
mod command_channel;
mod commission;
mod community_board;
mod compound;
mod cross_event;
mod daily_mission;
mod damage_meter;
mod door;
mod dual_inventory;
mod effect;
mod elemental_spirit;
mod enchant;
mod ensoul;
mod equipment_upgrade;
mod fishing;
mod friend;
mod games;
mod gm_view;
mod ground_item;
mod henna;
mod hunt_pass;
mod inzone_ranking;
mod item_attribute;
mod letter_collector;
mod limit_shop;
mod lobby;
mod lucky_game;
mod mable_game;
mod magic_lamp;
mod mail;
mod manor;
mod mentoring;
mod monster_drop_list;
mod movement;
mod multisell;
mod npc;
mod olympiad;
mod orc_fortress;
mod party;
mod party_room;
mod payback;
mod penalty_items;
mod pet_window;
mod pk_penalty;
mod player_trade;
mod prime_shop;
mod prison;
mod private_store;
mod prob_lists;
mod quest;
mod quest_ui;
mod raid_drop_announce;
mod random_craft;
mod ranking;
mod recipe;
mod relics;
mod residence;
mod revenge;
mod secondary_auth;
mod secret_shop;
mod shortcut;
mod shuttle;
mod siege;
mod skill;
mod sp_extract;
mod status;
mod store_review;
mod subjugation;
mod surveillance;
mod system_message;
mod target;
mod teleport;
mod timed_hunting;
mod training_camp;
mod unique_gacha;
mod variation;
mod vehicle;
mod vip;
mod warehouse;
mod world_exchange;

pub use achievement_box::{ex_steady_all_box_update, ex_steady_box_reward, ex_steady_box_ui_init};
pub use aden_lab::{
    ex_aden_lab_boss_info, ex_aden_lab_boss_list, ex_aden_lab_boss_unlock, ex_aden_lab_normal_play,
    ex_aden_lab_normal_slot, ex_aden_lab_special_fix, ex_aden_lab_special_play,
    ex_aden_lab_special_prob, ex_aden_lab_special_slot, ex_aden_lab_transcend_announce,
    ex_aden_lab_transcend_enchant, ex_aden_lab_transcend_prob,
};
pub use appearance::{
    SHAPE_SHIFT_CLOSE, SHAPE_SHIFT_FAILED, SHAPE_SHIFT_SUCCESS, ex_choose_shape_shifting_item,
    ex_put_shape_shifting_extraction_item_result, ex_put_shape_shifting_target_item_result,
    ex_shape_shifting_result,
};
pub use attendance::{
    AttendanceListState, ex_vip_attendance_check, ex_vip_attendance_item_list,
    ex_vip_attendance_list, ex_vip_attendance_notify, ex_vip_attendance_reward,
};
pub use auto_peel::{ex_ready_item_auto_peel, ex_result_item_auto_peel, ex_stop_item_auto_peel};
pub use balok::{
    BalrogBossInfoView, balrog_war_boss_info, balrog_war_get_reward, balrog_war_hud,
    balrog_war_show_ranking, balrog_war_show_ui,
};
pub use balthus::{BalthusView, ex_balthus_event};
pub use beauty::{
    BEAUTY_CHANGE, BEAUTY_FAILURE, BEAUTY_RESTORE, BEAUTY_SHOW_FACESHAPE, BEAUTY_SHOW_HAIRSTYLE,
    BEAUTY_SUCCESS, ex_beauty_item_list, ex_response_beauty_list, ex_response_beauty_regist_reset,
};
pub use black_coupon::{ex_item_restore_open, item_restore_list, item_restore_result};
pub use captcha::{receive_bot_captcha_image, receive_bot_captcha_result};
pub use castle_war::{
    CastleWarCastleInfo, CastleWarClanRow, MercenaryMemberRow, mercenary_castle_war_castle_info,
    mercenary_castle_war_castle_siege_attacker_list,
    mercenary_castle_war_castle_siege_defender_list, mercenary_castle_war_castle_siege_hud_info,
    mercenary_castle_war_castle_siege_info, mercenary_pledge_member_list,
};
pub use char_info::{
    CharInfoState, FakePlayerInfoState, delete_object, ex_char_info, ex_vote_system_info,
    fake_player_info,
};
pub use character_style::{
    ex_character_style_list, ex_character_style_register, ex_character_style_select,
    ex_character_style_unregister, ex_character_style_update_favorite, ex_chat_background_list,
    ex_chat_background_setting_notification, ex_upgrade_prob,
};
pub use chat::{
    PlayerSayTail, creature_say, creature_say_system, ex_world_chat_cnt, petition_vote, snoop,
    stamp_shared_location,
};
pub use clan::{
    EnemyKillLogLine, PledgeBonusLine, PledgeContributionRow, PledgeEnemyRow, PledgeRosterContext,
    PledgeStanding, alliance_info, ally_crest, ask_join_ally, ask_join_pledge,
    ex_alliance_create_result, ex_enemy_kill_log, ex_pledge_activity_mark_reset,
    ex_pledge_bonus_list, ex_pledge_bonus_open, ex_pledge_classic_raid_info,
    ex_pledge_contribution_list, ex_pledge_count, ex_pledge_donation_info,
    ex_pledge_donation_request, ex_pledge_draft_list_search, ex_pledge_emblem,
    ex_pledge_enemy_info_list, ex_pledge_level_up, ex_pledge_recruit_apply_info,
    ex_pledge_recruit_board_detail, ex_pledge_recruit_board_search, ex_pledge_recruit_info,
    ex_pledge_v3_info, ex_pledge_waiting_list, ex_pledge_waiting_list_alarm,
    ex_pledge_waiting_list_applied, ex_pledge_waiting_user, ex_show_create_pledge,
    ex_sub_pledge_skill_add, get_pledge_crest_preset, gm_view_pledge_info, join_pledge,
    manage_pledge_power, pledge_crest, pledge_info, pledge_power_grade_list,
    pledge_receive_member_info, pledge_receive_power_info, pledge_receive_sub_pledge_created,
    pledge_receive_war_list, pledge_show_info_update, pledge_show_member_list_add,
    pledge_show_member_list_all, pledge_show_member_list_delete,
    pledge_show_member_list_delete_all, pledge_show_member_list_send_all,
    pledge_show_member_list_update, pledge_skill_list, pledge_skill_list_add, surrender_pledge_war,
};
pub use class_change::{
    HighGradeHistory, ex_acquire_skill_result, ex_class_change_fail, ex_class_change_set_alarm,
    ex_class_change_ui_open, ex_max,
};
pub use collection::{
    CollectionInfoRow, ex_collection_active_event, ex_collection_close_ui, ex_collection_complete,
    ex_collection_favorite_list, ex_collection_info, ex_collection_list, ex_collection_open_ui,
    ex_collection_receive_reward, ex_collection_register, ex_collection_summary,
    ex_collection_update_favorite,
};
pub use combat::{
    AttackHit, DieOptions, DiePayment, SOCIAL_ACTION_LEVEL_UP, attack, auto_attack_start,
    auto_attack_stop, chair_sit, change_wait_type, damage_pop_up, dice, die, ex_ask_couple_action,
    ex_damage_pop_up, ex_die_info, ex_duel_ask_start, ex_duel_end, ex_duel_ready, ex_duel_start,
    ex_duel_update_user_info, ex_field_die_limit_time, ex_magic_attack_info, magic_attack_info,
    revive, social_action, wait_type,
};
pub use command_channel::{
    MpccRoomListView, MpccRoomMemberView, PartyMemberInfoView, ex_ask_join_mpcc, ex_close_mpcc,
    ex_dissmiss_mpcc_room, ex_list_mpcc_waiting, ex_manage_mpcc_room_member,
    ex_mpcc_party_info_update, ex_mpcc_partymaster_list, ex_mpcc_room_info, ex_mpcc_room_member,
    ex_mpcc_show_party_member_info, ex_multi_party_command_channel_info, ex_open_mpcc,
};
pub use commission::ex_close_commission;
pub use community_board::{radar_control, show_board, show_board_hide};
pub use compound::{ex_compound_answer, ex_enchant_fail, ex_enchant_success, ex_enchant_two_ok};
pub use cross_event::{
    CrossEventInfo, ex_cross_event_data, ex_cross_event_info, ex_cross_event_normal_reward,
    ex_cross_event_rare_reward, ex_cross_event_reset,
};
pub use daily_mission::{
    MissionLevelInfo, MissionRow, ex_connected_time_and_gettable_reward,
    ex_mission_level_reward_list, ex_one_day_receive_reward_list,
};
pub use damage_meter::{
    UI_FEATURE_DAMAGE_METER, ex_damage_meter, ex_damage_meter_disabled, ex_ui_features,
};
pub use door::{
    door_status_update, ex_colosseum_fence_info, show_town_map, static_object_info,
    static_object_info_door,
};
pub use dual_inventory::ex_dual_inventory_swap;
pub use effect::{
    POPUP_EVENT_HUD_CATACOMBS, PVP_MATCH_FINISH, PVP_MATCH_INITIALIZE, PVP_MATCH_UPDATE,
    earthquake, ex_popup_event_hud, ex_pvp_match_cc_record, ex_red_sky, ex_show_screen_message,
    ex_show_screen_message_npc_string, ex_show_screen_message_npc_string_effect,
    ex_show_screen_message_sm, ex_show_screen_message_styled, magic_skill_use_raw, sun_rise,
    sun_set,
};
pub use elemental_spirit::{
    SpiritView, elemental_spirit_absorb_info, elemental_spirit_evolution_info,
    elemental_spirit_extract_info, elemental_spirit_info, ex_elemental_spirit_attack_type,
    ex_elemental_spirit_get_exp, update_elemental_spirit,
};
pub use enchant::{
    changed_enchant_target_item_probability_list,
    changed_enchant_target_item_probability_list_multi, choose_inventory_item, enchant_result,
    ex_bless_option_cancel, ex_bless_option_enchant, ex_bless_option_prob_list,
    ex_bless_option_put_item, ex_changed_enchant_target_item_prob_list,
    ex_enchant_challenge_point_info, ex_get_crystalizing_estimation, ex_open_bless_option_scroll,
    ex_put_enchant_scroll_item_result, ex_put_enchant_support_item_result,
    ex_put_enchant_target_item_result, ex_remove_enchant_support_item_result,
    ex_reset_enchant_challenge_point, ex_reset_select_multi_enchant_scroll,
    ex_result_multi_enchant_item_list, ex_result_multi_enchant_item_list_error,
    ex_result_set_multi_enchant_item_list, ex_set_enchant_challenge_point,
    reset_enchant_item_fail_reward_info,
};
pub use ensoul::{
    ex_ensoul_extraction_result, ex_ensoul_result, ex_show_ensoul_extraction_window,
    ex_show_ensoul_window,
};
pub use equipment_upgrade::{
    UpgradeResultItem, ex_show_upgrade_system, ex_upgrade_system_normal_result,
    ex_upgrade_system_normal_result_fail, ex_upgrade_system_result,
};
pub use fishing::{ex_auto_fish_available, ex_fishing_end, ex_fishing_start, ex_user_info_fishing};
pub use friend::{
    FriendDetail, FriendEntry, block_list, ex_confirm_adding_contact, ex_friend_detail_info,
    ex_show_contact_list, friend_add_request, friend_add_request_result, friend_list,
    friend_remove, friend_status, friend_status_mode, l2_friend_list, l2_friend_say,
};
pub use games::{ex_cursed_weapon_list, ex_cursed_weapon_location, mon_race_info};
pub use gm_view::{
    gm_henna_info, gm_view_character_info, gm_view_quest_info, gm_view_skill_info,
    gm_view_warehouse_withdraw_list,
};
pub use ground_item::{GroundItemView, drop_item, get_item, spawn_item};
pub use henna::{
    HENNA_STAT_ORDER, HennaDaily, HennaLine, HennaPotenLine, HennaStatWire, StatPreview,
    henna_equip_list, henna_info, henna_item_draw_info, henna_item_remove_info, henna_remove_list,
    new_henna_compose_prob_list, new_henna_equip, new_henna_list, new_henna_poten_compose,
    new_henna_poten_enchant, new_henna_poten_enchant_reset, new_henna_poten_openslot,
    new_henna_poten_openslot_prob_info, new_henna_poten_select, new_henna_unequip,
};
pub use hunt_pass::{hunt_pass_info, hunt_pass_sayha_support_info, hunt_pass_simple_info};
pub use inzone_ranking::{InzoneRankingRow, ex_inzone_ranking_list, ex_inzone_ranking_my_info};
pub use item_attribute::{
    ex_base_attribute_cancel_result, ex_change_attribute_fail, ex_change_attribute_info,
    ex_change_attribute_ok, ex_show_base_attribute_cancel_window,
};
pub use letter_collector::ex_letter_collector_ui;
pub use limit_shop::{
    ITEM_ANNOUNCE_COMPOUND, ITEM_ANNOUNCE_ENCHANT, ITEM_ANNOUNCE_EVENT_PARTICIPATE,
    ITEM_ANNOUNCE_RANDOM_CRAFT, ITEM_ANNOUNCE_SPECIAL_CREATION, LimitCraftRow, ex_item_announce,
    ex_purchase_limit_craft_item_list, ex_purchase_limit_shop_item_list_new,
    ex_purchase_limit_shop_item_result,
};
pub use lobby::{
    CharSelectCtx, char_create_fail, char_create_ok, char_delete_fail, char_delete_success,
    char_selected, char_selection_info, ex_is_char_name_creatable, key_packet,
    key_packet_server_type, leave_world, login_fail, login_success, net_ping,
    new_character_success, restart_response, server_close,
};
pub use lucky_game::{ex_betting_lucky_game_result, ex_start_lucky_game};
pub use mable_game::{
    MableMinigame, MableStateView, ex_mable_game_dice_result, ex_mable_game_minigame,
    ex_mable_game_move, ex_mable_game_prison, ex_mable_game_reward_item,
    ex_mable_game_show_player_state, ex_mable_game_skill_info, ex_mable_game_ui_launcher,
};
pub use magic_lamp::{ex_magic_lamp_info, ex_magic_lamp_result};
pub use mail::{
    MESSAGE_FEE, MESSAGE_FEE_PER_SLOT, MailListView, ex_change_post_state, ex_notice_post_arrived,
    ex_notice_post_sent, ex_post_item_fee, ex_reply_post_item_list, ex_reply_received_post,
    ex_reply_sent_post, ex_show_received_post_list, ex_show_sent_post_list, ex_unread_mail_count,
};
pub use manor::{
    CropInfoEntry, CropSettingEntry, ManorDefaultEntry, SeedInfoEntry, SeedSettingEntry,
    compass_zone, ex_auto_soul_shot, ex_pccafe_point_info, ex_send_manor_list,
    ex_set_compass_zone_code, ex_show_crop_info, ex_show_crop_setting, ex_show_manor_default_info,
    ex_show_seed_info, ex_show_seed_setting, ex_ui_setting, show_mini_map,
};
pub use mentoring::{ex_mentor_list_empty, list_mentee_waiting_empty};
pub use monster_drop_list::{
    MONSTER_DROP_TAB_DROP, MONSTER_DROP_TAB_SPOIL, MonsterDropRow, ex_monster_drop_list,
};
pub use movement::{
    PrimitivePoint, SAYUNE_MULTI_WAY_LOC, SAYUNE_ONE_WAY_LOC, SAYUNE_START_LOC, action_failed,
    action_failed_for, change_move_type, ex_fly_move, ex_fly_move_broadcast,
    ex_notify_fly_move_start, ex_server_primitive, ex_server_primitive_shapes,
    ex_teleport_to_location_activate, fly_to_location, fly_to_location_timed, move_to_location,
    move_to_pawn, observation_mode, observation_return, ride, start_rotation, stop_move,
    stop_rotation, teleport_to_location, validate_location,
};
pub use multisell::{NO_ATTRIBUTES, ex_multi_sell_result, multi_sell_list};
pub use npc::{
    ex_change_nickname_emote, ex_party_pet_window, ex_party_pet_window_delete,
    ex_premium_manager_show_html, nickname_changed, npc_html_message, npc_html_message_item,
    npc_html_message_sized, npc_info, npc_info_abnormal_visual_effect, npc_say, npc_say_param,
    npc_say_param_typed, npc_say_text, npc_say_text_typed, npc_say_typed, npc_title, pet_delete,
    pet_item_list, pet_status_show, pet_status_update, set_summon_remain_time, shop_preview_info,
    show_calculator, special_camera, summon_info, team_ave, team_of,
};
pub use olympiad::{
    HeroListRow, OlympiadInfoRow, OlympiadMatchRow, OlympiadRecord, OlympiadUserInfo, ex_hero_list,
    ex_olympiad_info, ex_olympiad_match_end, ex_olympiad_match_list,
    ex_olympiad_match_making_result, ex_olympiad_match_result, ex_olympiad_mode,
    ex_olympiad_record, ex_olympiad_spelled_info, ex_olympiad_user_info,
};
pub use orc_fortress::ex_aden_fortress_siege_hud_info;
pub use party::{
    InvitePartyInquiryView, PartyMemberView, PartySummonView, ask_join_party,
    ex_ask_modify_party_looting, ex_divide_adena_cancel, ex_divide_adena_done,
    ex_divide_adena_start, ex_inzone_waiting, ex_request_new_invite_party_inquiry,
    ex_set_party_looting, ex_tactical_sign, join_party, party_member_position,
    party_small_window_add, party_small_window_all, party_small_window_delete,
    party_small_window_delete_all, party_small_window_update, party_spelled, party_window_flags,
};
pub use party_room::{
    ROOMS_PER_PAGE, RoomAnnounceView, RoomListView, RoomMemberView, WaitingPlayerView,
    ex_ask_join_party_room, ex_close_party_room, ex_list_party_matching_waiting_room,
    ex_party_matching_room_history, ex_party_room_announce, ex_party_room_member,
    list_party_waiting, party_room_info,
};
pub use payback::{PaybackRow, payback_give_reward, payback_list, payback_ui_launcher};
pub use penalty_items::{
    PenaltyItemRow, ex_penalty_item_drop, ex_penalty_item_info, ex_penalty_item_list,
    ex_penalty_item_restore,
};
pub use pet_window::{
    ex_acquire_pet_skill_result, ex_pet_skill_list, result_pet_extract_system,
    show_pet_extract_system,
};
pub use pk_penalty::{PkPenaltyRow, ex_pk_penalty_list, ex_pk_penalty_list_only_loc};
pub use player_trade::{
    TRADE_MASK_GM, send_trade_request, trade_add, trade_done, trade_press_ok, trade_start,
    trade_update,
};
pub use prime_shop::{
    BR_REPLY_AFTER_SALE_DATE, BR_REPLY_BEFORE_SALE_DATE, BR_REPLY_INVALID_PRODUCT,
    BR_REPLY_INVALID_USER, BR_REPLY_INVALID_USER_STATE, BR_REPLY_INVENTORY_OVERFLOW,
    BR_REPLY_LACK_OF_POINT, BR_REPLY_NOT_DAY_OF_WEEK, BR_REPLY_SOLD_OUT, BR_REPLY_SUCCESS,
    ProductRow, ex_br_buy_product, ex_br_game_point, ex_br_product_info, ex_br_product_list,
};
pub use prison::{ex_prison_user_donation, ex_prison_user_info};
pub use private_store::{
    StoreLine, ex_private_store_result, ex_private_store_whole_msg, list_buy, list_sell,
    manage_list_buy, manage_list_sell, msg_buy, msg_sell,
};
pub use prob_lists::{
    CreateItemRow, combination_prob_list, create_item_prob_list, ex_upgrade_system_prob_list,
    variation_prob_list,
};
pub use quest::{
    ex_change_to_awakened_class, ex_npc_quest_html_message, ex_quest_npc_log_list,
    ex_send_ui_event, ex_show_quest_mark, ex_show_usm, play_music, play_sound, play_sound_at,
    play_tutorial_voice, play_voice, quest_sounds, tutorial_close_html, tutorial_show_html,
    tutorial_show_question_mark,
};
pub use quest_ui::{
    ex_quest_acceptable_list, ex_quest_dialog, ex_quest_notification, ex_quest_notification_all,
    ex_quest_ui, ex_teleport_ui,
};
pub use raid_drop_announce::ex_raid_drop_item_announce;
pub use random_craft::{
    create_slot_prob_list, ex_craft_extract, ex_craft_info, ex_craft_random_info,
    ex_craft_random_lock_slot, ex_craft_random_make, ex_craft_random_refresh,
};
pub use ranking::{
    OlyMyRanking, OlyRankingQuery, RankRequester, ex_br_load_event_top_rankers,
    ex_olympiad_hero_and_legend_info, ex_olympiad_my_ranking_info, ex_olympiad_ranking_info,
    ex_pet_ranking_list, ex_pet_ranking_my_info, ex_pledge_ranking_list, ex_pledge_ranking_my_info,
    ex_pvp_ranking_list, ex_pvp_ranking_my_info, ex_ranking_buff_zone_npc_info,
    ex_ranking_buff_zone_npc_position, ex_ranking_char_history, ex_ranking_char_info,
    ex_ranking_char_rankers,
};
pub use recipe::{
    recipe_book_item_list, recipe_item_make_info, recipe_shop_item_info, recipe_shop_manage_list,
    recipe_shop_msg, recipe_shop_sell_list,
};
pub use relics::{
    RELIC_EXCHANGE_MAX_POINTS, UNCONFIRMED_INDEX, ex_relics_active_info, ex_relics_announce,
    ex_relics_collection_complete_announce, ex_relics_collection_info, ex_relics_collection_update,
    ex_relics_combination, ex_relics_exchange, ex_relics_exchange_confirm, ex_relics_exchange_list,
    ex_relics_list, ex_relics_point_info, ex_relics_summon_list, ex_relics_summon_result,
    ex_relics_update_list, ex_relics_upgrade, relics_prob_list,
};
pub use residence::{
    agit_deco_info, ex_castle_state, ex_show_agit_info, ex_show_castle_info, ex_show_fortress_info,
    ex_show_fortress_map_info, ex_show_fortress_siege_info, ex_show_seed_map_info,
};
pub use revenge::{
    ex_pvpbook_share_revenge_killer_location, ex_pvpbook_share_revenge_list,
    ex_pvpbook_share_revenge_new_revenge_info, pvp_book_list,
};
pub use secondary_auth::{
    PASSWORD_ACK_SUCCESS, PASSWORD_ACK_WRONG_PATTERN, PASSWORD_CHECK_NEW, PASSWORD_CHECK_OK,
    PASSWORD_CHECK_PROMPT, PASSWORD_VERIFY_BAN, PASSWORD_VERIFY_OK, PASSWORD_VERIFY_WRONG,
    ex_2nd_password_ack, ex_2nd_password_check, ex_2nd_password_verify,
};
pub use secret_shop::{
    FestivalBmItem, ex_festival_bm_all_item_info, ex_festival_bm_game, ex_festival_bm_info,
    ex_festival_bm_top_item_info,
};
pub use shortcut::{
    ex_activate_auto_shortcut, ex_auto_play_do_macro, ex_auto_play_setting_send, send_all_macros,
    send_macro_list, shortcut_init, shortcut_register,
};
pub use shuttle::{
    ex_move_to_location_in_shuttle, ex_shuttle_get_off, ex_shuttle_get_on, ex_shuttle_info,
    ex_shuttle_move, ex_stop_move_in_shuttle,
};
pub use siege::{
    AttackerEntry, DefenderEntry, siege_attacker_list, siege_defender_list, siege_info,
};
pub use skill::{
    acquire_skill_done, acquire_skill_info, ex_acquirable_skill_list_by_class,
    ex_acquire_skill_info, ex_magic_skill_use_ground, ex_new_skill_to_learn_by_level_up,
    ex_spawn_emitter, ex_use_shared_group_item, magic_skill_canceld, magic_skill_launched,
    magic_skill_use, setup_gauge, setup_gauge_range, skill_cool_time,
};
pub use sp_extract::{ex_sp_extract_info, ex_sp_extract_item};
pub use status::{
    ex_item_score, ex_regen_max, relation_changed, relation_changed_multi, status_update,
    status_update_type, status_update_visible,
};
pub use store_review::{
    MAX_ITEM_PER_PAGE, SearchItem, StatLine, ex_private_store_search_history,
    ex_private_store_search_item, ex_private_store_search_statistics,
};
pub use subjugation::{
    ex_subjugation_gacha, ex_subjugation_gacha_ui, ex_subjugation_list, ex_subjugation_ranking,
    ex_subjugation_sidebar,
};
pub use surveillance::{
    WatcherTarget, ex_user_watcher_target_list, ex_user_watcher_target_status,
    relation_changed_empty,
};
pub use system_message::{
    S1_3_MESSAGE_ID, SmParam, confirm_dlg, confirm_dlg_text, confirm_dlg_with, obtained_item_sm,
    sm_ids, system_message, system_message_with,
};
pub use target::{my_target_selected, target_selected, target_unselected};
pub use teleport::{
    ex_raid_boss_spawn_info, ex_raid_teleport_info, ex_show_shared_location_teleport_ui,
    ex_show_sharing_location_ui, ex_show_teleport_ui, ex_teleport_favorites_list,
};
pub use timed_hunting::{
    TimedHuntingZoneRow, ex_client_effect_info, ex_time_restrict_field_die_limit_time,
    ex_time_restrict_field_list, ex_time_restrict_field_user_alarm,
    ex_time_restrict_field_user_charge_result, ex_time_restrict_field_user_enter,
    ex_time_restrict_field_user_exit,
};
pub use training_camp::ex_training_zone_leaving;
pub use unique_gacha::{
    GachaOpenView, GachaRewardView, unique_gacha_game, unique_gacha_history,
    unique_gacha_inven_add_item, unique_gacha_inven_get_item, unique_gacha_inven_item_list,
    unique_gacha_open, unique_gacha_sidebar_info,
};
pub use variation::{
    ex_put_commission_result_for_variation_make, ex_put_intensive_result_for_variation_make,
    ex_put_intensive_result_for_variation_make_item, ex_put_item_result_for_variation_cancel,
    ex_put_item_result_for_variation_make, ex_show_variation_cancel_window,
    ex_show_variation_make_window, ex_variation_cancel_result, ex_variation_result,
};
pub use vehicle::{
    get_off_vehicle, get_on_vehicle, move_to_location_in_vehicle, stop_move_in_vehicle,
    vehicle_departure, vehicle_info,
};
pub use vip::{
    VipInfo, ex_br_new_icon_cash_btn_wnd, receive_vip_info, receive_vip_lucky_game_info,
};
pub use warehouse::{
    WH_TYPE_CLAN, WH_TYPE_PRIVATE, ex_get_premium_item_list, ex_notify_premium_item,
    package_sendable_list, package_to_list, warehouse_deposit_list, warehouse_withdrawal_list,
};
pub use world_exchange::{
    ex_br_version, world_exchange_average_price, world_exchange_buy_item, world_exchange_item_list,
    world_exchange_register_item, world_exchange_sell_complete_alarm, world_exchange_settle_list,
    world_exchange_settle_recv_result, world_exchange_total_list,
};

/// The `PAPERDOLL_ITEM_SLOTS` list `CharSelectionInfo` and
/// `GMViewCharacterInfo` each declare, slot for slot the same: 60 equipment
/// slots with the agathions after the bracelets and the artifact book and its
/// 21 slots closing the list. `RHand` appears twice (the slot the LRHAND
/// display component reads). Essence has no `ServerPacket.PAPERDOLL_ORDER`
/// default any more.
pub const PAPERDOLL_ITEM_SLOTS: [crate::model::inventory::PaperdollSlot; 60] = {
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
        PaperdollSlot::ArtifactBook,
        PaperdollSlot::Artifact1,
        PaperdollSlot::Artifact2,
        PaperdollSlot::Artifact3,
        PaperdollSlot::Artifact4,
        PaperdollSlot::Artifact5,
        PaperdollSlot::Artifact6,
        PaperdollSlot::Artifact7,
        PaperdollSlot::Artifact8,
        PaperdollSlot::Artifact9,
        PaperdollSlot::Artifact10,
        PaperdollSlot::Artifact11,
        PaperdollSlot::Artifact12,
        PaperdollSlot::Artifact13,
        PaperdollSlot::Artifact14,
        PaperdollSlot::Artifact15,
        PaperdollSlot::Artifact16,
        PaperdollSlot::Artifact17,
        PaperdollSlot::Artifact18,
        PaperdollSlot::Artifact19,
        PaperdollSlot::Artifact20,
        PaperdollSlot::Artifact21,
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
