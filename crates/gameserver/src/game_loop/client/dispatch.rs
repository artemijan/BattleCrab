//! Opcode dispatch: route an inbound client packet (or `0xD0` ex-packet) to
//! its handler — the Rust face of Java's one-class-per-packet
//! `network/clientpackets` registry. Handlers small enough not to warrant a
//! module of their own live inline here.

use super::lobby;
use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::party;
use crate::game_loop::social::friends;
use crate::network::client_packets::{self as cp, ex_opcodes as exop, opcodes as cop};
use crate::network::server_packets;
use crate::session::ClientSession;
use crate::world::World;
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
use crate::game_loop::skills::cast::handle_request_magic_skill_use;
use crate::game_loop::skills::handle_request_acquire_skill;
use crate::game_loop::skills::handle_request_dispel;
use crate::game_loop::space::position::{
    handle_ex_send_selected_quest_zone_id, handle_move_to_location, handle_request_stop_move,
    handle_validate_position,
};

/// Dispatch one decrypted client packet body (opcode + payload) on the game
/// thread, gated by the client's session state (Java's per-`ConnectionState`
/// validity).
pub(crate) fn on_packet(world: &mut World, client_id: u32, data: Vec<u8>) {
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
    // Java calls the flood protector from inside each of 41 packet handlers;
    // this port has one dispatch site, so the check is table-driven here
    // (`flood::action_for_opcode`). Extended (`0xD0`) packets are charged in
    // `on_ex_packet`, once their sub-opcode is known.
    if let Some(action) = flood::action_for_opcode(opcode)
        && !flood::gate(world, client_id, action)
    {
        // Java `MultiSellChoose` is the one call site with a side effect on
        // rejection: the open list is dropped, so a flooded window cannot be
        // exchanged against once the burst subsides.
        if opcode == cop::MULTI_SELL_CHOOSE
            && let Some(player) = world.player_oid(client_id)
        {
            world
                .objects
                .remove_component::<crate::model::components::commerce::ActiveMultisell>(&player);
        }
        return;
    }
    // `Player.onActionRequest()` — Java calls it from these six packets; its
    // other callers (`ExPetEquipItem`/`ExPetUnequipItem`, `AutoPlayTaskManager`)
    // wait on Essence pets and auto-play (E9). Kept as one hook rather than
    // scattered calls so the set stays greppable; see
    // `game_loop::spawn_protection`.
    if matches!(
        opcode,
        cop::ACTION
            | cop::ATTACK
            | cop::MOVE_TO_LOCATION
            | cop::MOVE_TOWARD
            | cop::REQUEST_MAGIC_SKILL_USE
            | cop::USE_ITEM
    ) && let Some(player) = world.player_oid(client_id)
    {
        crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, player);
    }
    match opcode {
        cop::AUTH_LOGIN => lobby::handle_auth_login(world, client_id, body),
        cop::NEW_CHARACTER => lobby::handle_new_character(world, client_id),
        cop::CHARACTER_CREATE => lobby::handle_character_create(world, client_id, body),
        cop::CHARACTER_DELETE => lobby::handle_character_delete(world, client_id, body),
        cop::CHARACTER_RESTORE => lobby::handle_character_restore(world, client_id, body),
        cop::CHARACTER_SELECT => lobby::handle_character_select(world, client_id, body),
        cop::ENTER_WORLD => lobby::handle_enter_world(world, client_id, body),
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
        // RequestSkillCoolTime (IN_GAME): resend the reuse timers.
        cop::REQUEST_SKILL_COOL_TIME => {
            if let Some(cs @ ClientSession::InGame(session)) = world.clients.get(&client_id)
                && let Some(reuses) = world
                    .objects
                    .get_component::<crate::model::components::skills::Reuses>(
                        &session.player_object_id(),
                    )
            {
                cs.send(server_packets::skill_cool_time(reuses, world.tick));
            }
        }
        // RequestSkillList (IN_GAME): empty body, just `player.sendSkillList()`.
        cop::REQUEST_SKILL_LIST => {
            if let Some(ClientSession::InGame(session)) = world.clients.get(&client_id) {
                refresh_skill_list(world, session.player_object_id());
            }
        }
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
        cop::REQUEST_PACKAGE_SENDABLE_ITEM_LIST => {
            crate::game_loop::commerce::warehouse::handle_package_sendable_list(
                world, client_id, body,
            )
        }
        cop::REQUEST_PACKAGE_SEND => {
            crate::game_loop::commerce::warehouse::handle_package_send(world, client_id, body)
        }
        cop::REQUEST_BLOCK => block_list::handle_request_block(world, client_id, body),
        cop::SEND_WARE_HOUSE_DEPOSIT_LIST => {
            crate::game_loop::commerce::warehouse::handle_deposit(world, client_id, body)
        }
        cop::SEND_WARE_HOUSE_WITH_DRAW_LIST => {
            crate::game_loop::commerce::warehouse::handle_withdraw(world, client_id, body)
        }
        cop::REQUEST_ENCHANT_ITEM => enchant::handle_enchant(world, client_id, body),
        cop::REQUEST_MAGIC_SKILL_USE => handle_request_magic_skill_use(world, client_id, body),
        cop::REQUEST_ACQUIRE_SKILL => handle_request_acquire_skill(world, client_id, body),
        cop::REQUEST_ACQUIRE_SKILL_INFO => {
            // `RequestAcquireSkillInfo` (ddd): the CLASS, PLEDGE and
            // SUBPLEDGE branches.
            use crate::network::client_packets::combat::RequestAcquireSkill;
            let mut r = commons::network::PacketReader::new(body);
            if let (Some(id), Some(level), Some(kind)) = (r.read_i32(), r.read_i32(), r.read_i32())
            {
                match kind {
                    RequestAcquireSkill::CLASS => {
                        crate::game_loop::skills::handle_request_class_skill_info(
                            world, client_id, id, level,
                        )
                    }
                    RequestAcquireSkill::PLEDGE => {
                        crate::game_loop::clans::handle_request_pledge_skill_info(
                            world, client_id, id, level,
                        );
                    }
                    RequestAcquireSkill::SUBPLEDGE => {
                        crate::game_loop::clans::handle_request_sub_pledge_skill_info(
                            world, client_id, id, level,
                        );
                    }
                    _ => {}
                }
            }
        }
        cop::ACTION => handle_action(world, client_id, body),
        cop::ATTACK => handle_attack_request(world, client_id, body),
        // Essence's null handler.
        cop::PRIVATE_STORE_MANAGE_CANCEL => {}
        cop::APPEARING => handle_appearing(world, client_id),
        cop::REQUEST_RESTART_POINT => handle_request_restart_point(world, client_id, body),
        cop::REQUEST_TARGET_CANCELD => handle_request_target_canceld(world, client_id, body),
        cop::MOVE_TO_LOCATION => handle_move_to_location(world, client_id, body),
        cop::MOVE_TOWARD => {
            crate::game_loop::space::position::handle_move_toward(world, client_id, body)
        }
        cop::STOP_MOVE_TOWARD => {
            crate::game_loop::space::position::handle_stop_move_toward(world, client_id)
        }
        cop::VALIDATE_POSITION => handle_validate_position(world, client_id, body),
        cop::CANNOT_MOVE_ANYMORE => {
            crate::game_loop::space::position::handle_cannot_move_anymore(world, client_id, body)
        }
        // `RequestSiegeInfo` is an **empty handler** in this Java build (both
        // `readImpl` and `runImpl` are no-ops) — the `SiegeInfo` window is
        // pushed by the castle Siege Manager's bypass instead. Accepted and
        // dropped, exactly as Java does.
        cop::REQUEST_SIEGE_INFO => {}
        cop::REQUEST_SHORT_CUT_REG => handle_request_short_cut_reg(world, client_id, body),
        cop::REQUEST_SHORT_CUT_DEL => handle_request_short_cut_del(world, client_id, body),
        cop::REQUEST_MAKE_MACRO => handle_request_make_macro(world, client_id, body),
        cop::REQUEST_DELETE_MACRO => handle_request_delete_macro(world, client_id, body),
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
        cop::REQUEST_BYPASS_TO_SERVER => handle_request_bypass_to_server(world, client_id, body),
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
        // SendBypassBuildCmd (IN_GAME): the `//command` GM bar → admin command
        // with the `admin_` prefix Java prepends.
        cop::SEND_BYPASS_BUILD_CMD => {
            if let Some(cmd) = cp::social::read_build_command(body)
                && !cmd.is_empty()
            {
                crate::game_loop::admin::use_admin_command(
                    world,
                    client_id,
                    &format!("admin_{cmd}"),
                    true,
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
        // RequestActionUse (IN_GAME): the action bar's non-skill buttons,
        // dispatched through `ActionData.xml`'s handler table
        // (`player_actions`) exactly as Java's `PlayerActionHandler` map is.
        cop::REQUEST_ACTION_USE => {
            super::actions::handle_request_action_use(world, client_id, body)
        }
        cop::REQUEST_GIVE_ITEM_TO_PET => {
            crate::game_loop::servitor::handle_give_item_to_pet(world, client_id, body)
        }
        cop::REQUEST_GET_ITEM_FROM_PET => {
            crate::game_loop::servitor::handle_get_item_from_pet(world, client_id, body)
        }
        cop::CHANGE_PET_NAME => {
            crate::game_loop::servitor::pet_name::handle_change_pet_name(world, client_id, body)
        }
        cop::REQUEST_PET_USE_ITEM => {
            crate::game_loop::servitor::handle_pet_use_item(world, client_id, body)
        }
        cop::REQUEST_BUY_ITEM => {
            crate::game_loop::commerce::shop::handle_request_buy_item(world, client_id, body)
        }
        cop::REQUEST_SELL_ITEM => {
            crate::game_loop::commerce::shop::handle_request_sell_item(world, client_id, body)
        }
        // RequestBuySeed (IN_GAME): a player buys seeds at a Manor Manager.
        // Gated on `AllowManor` (off on this dist) like the rest of the system.
        cop::REQUEST_BUY_SEED if world.cfg.general.allow_manor => {
            crate::game_loop::manor::handle_request_buy_seed(world, client_id, body)
        }
        cop::MULTI_SELL_CHOOSE => {
            crate::game_loop::commerce::multisell::handle_multi_sell_choose(world, client_id, body)
        }
        cop::REQUEST_PRIVATE_STORE_MANAGE_SELL => {
            crate::game_loop::commerce::private_store::open_manage(world, client_id)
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
            crate::game_loop::commerce::private_store::handle_quit_buy(world, client_id)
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
        cop::REQUEST_QUEST_LIST => {
            crate::game_loop::quests::handle_request_quest_list(world, client_id)
        }
        cop::REQUEST_QUEST_ABORT => {
            crate::game_loop::quests::handle_request_quest_abort(world, client_id, body)
        }
        // Tutorial windows (Q255): link clicks and bypass presses share the
        // same router; question-mark clicks fire the global mark event; the
        // client-event echo is dead in this build (its Java handler looks the
        // quest up under a wrong name and always misses) — consumed silently.
        cop::REQUEST_TUTORIAL_LINK_HTML => {
            if let Some(pkt) = cp::quests::RequestTutorialLinkHtml::read(body) {
                crate::game_loop::quests::handle_tutorial_bypass(world, client_id, &pkt.bypass);
            }
        }
        cop::REQUEST_TUTORIAL_PASS_CMD_TO_SERVER => {
            if let Some(pkt) = cp::quests::RequestTutorialPassCmd::read(body) {
                crate::game_loop::quests::handle_tutorial_bypass(world, client_id, &pkt.bypass);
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
        cop::REQUEST_TUTORIAL_CLIENT_EVENT => {}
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
        cop::REPLY_START_PLEDGE_WAR => {
            crate::game_loop::clans::handle_reply_start_pledge_war(world, client_id, body)
        }
        cop::REPLY_STOP_PLEDGE_WAR => {
            crate::game_loop::clans::handle_reply_stop_pledge_war(world, client_id, body)
        }
        cop::REPLY_SURRENDER_PLEDGE_WAR => {
            crate::game_loop::clans::handle_reply_surrender_pledge_war(world, client_id, body)
        }
        cop::REQUEST_PLEDGE_MEMBER_LIST => {
            crate::game_loop::clans::handle_request_pledge_member_list(world, client_id)
        }
        cop::REQUEST_MAGIC_SKILL_LIST => {
            crate::game_loop::skills::handle_request_magic_skill_list(world, client_id, body)
        }
        cop::REQUEST_GM_LIST => crate::game_loop::admin::handle_request_gm_list(world, client_id),
        cop::SNOOP_QUIT => {
            crate::game_loop::social::chat::handle_snoop_quit(world, client_id, body)
        }
        cop::REQUEST_GIVE_NICK_NAME => {
            crate::game_loop::clans::handle_request_give_nick_name(world, client_id, body)
        }
        cop::REQUEST_LINK_HTML => super::bypass::handle_request_link_html(world, client_id, body),
        cop::REQUEST_PET_GET_ITEM => {
            crate::game_loop::servitor::handle_request_pet_get_item(world, client_id, body)
        }
        cop::REQUEST_PREVIEW_ITEM => {
            crate::game_loop::commerce::shop::handle_request_preview_item(world, client_id, body)
        }
        cop::REQUEST_GM_COMMAND => {
            crate::game_loop::admin::handle_request_gm_command(world, client_id, body)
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
        cop::REQUEST_RECIPE_SHOP_MANAGE_PREV => {
            crate::game_loop::commerce::crafting::handle_request_recipe_shop_manage_prev(
                world, client_id,
            )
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
        // RequestShowMiniMap (IN_GAME): empty body; open the world map.
        cop::REQUEST_SHOW_MINI_MAP => {
            if let Some(cs @ ClientSession::InGame(_)) = world.clients.get(&client_id) {
                cs.send(server_packets::show_mini_map(0));
            }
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
            if let Some(id) = cp::commerce::read_recipe_single_int(body) {
                crate::game_loop::commerce::crafting::handle_make_self(world, client_id, id);
            }
        }
        cop::REQUEST_RECIPE_SHOP_MANAGE_LIST => {
            crate::game_loop::commerce::crafting::open_manage(world, client_id, true)
        }
        cop::REQUEST_RECIPE_SHOP_MESSAGE_SET => {
            if let Some(name) = cp::commerce::read_recipe_shop_message_set(body) {
                crate::game_loop::commerce::crafting::handle_message_set(world, client_id, name);
            }
        }
        cop::REQUEST_RECIPE_SHOP_LIST_SET => {
            if let Some(lines) = cp::commerce::read_recipe_shop_list_set(body) {
                crate::game_loop::commerce::crafting::handle_list_set(world, client_id, lines);
            }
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
            if let Some((manufacturer, recipe)) = cp::commerce::read_recipe_shop_make_item(body) {
                crate::game_loop::commerce::crafting::handle_shop_make_item(
                    world,
                    client_id,
                    manufacturer,
                    recipe,
                );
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
        // Essence's null handlers.
        cop::HENNA_EQUIP | cop::HENNA_UNEQUIP => {}
        // `MoveWithDelta` ("TODO this") and `RequestPledgeExtendedInfo` run
        // nothing; `GameGuardReply` sets `gameGuardOk`, which nothing reads
        // (and no `GameGuardQuery` is ever sent).
        cop::MOVE_WITH_DELTA | cop::REQUEST_PLEDGE_EXTENDED_INFO | cop::GAME_GUARD_REPLY => {}
        cop::REQUEST_NET_PING => {
            if world.player_oid(client_id).is_some() {
                crate::game_loop::helpers::send_to_client(
                    world,
                    client_id,
                    server_packets::net_ping(
                        crate::game_loop::upkeep::game_time::game_time_minutes(),
                    ),
                );
            }
        }
        cop::LOGOUT => handle_logout(world, client_id),
        cop::REQUEST_RESTART => handle_request_restart(world, client_id),
        cop::EX_PACKET => on_ex_packet(world, client_id, body),
        // No arm claims it: an opcode Java has no handler for (or one still
        // unported — `RequestChangePetName`), so a client sending something else — bounded and warned rather
        // than logged per packet at `error!`, see `probes`.
        _ => report_probe(world, client_id, Probe::Opcode(opcode, body)),
    }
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
    if let Some(action) = flood::action_for_ex_opcode(sub)
        && !flood::gate(world, client_id, action)
    {
        // `RequestTargetActionMenu` answers its refusal with `ActionFailed`.
        if sub == exop::EX_TARGET {
            crate::game_loop::helpers::send_action_failed(world, client_id);
        }
        // `RequestNewHennaUnequip`: `ActionFailed`, then a failed result.
        if sub == exop::REQUEST_NEW_HENNA_UNEQUIP
            && let Some((slot, _)) = cp::combat::read_new_henna_unequip(ex_body)
        {
            crate::game_loop::helpers::send_action_failed(world, client_id);
            crate::game_loop::helpers::send_to_client(
                world,
                client_id,
                crate::network::server_packets::new_henna_unequip(slot as u8, false),
            );
        }
        return;
    }
    match sub {
        exop::EX_JOIN_PLEDGE_BY_NAME => {
            crate::game_loop::clans::handle_clan_ask_join_by_name(world, client_id, ex_body)
        }
        exop::EX_INZONE_WAITING_TIME => {
            // `_hide = readByte() == 0`.
            if let (Some(&flag), Some(oid)) = (ex_body.first(), world.player_oid(client_id)) {
                super::user_commands::send_inzone_waiting(world, client_id, oid, flag == 0);
            }
        }
        exop::EX_DIVIDE_ADENA_START => {
            crate::game_loop::party::adena_distribution::handle_divide_adena_start(world, client_id)
        }
        exop::EX_DIVIDE_ADENA_CANCEL => {
            crate::game_loop::party::adena_distribution::handle_divide_adena_cancel(
                world, client_id, ex_body,
            )
        }
        exop::EX_DIVIDE_ADENA => crate::game_loop::party::adena_distribution::handle_divide_adena(
            world, client_id, ex_body,
        ),
        exop::EX_TARGET => {
            crate::game_loop::combat::target::handle_target_action_menu(world, client_id, ex_body)
        }
        exop::EX_WITHDRAW_PREMIUM_ITEM => {
            crate::game_loop::character::premium_items::handle_withdraw_premium_item(
                world, client_id, ex_body,
            )
        }
        exop::EX_REQUEST_CRYSTALITEM_INFO => {
            crate::game_loop::items::crystallize::handle_crystallize_estimate(
                world, client_id, ex_body,
            )
        }
        exop::EX_MOVE_TO_LOCATION_IN_AIRSHIP => {
            crate::game_loop::space::boats::handle_move_in_airship(world, client_id, ex_body)
        }
        exop::EX_REQUEST_SHOW_REGIST_BEAUTY => {
            crate::game_loop::character::beauty::handle_show_list(world, client_id, ex_body)
        }
        exop::EX_REQUEST_REGIST_BEAUTY => {
            crate::game_loop::character::beauty::handle_regist(world, client_id, ex_body)
        }
        exop::EX_REQUEST_RESET_BEAUTY => {
            crate::game_loop::character::beauty::handle_reset(world, client_id, ex_body)
        }
        exop::EX_NOTIFY_EXIT_BEAUTYSHOP => {
            crate::game_loop::character::beauty::handle_exit(world, client_id)
        }
        exop::EX_REQ_START_MULTI_ENCHANT_SCROLL => {
            crate::game_loop::items::multi_enchant::handle_start(world, client_id, ex_body);
        }
        exop::EX_REQ_VIEW_MULTI_ENCHANT_RESULT => {
            crate::game_loop::items::multi_enchant::handle_view_result(world, client_id);
        }
        exop::EX_REQ_FINISH_MULTI_ENCHANT_SCROLL => {
            crate::game_loop::items::multi_enchant::handle_finish(world, client_id);
        }
        exop::EX_REQ_SET_MULTI_ENCHANT_ITEM_LIST => {
            crate::game_loop::items::multi_enchant::handle_set_item_list(world, client_id, ex_body);
        }
        exop::EX_REQ_MULTI_ENCHANT_ITEM_LIST => {
            crate::game_loop::items::multi_enchant::handle_enchant(world, client_id, ex_body);
        }
        exop::EX_READY_ITEM_AUTO_PEEL => {
            crate::game_loop::items::auto_peel::handle_ready(world, client_id, ex_body);
        }
        exop::EX_REQUEST_ITEM_AUTO_PEEL => {
            crate::game_loop::items::auto_peel::handle_peel(world, client_id, ex_body);
        }
        exop::EX_STOP_ITEM_AUTO_PEEL => {
            crate::game_loop::items::auto_peel::handle_stop(world, client_id);
        }
        exop::EX_VARIATION_OPEN_UI => {
            crate::game_loop::items::variation::handle_open_ui(world, client_id);
        }
        exop::EX_VARIATION_CLOSE_UI => {
            crate::game_loop::items::variation::handle_close_ui(world, client_id);
        }
        exop::EX_APPLY_VARIATION_OPTION => {
            crate::game_loop::items::variation::handle_apply_option(world, client_id, ex_body);
        }
        exop::EX_DUAL_INVENTORY_SWAP => {
            crate::game_loop::character::dual_inventory::handle_swap(world, client_id, ex_body);
        }
        exop::EX_SP_EXTRACT_INFO => {
            crate::game_loop::character::sp_extract::handle_info(world, client_id);
        }
        exop::EX_SP_EXTRACT_ITEM => {
            crate::game_loop::character::sp_extract::handle_extract(world, client_id);
        }
        exop::EX_CREATE_ITEM_PROB_LIST => {
            crate::game_loop::items::prob_lists::handle_create_item(world, client_id, ex_body);
        }
        exop::EX_VARIATION_PROB_LIST => {
            crate::game_loop::items::prob_lists::handle_variation(world, client_id, ex_body);
        }
        exop::EX_UPGRADE_SYSTEM_PROB_LIST => {
            crate::game_loop::items::prob_lists::handle_upgrade_system(world, client_id, ex_body);
        }
        exop::EX_COMBINATION_PROB_LIST => {
            crate::game_loop::items::prob_lists::handle_combination(world, client_id, ex_body);
        }
        exop::EX_CHARACTER_STYLE_LIST => {
            crate::game_loop::character::character_style::handle_list(world, client_id);
        }
        exop::EX_CHARACTER_STYLE_REGIST => {
            crate::game_loop::character::character_style::handle_register(
                world, client_id, ex_body,
            );
        }
        exop::EX_CHARACTER_STYLE_SELECT => {
            crate::game_loop::character::character_style::handle_select(world, client_id, ex_body);
        }
        exop::EX_CHARACTER_STYLE_UPDATE_FAVORITE => {
            crate::game_loop::character::character_style::handle_update_favorite(
                world, client_id, ex_body,
            );
        }
        exop::EX_CHARACTER_STYLE_UNREGIST => {
            crate::game_loop::character::character_style::handle_unregister(
                world, client_id, ex_body,
            );
        }
        exop::EX_UPGRADE_PROB => {
            crate::game_loop::items::prob_lists::handle_upgrade_prob(world, client_id, ex_body);
        }
        exop::EX_USER_WATCHER_TARGET_LIST => {
            crate::game_loop::social::surveillance::handle_target_list(world, client_id);
        }
        exop::EX_USER_WATCHER_ADD => {
            crate::game_loop::social::surveillance::handle_add(world, client_id, ex_body);
        }
        exop::EX_USER_WATCHER_DELETE => {
            crate::game_loop::social::surveillance::handle_delete(world, client_id, ex_body);
        }
        exop::EX_PENALTY_ITEM_LIST => {
            crate::game_loop::items::penalty_items::handle_list(world, client_id);
        }
        exop::EX_PENALTY_ITEM_RESTORE => {
            crate::game_loop::items::penalty_items::handle_restore(world, client_id, ex_body);
        }
        exop::EX_PK_PENALTY_LIST => {
            crate::game_loop::character::pk_penalty::handle_list(world, client_id);
        }
        exop::EX_PK_PENALTY_LIST_ONLY_LOC => {
            crate::game_loop::character::pk_penalty::handle_list_only_loc(world, client_id);
        }
        exop::EX_PVPBOOK_LIST => {
            crate::game_loop::character::revenge::handle_pvp_book_list(world, client_id)
        }
        exop::EX_CASTLEWAR_OBSERVER_START => {
            crate::game_loop::siege::castle_war::handle_observer_start(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_MERCENARY_RECRUIT_INFO_SET => {
            crate::game_loop::siege::castle_war::handle_recruit_info_set(world, client_id, ex_body)
        }
        exop::EX_MERCENARY_CASTLEWAR_CASTLE_INFO => {
            crate::game_loop::siege::castle_war::handle_castle_info(world, client_id, ex_body)
        }
        exop::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_INFO => {
            crate::game_loop::siege::castle_war::handle_siege_hud_info(world, client_id, ex_body)
        }
        exop::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_ATTACKER_LIST => {
            crate::game_loop::siege::castle_war::handle_attacker_list(world, client_id, ex_body)
        }
        exop::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_DEFENDER_LIST => {
            crate::game_loop::siege::castle_war::handle_defender_list(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_MERCENARY_MEMBER_LIST => {
            crate::game_loop::siege::castle_war::handle_member_list(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN => {
            crate::game_loop::siege::castle_war::handle_member_join(world, client_id, ex_body)
        }
        exop::EX_OLYMPIAD_MATCH_MAKING => {
            crate::game_loop::olympiad::match_making::handle_match_making(world, client_id)
        }
        exop::EX_OLYMPIAD_MATCH_MAKING_CANCEL => {
            crate::game_loop::olympiad::match_making::handle_match_making_cancel(
                world, client_id, ex_body,
            )
        }
        exop::EX_OLYMPIAD_UI => {
            crate::game_loop::olympiad::match_making::handle_ui(world, client_id)
        }
        exop::EX_UPGRADE_SYSTEM_REQUEST => {
            crate::game_loop::items::equipment_upgrade::handle_upgrade(world, client_id, ex_body)
        }
        exop::EX_UPGRADE_SYSTEM_NORMAL_REQUEST => {
            crate::game_loop::items::equipment_upgrade::handle_normal_upgrade(
                world, client_id, ex_body,
            )
        }
        exop::EX_ENCHANT_ONE => {
            crate::game_loop::items::compound::handle_push_one(world, client_id, ex_body)
        }
        exop::EX_ENCHANT_ONE_REMOVE => {
            crate::game_loop::items::compound::handle_remove_one(world, client_id, ex_body)
        }
        exop::EX_ENCHANT_TWO => {
            crate::game_loop::items::compound::handle_push_two(world, client_id, ex_body)
        }
        exop::EX_ENCHANT_TWO_REMOVE => {
            crate::game_loop::items::compound::handle_remove_two(world, client_id, ex_body)
        }
        exop::EX_ENCHANT_CLOSE => crate::game_loop::items::compound::handle_close(world, client_id),
        exop::EX_ENCHANT_TRY => crate::game_loop::items::compound::handle_try(world, client_id),
        exop::EX_ENCHANT_RETRY_TO_PUT_ITEMS => {
            crate::game_loop::items::compound::handle_retry(world, client_id, ex_body)
        }
        exop::EX_TRY_TO_PUT_SHAPE_SHIFTING_TARGET_ITEM => {
            crate::game_loop::items::appearance::handle_put_target(world, client_id, ex_body)
        }
        exop::EX_TRY_TO_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM => {
            crate::game_loop::items::appearance::handle_put_extract(world, client_id, ex_body)
        }
        exop::EX_CANCEL_SHAPE_SHIFTING => {
            crate::game_loop::items::appearance::handle_cancel(world, client_id)
        }
        exop::EX_REQUEST_SHAPE_SHIFTING => {
            crate::game_loop::items::appearance::handle_shape_shift(world, client_id, ex_body)
        }
        exop::EX_MENTOR_ADD => crate::game_loop::social::mentoring::handle_confirm_mentee_add(
            world, client_id, ex_body,
        ),
        exop::EX_MENTOR_CANCEL => {
            crate::game_loop::social::mentoring::handle_mentor_cancel(world, client_id, ex_body)
        }
        exop::EX_MENTOR_LIST => {
            crate::game_loop::social::mentoring::handle_mentor_list(world, client_id)
        }
        exop::EX_REQUEST_MENTOR_ADD => {
            crate::game_loop::social::mentoring::handle_mentee_add(world, client_id, ex_body)
        }
        exop::EX_MENTEE_WAITING_LIST => {
            crate::game_loop::social::mentoring::handle_mentee_waiting_list(
                world, client_id, ex_body,
            )
        }
        exop::EX_2ND_PASSWORD_CHECK => super::secondary_auth::handle_check(world, client_id),
        exop::EX_2ND_PASSWORD_VERIFY => {
            super::secondary_auth::handle_verify(world, client_id, ex_body)
        }
        exop::EX_2ND_PASSWORD_REQ => super::secondary_auth::handle_req(world, client_id, ex_body),
        exop::EX_REQUEST_COMMISSION_ITEM_LIST | exop::EX_REQUEST_COMMISSION_REGISTERED_ITEM => {
            crate::game_loop::commerce::commission::handle_closed_request(
                world, client_id, ex_body, 0,
            )
        }
        exop::EX_REQUEST_COMMISSION_INFO => {
            crate::game_loop::commerce::commission::handle_closed_request(
                world, client_id, ex_body, 4,
            )
        }
        exop::EX_REQUEST_COMMISSION_DELETE
        | exop::EX_REQUEST_COMMISSION_BUY_INFO
        | exop::EX_REQUEST_COMMISSION_BUY_ITEM => {
            crate::game_loop::commerce::commission::handle_closed_request(
                world, client_id, ex_body, 8,
            )
        }
        exop::EX_REQUEST_COMMISSION_REGISTER => {
            crate::game_loop::commerce::commission::handle_register(world, client_id, ex_body)
        }
        exop::EX_REQUEST_COMMISSION_CANCEL => {
            crate::game_loop::commerce::commission::handle_cancel(world, client_id)
        }
        exop::EX_REQUEST_COMMISSION_SEARCH => {
            crate::game_loop::commerce::commission::handle_list(world, client_id, ex_body)
        }
        exop::EX_BR_GAME_POINT_REQ => {
            crate::game_loop::commerce::prime_shop::handle_game_point(world, client_id)
        }
        exop::EX_BR_PRODUCT_LIST_REQ => {
            crate::game_loop::commerce::prime_shop::handle_product_list(world, client_id, ex_body)
        }
        exop::EX_BR_PRODUCT_INFO_REQ => {
            crate::game_loop::commerce::prime_shop::handle_product_info(world, client_id, ex_body)
        }
        exop::EX_BR_BUY_PRODUCT_REQ => {
            crate::game_loop::commerce::prime_shop::handle_buy_product(world, client_id, ex_body)
        }
        exop::EX_BR_RECENT_PRODUCT_REQ => {
            crate::game_loop::commerce::prime_shop::handle_recent_product_list(world, client_id)
        }
        exop::EX_BR_BUY_PRODUCT_GIFT_REQ => {
            crate::game_loop::commerce::prime_shop::handle_present_buy_product(
                world, client_id, ex_body,
            )
        }
        exop::EX_GETON_SHUTTLE => {
            crate::game_loop::space::shuttles::handle_get_on(world, client_id, ex_body)
        }
        exop::EX_GETOFF_SHUTTLE => {
            crate::game_loop::space::shuttles::handle_get_off(world, client_id, ex_body)
        }
        exop::EX_MOVE_TO_LOCATION_IN_SHUTTLE => {
            crate::game_loop::space::shuttles::handle_move_in_shuttle(world, client_id, ex_body)
        }
        exop::EX_CAN_NOT_MOVE_ANYMORE_IN_SHUTTLE => {
            crate::game_loop::space::shuttles::handle_cannot_move_anymore(world, client_id, ex_body)
        }
        exop::EX_MOVE_TO_LOCATION_AIRSHIP => {
            crate::game_loop::space::boats::handle_move_airship(world, client_id, ex_body)
        }
        exop::EX_REQUEST_BASE_ATTRIBUTE_CANCEL => {
            crate::game_loop::items::attribute::handle_remove_item_attribute(
                world, client_id, ex_body,
            )
        }
        exop::EX_CHOOSE_INVENTORY_ATTRIBUTE_ITEM => {
            crate::game_loop::items::attribute::handle_enchant_item_attribute(
                world, client_id, ex_body,
            )
        }
        exop::EX_CHANGE_ATTRIBUTE_ITEM => {
            crate::game_loop::items::attribute::handle_change_attribute_target(
                world, client_id, ex_body,
            )
        }
        exop::EX_REQUEST_CHANGE_ATTRIBUTE => {
            crate::game_loop::items::attribute::handle_change_attribute(world, client_id, ex_body)
        }
        exop::EX_CHANGE_ATTRIBUTE_CANCEL => {
            crate::game_loop::items::attribute::handle_change_attribute_cancel(world, client_id)
        }
        exop::EX_REQUEST_CRYSTALITEM_CANCEL => {
            crate::game_loop::items::crystallize::handle_crystallize_cancel(world, client_id)
        }
        exop::EX_PCCAFE_COUPON_USE => {
            let code = commons::network::PacketReader::new(ex_body).read_string();
            tracing::info!(
                "C5: RequestPCCafeCouponUse: S: {}",
                code.unwrap_or_default()
            );
        }
        exop::EX_CREATE_PLEDGE => {
            crate::game_loop::clans::handle_create_pledge(world, client_id, ex_body)
        }
        exop::EX_INTERACT_MODIFY => {
            crate::game_loop::character::client_settings::handle_interact_modify(
                world, client_id, ex_body,
            )
        }
        exop::EX_OPEN_HTML => {
            crate::game_loop::character::pc_cafe::handle_open_html(world, client_id, ex_body)
        }
        exop::EX_PARTY_MATCHING_ROOM_HISTORY => {
            crate::game_loop::party::rooms::handle_party_matching_history(world, client_id)
        }
        exop::EX_PARTY_ROOM_ANNOUNCE => {
            crate::game_loop::party::rooms::handle_party_matching_announce(world, client_id)
        }
        exop::EX_REQUEST_INVITE_PARTY => {
            crate::game_loop::party::invite::handle_new_invite_party_inquiry(
                world, client_id, ex_body,
            )
        }
        exop::EX_SET_PLEDGE_CREST_PRESET => {
            crate::game_loop::clans::handle_set_pledge_crest_preset(world, client_id, ex_body)
        }
        exop::EX_GET_PLEDGE_CREST_PRESET => {
            crate::game_loop::clans::handle_get_pledge_crest_preset(world, client_id, ex_body)
        }
        exop::EX_SET_STATUS_BONUS => {
            crate::game_loop::character::status_bonus::handle_set_status_bonus(
                world, client_id, ex_body,
            )
        }
        exop::EX_RESET_STATUS_BONUS => {
            crate::game_loop::character::status_bonus::handle_reset_status_bonus(world, client_id)
        }
        exop::EX_MULTI_SELL_LIST => {
            crate::game_loop::commerce::multisell::handle_multisell_list(world, client_id, ex_body)
        }
        exop::EX_SAVE_ITEM_ANNOUNCE_SETTING => {
            crate::game_loop::character::client_settings::handle_save_item_announce_setting(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_CHARACTER_NAME_CREATABLE => {
            lobby::handle_request_character_name_creatable(world, client_id, ex_body)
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
        exop::REQUEST_CONFIRM_TARGET_ITEM => {
            augment::handle_confirm_target_item(world, client_id, ex_body)
        }
        exop::REQUEST_CONFIRM_GEMSTONE => {
            augment::handle_confirm_gemstone(world, client_id, ex_body)
        }
        exop::REQUEST_CONFIRM_CANCEL_ITEM => {
            augment::handle_confirm_cancel_item(world, client_id, ex_body)
        }
        // RequestManorList (IN_GAME): the castles that offer a manor — the seed
        // catalogue's castles when manor is enabled, else an empty list.
        exop::REQUEST_MANOR_LIST => {
            let castle_ids = if world.cfg.general.allow_manor {
                world.data.manor.manor_castle_ids()
            } else {
                Vec::new()
            };
            if let Some(cs @ ClientSession::InGame(_)) = world.clients.get(&client_id) {
                cs.send(server_packets::ex_send_manor_list(&castle_ids));
            }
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
        // EndScenePlayer / RequestExEscapeScene (IN_GAME): a cinematic ended
        // on its own, or the player pressed Esc during an escapable one
        // (`//playmovie` is the only movie route on this dist).
        exop::END_SCENE_PLAYER => {
            crate::game_loop::admin::effects::handle_end_scene_player(world, client_id, ex_body);
        }
        exop::REQUEST_EX_ESCAPE_SCENE => {
            crate::game_loop::admin::effects::handle_escape_scene(world, client_id);
        }
        // RequestUserBanInfo (IN_GAME): consumed silently, which is exactly
        // what Java does — `ExClientPackets` registers it as
        // `EX_USER_BAN_INFO(0x160, null, IN_GAME)`, a **null** handler
        // factory. Its answer `ExUserBanInfo` (0xFE 0x1D1) exists only as a
        // `ServerPackets` enum entry: no such class is in the tree, so nothing
        // upstream ever builds or sends one. There is nothing here to port
        // (verified 2026-08-07).
        exop::REQUEST_USER_BAN_INFO => {}
        // Sayune (IN_GAME): the jump button, and each hop after it.
        exop::REQUEST_FLY_MOVE_START => {
            crate::game_loop::space::sayune::handle_request_fly_move_start(world, client_id);
        }
        exop::REQUEST_FLY_MOVE => {
            crate::game_loop::space::sayune::handle_request_fly_move(world, client_id, ex_body);
        }
        // RequestChangeToAwakenedClass (IN_GAME): the awakening dialog's answer.
        exop::REQUEST_CHANGE_TO_AWAKENED_CLASS => {
            crate::game_loop::quests::dispatch::handle_request_change_to_awakened_class(
                world, client_id, ex_body,
            );
        }
        // Essence class transfer (IN_GAME): the window's pick, and the
        // button's verify request.
        exop::EX_REQUEST_CLASS_CHANGE => {
            crate::game_loop::character::class_change::handle_ex_request_class_change(
                world, client_id, ex_body,
            );
        }
        exop::EX_REQUEST_CLASS_CHANGE_VERIFYING => {
            crate::game_loop::character::class_change::handle_ex_request_class_change_verifying(
                world, client_id, ex_body,
            );
        }
        // The class-change coupon's confirm (IN_GAME).
        exop::EX_CLASS_CHANGE => {
            crate::game_loop::character::class_coupon::handle_ex_class_change(
                world, client_id, ex_body,
            );
        }
        // ExSendClientIni (AUTHENTICATED): the client reports its client.ini
        // after auth; Mobius registers a null handler, so consume it silently.
        exop::EX_SEND_CLIENT_INI => {}
        // RequestBRVersion (CONNECTED, AUTHENTICATED): `ExBRVersion` with the
        // world exchange on.
        exop::EX_BR_VERSION => {
            crate::game_loop::commerce::world_exchange::handle_br_version(world, client_id);
        }
        // The relic window (IN_GAME). Closing it does nothing in Java.
        exop::EX_RELICS_OPEN_UI => {
            crate::game_loop::character::relics::handle_open_ui(world, client_id);
        }
        exop::EX_RELICS_CLOSE_UI => {}
        exop::EX_RELICS_ACTIVE => {
            crate::game_loop::character::relics::handle_active(world, client_id, ex_body);
        }
        exop::EX_RELICS_SUMMON_LIST => {
            crate::game_loop::character::relics::handle_summon_list(world, client_id);
        }
        exop::EX_RELICS_PROB_LIST => {
            crate::game_loop::character::relics::handle_prob_list(world, client_id, ex_body);
        }
        exop::EX_RELICS_SUMMON => {
            crate::game_loop::character::relics::handle_summon(world, client_id, ex_body);
        }
        exop::EX_RELICS_ID_SUMMON => {
            crate::game_loop::character::relics::handle_id_summon(world, client_id, ex_body);
        }
        exop::EX_RELICS_SUMMON_CLOSE_UI => {
            crate::game_loop::character::relics::handle_summon_close_ui(world, client_id);
        }
        exop::EX_RELICS_COMBINATION => {
            crate::game_loop::character::relics::handle_combination(world, client_id, ex_body);
        }
        exop::EX_RELICS_COMBINATION_COMPLETE => {
            crate::game_loop::character::relics::handle_combination_complete(world, client_id);
        }
        exop::EX_RELICS_CONFIRM_COMBINATION => {
            crate::game_loop::character::relics::handle_confirm_combination(
                world, client_id, ex_body,
            );
        }
        exop::EX_RELICS_UPGRADE => {
            crate::game_loop::character::relics::handle_upgrade(world, client_id, ex_body);
        }
        exop::EX_RELICS_EXCHANGE => {
            crate::game_loop::character::relics::handle_exchange(world, client_id, ex_body);
        }
        exop::EX_RELICS_EXCHANGE_CONFIRM => {
            crate::game_loop::character::relics::handle_exchange_confirm(world, client_id, ex_body);
        }
        // The Aden laboratory (IN_GAME).
        exop::EX_ADENLAB_BOSS_LIST => {
            crate::game_loop::character::aden_lab::handle_boss_list(world, client_id, ex_body);
        }
        exop::EX_ADENLAB_UNLOCK_BOSS => {
            crate::game_loop::character::aden_lab::handle_boss_unlock(world, client_id, ex_body);
        }
        exop::EX_ADENLAB_BOSS_INFO => {
            crate::game_loop::character::aden_lab::handle_boss_info(world, client_id, ex_body);
        }
        exop::EX_ADENLAB_NORMAL_SLOT => {
            crate::game_loop::character::aden_lab::handle_normal_slot(world, client_id, ex_body);
        }
        exop::EX_ADENLAB_NORMAL_PLAY => {
            crate::game_loop::character::aden_lab::handle_normal_play(world, client_id, ex_body);
        }
        exop::EX_ADENLAB_SPECIAL_SLOT => {
            crate::game_loop::character::aden_lab::handle_special_slot(world, client_id, ex_body);
        }
        exop::EX_ADENLAB_SPECIAL_PROB => {
            crate::game_loop::character::aden_lab::handle_special_prob(world, client_id, ex_body);
        }
        exop::EX_ADENLAB_SPECIAL_PLAY => {
            crate::game_loop::character::aden_lab::handle_special_play(world, client_id, ex_body);
        }
        exop::EX_ADENLAB_SPECIAL_FIX => {
            crate::game_loop::character::aden_lab::handle_special_fix(world, client_id, ex_body);
        }
        exop::EX_ADENLAB_TRANSCEND_ENCHANT => {
            crate::game_loop::character::aden_lab::handle_transcendent_enchant(
                world, client_id, ex_body,
            );
        }
        exop::EX_ADENLAB_TRANSCEND_PROB => {
            crate::game_loop::character::aden_lab::handle_transcendent_prob(
                world, client_id, ex_body,
            );
        }
        // The achievement box (IN_GAME).
        exop::EX_STEADY_BOX_LOAD => {
            crate::game_loop::character::achievement_box::handle_load(world, client_id, ex_body);
        }
        exop::EX_STEADY_OPEN_SLOT => {
            crate::game_loop::character::achievement_box::handle_open_slot(
                world, client_id, ex_body,
            );
        }
        exop::EX_STEADY_OPEN_BOX => {
            crate::game_loop::character::achievement_box::handle_open_box(
                world, client_id, ex_body,
            );
        }
        exop::EX_STEADY_GET_REWARD => {
            crate::game_loop::character::achievement_box::handle_get_reward(
                world, client_id, ex_body,
            );
        }
        // The Underground Labyrinth (IN_GAME).
        exop::EX_PRISON_USER_INFO => {
            crate::game_loop::character::prison::handle_user_info(world, client_id, ex_body);
        }
        exop::EX_PRISON_USER_DONATION => {
            crate::game_loop::character::prison::handle_donation(world, client_id, ex_body);
        }
        // Random craft (IN_GAME).
        exop::EX_CRAFT_EXTRACT => {
            crate::game_loop::character::random_craft::handle_extract(world, client_id, ex_body);
        }
        exop::EX_CRAFT_RANDOM_INFO => {
            crate::game_loop::character::random_craft::handle_info(world, client_id, ex_body);
        }
        exop::EX_CRAFT_RANDOM_LOCK_SLOT => {
            crate::game_loop::character::random_craft::handle_lock_slot(world, client_id, ex_body);
        }
        exop::EX_CRAFT_RANDOM_REFRESH => {
            crate::game_loop::character::random_craft::handle_refresh(world, client_id, ex_body);
        }
        exop::EX_CRAFT_RANDOM_MAKE => {
            crate::game_loop::character::random_craft::handle_make(world, client_id, ex_body);
        }
        exop::EX_CRAFT_SLOT_PROB_LIST => {
            crate::game_loop::character::random_craft::handle_slot_prob_list(
                world, client_id, ex_body,
            );
        }
        // The world exchange window (IN_GAME).
        exop::EX_WORLD_EXCHANGE_ITEM_LIST => {
            crate::game_loop::commerce::world_exchange::handle_item_list(world, client_id, ex_body);
        }
        exop::EX_WORLD_EXCHANGE_REGI_ITEM => {
            crate::game_loop::commerce::world_exchange::handle_register_item(
                world, client_id, ex_body,
            );
        }
        exop::EX_WORLD_EXCHANGE_BUY_ITEM => {
            crate::game_loop::commerce::world_exchange::handle_buy_item(world, client_id, ex_body);
        }
        exop::EX_WORLD_EXCHANGE_SETTLE_LIST => {
            crate::game_loop::commerce::world_exchange::handle_settle_list(world, client_id);
        }
        exop::EX_WORLD_EXCHANGE_SETTLE_RECV_RESULT => {
            crate::game_loop::commerce::world_exchange::handle_settle_recv_result(
                world, client_id, ex_body,
            );
        }
        exop::EX_WORLD_EXCHANGE_AVERAGE_PRICE => {
            crate::game_loop::commerce::world_exchange::handle_average_price(
                world, client_id, ex_body,
            );
        }
        exop::EX_WORLD_EXCHANGE_TOTAL_LIST => {
            crate::game_loop::commerce::world_exchange::handle_total_list(
                world, client_id, ex_body,
            );
        }
        exop::EX_WRITE_HERO_WORDS => {
            crate::game_loop::olympiad::handle_write_hero_words(world, client_id, ex_body)
        }
        exop::EX_ANSWER_COUPLE_ACTION => {
            super::couple_action::handle_answer_couple_action(world, client_id, ex_body)
        }
        exop::EX_SEED_PHASE => {
            if world.player_oid(client_id).is_some() {
                crate::game_loop::helpers::send_to_client(
                    world,
                    client_id,
                    server_packets::ex_show_seed_map_info(),
                );
            }
        }
        exop::EX_POST_ITEM_FEE => {
            crate::game_loop::mail::handle_post_item_fee(world, client_id, ex_body)
        }
        // `BrEventRankerList`: answered on the client, player or not.
        exop::EX_BR_LOAD_EVENT_TOP_RANKERS_REQ => {
            let mut r = commons::network::PacketReader::new(ex_body);
            if let (Some(event_id), Some(day), Some(_)) = (r.read_i32(), r.read_i32(), r.read_i32())
            {
                crate::game_loop::helpers::send_to_client(
                    world,
                    client_id,
                    server_packets::ex_br_load_event_top_rankers(event_id, day),
                );
            }
        }
        exop::EX_QUEST_NPC_LOG_LIST => {
            crate::game_loop::quests::dispatch::handle_add_expand_quest_alarm(
                world, client_id, ex_body,
            )
        }
        exop::EX_ADD_POST_FRIEND => {
            crate::game_loop::social::contacts::handle_add_contact(world, client_id, ex_body)
        }
        exop::EX_DELETE_POST_FRIEND => {
            crate::game_loop::social::contacts::handle_delete_contact(world, client_id, ex_body)
        }
        exop::EX_SHOW_POST_FRIEND => {
            crate::game_loop::social::contacts::handle_show_contact_list(world, client_id)
        }
        exop::EX_FRIEND_DETAIL_INFO => {
            crate::game_loop::social::friends::handle_friend_detail_info(world, client_id, ex_body)
        }
        exop::EX_UPDATE_FRIEND_MEMO | exop::EX_UPDATE_BLOCK_MEMO => {
            crate::game_loop::social::friends::handle_update_friend_memo(world, client_id, ex_body)
        }
        exop::EX_FRIEND_LIST_FOR_POSTBOX => {
            crate::game_loop::social::friends::handle_friend_list_extended(world, client_id)
        }
        exop::EX_SHOW_AGIT_INFO => {
            crate::game_loop::clans::hall_auction::handle_all_agit_info(world, client_id)
        }
        exop::EX_CHANGE_NICKNAME_COLOR => {
            crate::game_loop::items::nickname_emote::handle_change_nickname_color(
                world, client_id, ex_body,
            )
        }
        exop::EX_REQUEST_RESET_NICKNAME => {
            crate::game_loop::items::nickname_emote::handle_reset_nickname(world, client_id)
        }
        // Handlers that only log in Java.
        exop::EX_FISH_RANKING | exop::EX_CHANGE_NAME | exop::EX_GET_BOSS_RECORD => {}
        // Essence's null-handler IN_GAME reports: consumed silently.
        exop::EX_BLOCK_PACKET_FOR_AD
        | exop::EX_NET_LATENCY
        | exop::EX_TIMER_CHECK
        | exop::EX_PACKETREADCOUNTPERSECOND
        | exop::EX_PREPARE_LOGIN
        | exop::EX_CHECK_CLIENT_INFO
        | exop::EX_USER_BOOKMARK => {}
        // RequestHardWareInfo: store the client's hardware fingerprint. The
        // checks on it are `EnterWorld`'s delayed ones.
        exop::REQUEST_HARDWARE_INFO => {
            if let Some(hw) = cp::session::HardwareInfo::read(ex_body) {
                world.hwids.insert(client_id, hw);
            }
        }
        // Olympiad observer mode (G25): leave observing, or (re)open the
        // ongoing-match list. The list request/refresh just re-sends it.
        exop::REQUEST_OLYMPIAD_OBSERVER_END => {
            if let Some(ClientSession::InGame(session)) = world.clients.get(&client_id) {
                let player = session.player_object_id();
                if crate::game_loop::olympiad::is_observing(world, player) {
                    crate::game_loop::olympiad::leave_observer(world, client_id, player);
                } else {
                    // Java's `else`: `ExOlympiadMode(NONE)`.
                    crate::game_loop::helpers::send_to_client(
                        world,
                        client_id,
                        crate::network::server_packets::ex_olympiad_mode(0),
                    );
                }
            }
        }
        // `RequestOlympiadMatchList` runs the `arenalist` bypass handler, which
        // no script registers: a no-op. The refresh sends the list.
        exop::REQUEST_OLYMPIAD_MATCH_LIST => {}
        exop::REQUEST_EX_OLYMPIAD_MATCH_LIST_REFRESH => {
            crate::game_loop::olympiad::send_match_list(world, client_id);
        }
        // RequestExMagicSkillUseGround (IN_GAME): a GROUND-target cast aimed
        // at a world position (G19).
        exop::REQUEST_CURSED_WEAPON_LIST => {
            crate::game_loop::items::cursed_weapon::handle_request_list(world, client_id)
        }
        exop::REQUEST_CURSED_WEAPON_LOCATION => {
            crate::game_loop::items::cursed_weapon::handle_request_location(world, client_id)
        }
        exop::SET_PRIVATE_STORE_WHOLE_MSG => {
            crate::game_loop::commerce::private_store::handle_set_whole_msg(
                world, client_id, ex_body,
            )
        }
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
        exop::EX_SKILL_ENCHANT_INFO => {
            crate::game_loop::skills::enchant::handle_request_skill_enchant_info(
                world, client_id, ex_body,
            )
        }
        exop::EX_SKILL_ENCHANT_CHARGE => {
            crate::game_loop::skills::enchant::handle_request_skill_enchant_charge(
                world, client_id, ex_body,
            )
        }
        exop::EX_EXTRACT_SKILL_ENCHANT => {
            crate::game_loop::skills::enchant::handle_request_extract_skill_enchant(
                world, client_id, ex_body,
            )
        }
        exop::EX_REQUEST_SKILL_ENCHANT_CONFIRM => {
            crate::game_loop::skills::enchant::handle_request_skill_enchant_confirm(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_DUEL_START => duel::handle_request_duel_start(world, client_id, ex_body),
        exop::REQUEST_DUEL_ANSWER_START => {
            duel::handle_request_duel_answer(world, client_id, ex_body)
        }
        exop::REQUEST_DUEL_SURRENDER => duel::handle_request_duel_surrender(world, client_id),
        exop::REQUEST_SAVE_INVENTORY_ORDER => {
            handle_request_save_inventory_order(world, client_id, ex_body)
        }
        // RequestExRqItemLink (IN_GAME): the "?" on a shift-clicked item link
        // in chat was clicked; answer with that item's row.
        exop::REQUEST_EX_RQ_ITEM_LINK => {
            crate::game_loop::social::chat::handle_request_item_link(world, client_id, ex_body)
        }
        // RequestStopMove (IN_GAME): empty body; stop the walk at the current spot.
        exop::REQUEST_STOP_MOVE => handle_request_stop_move(world, client_id),
        // ExSendSelectedQuestZoneID (IN_GAME): store the selected quest zone id.
        exop::EX_SEND_SELECTED_QUEST_ZONE_ID => {
            handle_ex_send_selected_quest_zone_id(world, client_id, ex_body)
        }
        // RequestAllCastleInfo / RequestAllFortressInfo (IN_GAME): the world
        // map window asking for the ownership overlays. Java also refreshes
        // the requester's PartyMemberPosition on the castle request (the map
        // shows party member dots).
        exop::REQUEST_ALL_CASTLE_INFO => {
            if let Some(cs @ ClientSession::InGame(session)) = world.clients.get(&client_id) {
                cs.send(server_packets::ex_show_castle_info(world));
                let player_id = session.player_object_id();
                if let Some(&crate::model::components::social::PartyRef(party_id)) =
                    world.objects.get_component(&player_id)
                    && let Some(party) = world.parties.get(&party_id)
                {
                    let locations: Vec<(i32, i32, i32, i32)> = party
                        .members
                        .iter()
                        .filter_map(|&m| {
                            world
                                .objects
                                .get_component::<crate::model::components::space::Position>(&m)
                                .map(|p| (m, p.x, p.y, p.z))
                        })
                        .collect();
                    cs.send(server_packets::party_member_position(&locations));
                }
            }
        }
        exop::REQUEST_ALL_FORTRESS_INFO => {
            crate::game_loop::siege::fort_info::handle_all_fortress_info(world, client_id)
        }
        exop::EX_SHOW_FORTRESS_SIEGE_INFO => {
            crate::game_loop::siege::fort_info::handle_fortress_siege_info(world, client_id)
        }
        exop::EX_SHOW_FORTRESS_MAP_INFO => {
            crate::game_loop::siege::fort_info::handle_fortress_map_info(world, client_id, ex_body)
        }
        // `RequestPVPMatchRecord` and `RequestRaidServerInfo` run nothing.
        exop::EX_REQUEST_PVPMATCH_RECORD | exop::EX_RAID_SERVER_INFO => {}
        // `RequestAlchemySkillList` answers an Ertheia only, and no Essence
        // class is one. For one, `ExAlchemySkillList` would throw: the dist
        // has no Alchemy Cube skill (17943).
        exop::EX_ALCHEMY_SKILL_LIST => {}
        exop::EX_BLOCK_DETAIL_INFO => {
            crate::game_loop::social::friends::handle_block_detail_info(world, client_id, ex_body)
        }
        exop::EX_RAID_BOSS_SPAWN_INFO => {
            crate::game_loop::npc::bosses::boss_respawn::handle_raid_boss_spawn_info(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_AUTO_SOULSHOT => {
            crate::game_loop::items::handle_request_auto_soul_shot(world, client_id, ex_body)
        }
        // ExRequestAutoFish (IN_GAME): `readByte() != 0` starts, zero stops.
        exop::REQUEST_EX_AUTO_FISH => {
            if let (Some(&flag), Some(ClientSession::InGame(s))) =
                (ex_body.first(), world.clients.get(&client_id))
            {
                let player = s.player_object_id();
                crate::game_loop::activities::fishing::handle_auto_fish(world, player, flag != 0);
            }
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
        exop::REQUEST_BID_ITEM_AUCTION => item_auction::on_request_bid(world, client_id, ex_body),
        exop::REQUEST_INFO_ITEM_AUCTION => item_auction::on_request_info(world, client_id, ex_body),
        exop::REQUEST_EX_ADD_ENCHANT_SCROLL_ITEM => {
            enchant::handle_add_scroll(world, client_id, ex_body)
        }
        exop::EX_BLESS_OPTION_PUT_ITEM => {
            crate::game_loop::items::blessing::handle_put_item(world, client_id, ex_body)
        }
        exop::EX_BLESS_OPTION_ENCHANT => {
            crate::game_loop::items::blessing::handle_enchant(world, client_id, ex_body)
        }
        exop::EX_BLESS_OPTION_CANCEL => {
            crate::game_loop::items::blessing::handle_cancel(world, client_id)
        }
        exop::EX_BLESS_OPTION_PROB_LIST => {
            crate::game_loop::items::blessing::handle_prob_list(world, client_id, ex_body)
        }
        exop::REQUEST_PLEDGE_BONUS_OPEN => {
            crate::game_loop::clans::reward::handle_bonus_open(world, client_id)
        }
        exop::REQUEST_PLEDGE_BONUS_REWARD_LIST => {
            crate::game_loop::clans::reward::handle_bonus_reward_list(world, client_id)
        }
        exop::REQUEST_PLEDGE_BONUS_REWARD => {
            crate::game_loop::clans::reward::handle_bonus_reward(world, client_id, ex_body)
        }
        exop::REQUEST_EX_PLEDGE_V3_INFO => {
            crate::game_loop::clans::pledge_v3::handle_v3_info(world, client_id, ex_body)
        }
        exop::REQUEST_EX_PLEDGE_ENEMY_INFO_LIST => {
            crate::game_loop::clans::pledge_v3::handle_enemy_info_list(world, client_id, ex_body)
        }
        exop::REQUEST_EX_PLEDGE_ENEMY_REGISTER => {
            crate::game_loop::clans::pledge_v3::handle_enemy_register(world, client_id, ex_body)
        }
        exop::REQUEST_EX_PLEDGE_ENEMY_DELETE => {
            crate::game_loop::clans::pledge_v3::handle_enemy_delete(world, client_id, ex_body)
        }
        exop::REQUEST_EX_PLEDGE_V3_SET_ANNOUNCE => {
            crate::game_loop::clans::pledge_v3::handle_set_announce(world, client_id, ex_body)
        }
        exop::REQUEST_EX_PLEDGE_DONATION_INFO => {
            crate::game_loop::clans::pledge_donation::handle_donation_info(world, client_id)
        }
        exop::REQUEST_EX_PLEDGE_DONATION_REQUEST => {
            crate::game_loop::clans::pledge_donation::handle_donation_request(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_EX_PLEDGE_CONTRIBUTION_LIST => {
            crate::game_loop::clans::pledge_donation::handle_contribution_list(world, client_id)
        }
        exop::EX_REQUEST_ACTIVATE_AUTO_SHORTCUT => {
            crate::game_loop::automation::auto_shortcuts::handle_activate_auto_shortcut(
                world, client_id, ex_body,
            )
        }
        exop::EX_AUTO_PLAY_SETTING => {
            crate::game_loop::automation::play::handle_auto_play_setting(world, client_id, ex_body)
        }
        exop::EX_REQUEST_TELEPORT => {
            crate::game_loop::space::teleport_list::handle_request_teleport(
                world, client_id, ex_body,
            )
        }
        exop::EX_PET_EQUIP_ITEM => {
            crate::game_loop::servitor::pet_equip::handle_pet_equip_item(world, client_id, ex_body)
        }
        exop::EX_PET_UNEQUIP_ITEM => {
            crate::game_loop::servitor::pet_equip::handle_pet_unequip_item(
                world, client_id, ex_body,
            )
        }
        exop::EX_MISSION_LEVEL_REWARD_LIST => {
            crate::game_loop::character::mission_level::handle_reward_list(world, client_id)
        }
        exop::EX_MISSION_LEVEL_RECEIVE_REWARD => {
            crate::game_loop::character::mission_level::handle_receive_reward(
                world, client_id, ex_body,
            )
        }
        exop::EX_MISSION_LEVEL_JUMP_LEVEL => {
            crate::game_loop::character::mission_level::handle_jump_level(world, client_id)
        }
        exop::EX_PURCHASE_LIMIT_SHOP_ITEM_LIST => {
            crate::game_loop::commerce::limit_shop::handle_list(world, client_id, ex_body)
        }
        exop::EX_PURCHASE_LIMIT_SHOP_ITEM_BUY => {
            crate::game_loop::commerce::limit_shop::handle_buy(world, client_id, ex_body)
        }
        exop::EX_PURCHASE_LIMIT_CRAFT_ITEM => {
            crate::game_loop::commerce::limit_shop::handle_craft(world, client_id, ex_body)
        }
        exop::EX_COLLECTION_OPEN_UI => {
            crate::game_loop::character::collections::handle_open_ui(world, client_id)
        }
        exop::EX_COLLECTION_CLOSE_UI => {
            crate::game_loop::character::collections::handle_close_ui(world, client_id)
        }
        exop::EX_COLLECTION_LIST => {
            crate::game_loop::character::collections::handle_list(world, client_id, ex_body)
        }
        exop::EX_COLLECTION_UPDATE_FAVORITE => {
            crate::game_loop::character::collections::handle_update_favorite(
                world, client_id, ex_body,
            )
        }
        exop::EX_COLLECTION_FAVORITE_LIST => {
            crate::game_loop::character::collections::handle_favorite_list(world, client_id)
        }
        exop::EX_COLLECTION_SUMMARY => {
            crate::game_loop::character::collections::handle_summary(world, client_id)
        }
        exop::EX_COLLECTION_REGISTER => {
            crate::game_loop::character::collections::handle_register(world, client_id, ex_body)
        }
        exop::EX_COLLECTION_RECEIVE_REWARD => {
            crate::game_loop::character::collections::handle_receive_reward(
                world, client_id, ex_body,
            )
        }
        exop::EX_SUBJUGATION_LIST => {
            crate::game_loop::character::subjugation::handle_list(world, client_id)
        }
        exop::EX_RANKING_CHAR_INFO => {
            crate::game_loop::upkeep::ranking::handle_char_info(world, client_id)
        }
        exop::EX_RANKING_CHAR_HISTORY => {
            crate::game_loop::upkeep::ranking::handle_char_history(world, client_id)
        }
        exop::EX_RANKING_CHAR_RANKERS => {
            crate::game_loop::upkeep::ranking::handle_char_rankers(world, client_id, ex_body)
        }
        exop::EX_RANKING_CHAR_SPAWN_BUFFZONE_NPC => {
            crate::game_loop::upkeep::ranking_power::handle_spawn_request(world, client_id)
        }
        exop::EX_L2PASS_INFO => {
            crate::game_loop::character::hunt_pass::handle_info(world, client_id, ex_body)
        }
        exop::EX_L2PASS_REQUEST_REWARD => {
            crate::game_loop::character::hunt_pass::handle_reward(world, client_id, ex_body)
        }
        exop::EX_L2PASS_REQUEST_REWARD_ALL => {
            crate::game_loop::character::hunt_pass::handle_reward_all(world, client_id, ex_body)
        }
        exop::EX_L2PASS_BUY_PREMIUM => {
            crate::game_loop::character::hunt_pass::handle_buy_premium(world, client_id, ex_body)
        }
        exop::EX_SAYHAS_SUPPORT_TOGGLE => {
            crate::game_loop::character::hunt_pass::handle_sayha_toggle(world, client_id, ex_body)
        }
        exop::EX_TRAININGZONE_LEAVING => {
            crate::game_loop::character::training_camp::handle_room_end(world, client_id)
        }
        // Java reads both and does nothing.
        exop::EX_MAGICLAMP_GAME_INFO | exop::EX_MAGICLAMP_GAME_START => {}
        exop::EX_VIP_INFO => crate::game_loop::character::vip::handle_info(world, client_id),
        exop::EX_REQUEST_VIP_ATTENDANCE_ITEMLIST | exop::EX_VIP_ATTENDANCE_LIST => {
            crate::game_loop::character::attendance::handle_item_list(world, client_id)
        }
        exop::EX_REQUEST_VIP_ATTENDANCE_CHECK | exop::EX_VIP_ATTENDANCE_CHECK => {
            crate::game_loop::character::attendance::handle_check(world, client_id)
        }
        exop::EX_CAPTCHA_ANSWER => {
            crate::game_loop::character::captcha::handle_answer(world, client_id, ex_body)
        }
        exop::EX_REFRESH_CAPTCHA_IMAGE => {
            crate::game_loop::character::captcha::handle_refresh(world, client_id, ex_body)
        }
        exop::EX_BALROGWAR_TELEPORT => {
            crate::game_loop::space::teleport_list::handle_balrog_war_teleport(world, client_id)
        }
        exop::EX_BALROGWAR_SHOW_UI => {
            crate::game_loop::npc::bosses::balok::handle_show_ui(world, client_id)
        }
        exop::EX_BALROGWAR_SHOW_RANKING => {
            crate::game_loop::npc::bosses::balok::handle_show_ranking(world, client_id)
        }
        exop::EX_BALROGWAR_GET_REWARD => {
            crate::game_loop::npc::bosses::balok::handle_get_reward(world, client_id)
        }
        // `RequestLuckyGameStartInfo`: Java reads and does nothing.
        exop::EX_START_LUCKY_GAME => {}
        exop::EX_BETTING_LUCKY_GAME => {
            crate::game_loop::events::lucky_game::handle_play(world, client_id, ex_body)
        }
        exop::EX_REQUEST_BALTHUS_TOKEN => {
            crate::game_loop::events::balthus::handle_token(world, client_id)
        }
        exop::EX_CROSS_EVENT_DATA => {}
        exop::EX_CROSS_EVENT_INFO => {
            crate::game_loop::events::cross_event::handle_info(world, client_id)
        }
        exop::EX_CROSS_EVENT_NORMAL_REWARD => {
            crate::game_loop::events::cross_event::handle_normal_reward(world, client_id)
        }
        exop::EX_CROSS_EVENT_RARE_REWARD => {
            crate::game_loop::events::cross_event::handle_rare_reward(world, client_id)
        }
        exop::EX_CROSS_EVENT_RESET => {
            crate::game_loop::events::cross_event::handle_reset(world, client_id)
        }
        exop::EX_FESTIVAL_BM_INFO => {
            crate::game_loop::events::secret_shop::handle_info(world, client_id, ex_body)
        }
        exop::EX_FESTIVAL_BM_GAME => {
            crate::game_loop::events::secret_shop::handle_game(world, client_id)
        }
        exop::EX_ITEM_RESTORE_LIST => {
            crate::game_loop::events::black_coupon::handle_list(world, client_id, ex_body)
        }
        exop::EX_ITEM_RESTORE => {
            crate::game_loop::events::black_coupon::handle_restore(world, client_id, ex_body)
        }
        exop::EX_INZONE_RANKING_MY_INFO => {
            crate::game_loop::events::clan_dungeon::handle_my_info(world, client_id, ex_body)
        }
        exop::EX_INZONE_RANKING_LIST => {
            crate::game_loop::events::clan_dungeon::handle_list(world, client_id, ex_body)
        }
        exop::EX_PAYBACK_LIST => {
            crate::game_loop::events::golden_wheel::handle_list(world, client_id, ex_body)
        }
        exop::EX_PAYBACK_GIVE_REWARD => {
            crate::game_loop::events::golden_wheel::handle_give_reward(world, client_id, ex_body)
        }
        exop::EX_LETTER_COLLECTOR_TAKE_REWARD => {
            crate::game_loop::events::letter_collector::handle_take_reward(
                world, client_id, ex_body,
            )
        }
        exop::EX_UNIQUE_GACHA_OPEN => {
            crate::game_loop::events::unique_gacha::handle_open(world, client_id, ex_body)
        }
        exop::EX_UNIQUE_GACHA_GAME => {
            crate::game_loop::events::unique_gacha::handle_game(world, client_id, ex_body)
        }
        exop::EX_UNIQUE_GACHA_INVEN_ITEM_LIST => {
            crate::game_loop::events::unique_gacha::handle_inven_item_list(
                world, client_id, ex_body,
            )
        }
        exop::EX_UNIQUE_GACHA_INVEN_GET_ITEM => {
            crate::game_loop::events::unique_gacha::handle_inven_get_item(world, client_id, ex_body)
        }
        exop::EX_UNIQUE_GACHA_HISTORY => {
            crate::game_loop::events::unique_gacha::handle_history(world, client_id, ex_body)
        }
        exop::EX_MABLE_GAME_OPEN => {
            crate::game_loop::character::mable_game::handle_open(world, client_id)
        }
        exop::EX_MABLE_GAME_ROLL_DICE => {
            crate::game_loop::character::mable_game::handle_roll_dice(world, client_id, ex_body)
        }
        exop::EX_MABLE_GAME_POPUP_OK => {
            crate::game_loop::character::mable_game::handle_popup_ok(world, client_id, ex_body)
        }
        exop::EX_MABLE_GAME_RESET => {
            crate::game_loop::character::mable_game::handle_reset(world, client_id, ex_body)
        }
        exop::EX_MABLE_GAME_CLOSE => {
            crate::game_loop::character::mable_game::handle_close(world, client_id)
        }
        exop::EX_PVPBOOK_SHARE_REVENGE_LIST => {
            crate::game_loop::character::revenge::handle_list(world, client_id, ex_body)
        }
        exop::EX_PVPBOOK_SHARE_REVENGE_REQ_SHARE_REVENGEINFO => {
            crate::game_loop::character::revenge::handle_req_share(world, client_id, ex_body)
        }
        exop::EX_PVPBOOK_SHARE_REVENGE_KILLER_LOCATION => {
            crate::game_loop::character::revenge::handle_killer_location(world, client_id, ex_body)
        }
        exop::EX_PVPBOOK_SHARE_REVENGE_TELEPORT_TO_KILLER => {
            crate::game_loop::character::revenge::handle_teleport_to_killer(
                world, client_id, ex_body,
            )
        }
        exop::EX_PVPBOOK_SHARE_REVENGE_SHARED_TELEPORT_TO_KILLER => {
            crate::game_loop::character::revenge::handle_shared_teleport_to_killer(
                world, client_id, ex_body,
            )
        }
        exop::EX_PRIVATE_STORE_SEARCH_LIST => {
            crate::game_loop::commerce::store_review::handle_search_list(world, client_id, ex_body)
        }
        exop::EX_PRIVATE_STORE_SEARCH_STATISTICS => {
            crate::game_loop::commerce::store_review::handle_statistics(world, client_id, ex_body)
        }
        exop::EX_VIP_ATTENDANCE_REWARD => {
            crate::game_loop::character::attendance::handle_reward(world, client_id, ex_body)
        }
        exop::EX_REQUEST_LUCKY_GAME_INFO => {
            crate::game_loop::character::vip::handle_lucky_game_info(world, client_id)
        }
        exop::EX_DPSVR => {
            crate::game_loop::upkeep::damage_meter::handle_ex2(world, client_id, ex_body)
        }
        exop::EX_RANKING_CHAR_BUFFZONE_NPC_POSITION => {
            crate::game_loop::upkeep::ranking_power::handle_position_request(world, client_id)
        }
        exop::EX_OLYMPIAD_MY_RANKING_INFO => {
            crate::game_loop::upkeep::ranking::handle_olympiad_my_info(world, client_id)
        }
        exop::EX_OLYMPIAD_RANKING_INFO => {
            crate::game_loop::upkeep::ranking::handle_olympiad_ranking(world, client_id, ex_body)
        }
        exop::EX_OLYMPIAD_HERO_AND_LEGEND_INFO => {
            crate::game_loop::upkeep::ranking::handle_hero_and_legend(world, client_id)
        }
        exop::EX_PET_RANKING_MY_INFO => {
            crate::game_loop::upkeep::ranking::handle_pet_my_info(world, client_id, ex_body)
        }
        exop::EX_PET_RANKING_LIST => {
            crate::game_loop::upkeep::ranking::handle_pet_list(world, client_id, ex_body)
        }
        exop::EX_PVP_RANKING_MY_INFO => {
            crate::game_loop::upkeep::ranking::handle_pvp_my_info(world, client_id)
        }
        exop::EX_PVP_RANKING_LIST => {
            crate::game_loop::upkeep::ranking::handle_pvp_list(world, client_id, ex_body)
        }
        exop::EX_PLEDGE_RANKING_MY_INFO => {
            crate::game_loop::upkeep::ranking::handle_pledge_my_info(world, client_id)
        }
        exop::EX_PLEDGE_RANKING_LIST => {
            crate::game_loop::upkeep::ranking::handle_pledge_list(world, client_id, ex_body)
        }
        exop::EX_SUBJUGATION_RANKING => {
            crate::game_loop::upkeep::purge_ranking::handle_ranking(world, client_id, ex_body)
        }
        exop::EX_SUBJUGATION_GACHA_UI => {
            crate::game_loop::character::subjugation::handle_gacha_ui(world, client_id, ex_body)
        }
        exop::EX_SUBJUGATION_GACHA => {
            crate::game_loop::character::subjugation::handle_gacha(world, client_id, ex_body)
        }
        exop::EX_TIME_RESTRICT_FIELD_LIST => {
            crate::game_loop::space::timed_hunting::handle_list(world, client_id)
        }
        exop::EX_TIME_RESTRICT_FIELD_USER_ENTER => {
            crate::game_loop::space::timed_hunting::handle_enter(world, client_id, ex_body)
        }
        exop::EX_TIME_RESTRICT_FIELD_USER_LEAVE => {
            crate::game_loop::space::timed_hunting::handle_leave(world, client_id)
        }
        exop::EX_TODOLIST => {
            crate::game_loop::character::daily_missions::handle_todo_list(world, client_id, ex_body)
        }
        exop::EX_ONE_DAY_RECEIVE_REWARD => {
            crate::game_loop::character::daily_missions::handle_one_day_reward_receive(
                world, client_id, ex_body,
            )
        }
        exop::EX_TRY_PET_EXTRACT_SYSTEM => {
            crate::game_loop::servitor::essence::handle_try_pet_extract(world, client_id, ex_body)
        }
        exop::EX_EVOLVE_PET => {
            crate::game_loop::servitor::essence::handle_evolve_pet(world, client_id)
        }
        exop::EX_ACQUIRE_PET_SKILL => {
            crate::game_loop::servitor::essence::handle_acquire_pet_skill(world, client_id, ex_body)
        }
        exop::EX_TELEPORT_UI => {
            crate::game_loop::quests::new_quest::handle_teleport_ui(world, client_id)
        }
        exop::EX_QUEST_TELEPORT => {
            crate::game_loop::quests::new_quest::handle_quest_teleport(world, client_id, ex_body)
        }
        exop::EX_QUEST_ACCEPT => {
            crate::game_loop::quests::new_quest::handle_quest_accept(world, client_id, ex_body)
        }
        exop::EX_QUEST_CANCEL => {
            crate::game_loop::quests::new_quest::handle_quest_cancel(world, client_id, ex_body)
        }
        exop::EX_QUEST_COMPLETE => {
            crate::game_loop::quests::new_quest::handle_quest_complete(world, client_id, ex_body)
        }
        exop::EX_QUEST_NOTIFICATION_ALL => {
            crate::game_loop::quests::new_quest::handle_quest_list_request(
                world,
                client_id,
                crate::game_loop::quests::new_quest::quest_notification_all,
            )
        }
        exop::EX_QUEST_UI => crate::game_loop::quests::new_quest::handle_quest_list_request(
            world,
            client_id,
            crate::game_loop::quests::new_quest::quest_ui,
        ),
        exop::EX_QUEST_ACCEPTABLE_LIST => {
            crate::game_loop::quests::new_quest::handle_quest_list_request(
                world,
                client_id,
                crate::game_loop::quests::new_quest::quest_acceptable_list,
            )
        }
        exop::EX_TELEPORT_FAVORITES_LIST => {
            crate::game_loop::space::teleport_list::handle_favorite_list(world, client_id)
        }
        exop::EX_TELEPORT_FAVORITES_UI_TOGGLE => {
            crate::game_loop::space::teleport_list::handle_favorites_ui_toggle(
                world, client_id, ex_body,
            )
        }
        exop::EX_TELEPORT_FAVORITES_ADD_DEL => {
            crate::game_loop::space::teleport_list::handle_favorites_add_del(
                world, client_id, ex_body,
            )
        }
        exop::EX_RAID_TELEPORT_INFO => {
            crate::game_loop::space::teleport_list::handle_raid_teleport_info(world, client_id)
        }
        exop::EX_SHARED_POSITION_SHARING_UI => {
            crate::game_loop::space::teleport_list::handle_sharing_location_ui(world, client_id)
        }
        exop::EX_SHARED_POSITION_TELEPORT_UI => {
            crate::game_loop::space::teleport_list::handle_shared_location_teleport_ui(
                world, client_id, ex_body,
            )
        }
        exop::EX_SHARED_POSITION_TELEPORT => {
            crate::game_loop::space::teleport_list::handle_shared_location_teleport(
                world, client_id, ex_body,
            )
        }
        exop::EX_TELEPORT_TO_RAID_POSITION => {
            crate::game_loop::space::teleport_list::handle_teleport_to_raid_position(
                world, client_id, ex_body,
            )
        }
        exop::EX_ALLIANCE_CREATE => {
            crate::game_loop::clans::alliance::handle_alliance_create(world, client_id, ex_body)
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
        exop::EX_REQ_ENCHANT_FAIL_REWARD_INFO => {
            enchant::handle_fail_reward_info(world, client_id, ex_body)
        }
        exop::EX_SET_ENCHANT_CHALLENGE_POINT => {
            enchant::handle_set_challenge_point(world, client_id, ex_body)
        }
        exop::EX_RESET_ENCHANT_CHALLENGE_POINT => {
            enchant::handle_reset_challenge_point(world, client_id)
        }
        exop::EX_REQ_VIEW_ENCHANT_RESULT => enchant::handle_view_result(world, client_id),
        exop::EX_CHANGE_NICKNAME_COLOR_ICON => {
            crate::game_loop::items::nickname_emote::handle_change_nickname_emote(
                world, client_id, ex_body,
            )
        }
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
        // The four-slot dye panel.
        exop::REQUEST_NEW_HENNA_LIST => {
            crate::game_loop::character::henna::handle_new_henna_list(world, client_id)
        }
        exop::REQUEST_NEW_HENNA_EQUIP => {
            if let Some((slot, item, cost)) = cp::combat::read_new_henna_equip(ex_body) {
                crate::game_loop::character::henna::handle_new_henna_equip(
                    world, client_id, slot, item, cost,
                );
            }
        }
        exop::REQUEST_NEW_HENNA_UNEQUIP => {
            if let Some((slot, cost)) = cp::combat::read_new_henna_unequip(ex_body) {
                crate::game_loop::character::henna::handle_new_henna_unequip(
                    world, client_id, slot, cost,
                );
            }
        }
        exop::REQUEST_NEW_HENNA_POTEN_SELECT => {
            crate::game_loop::character::henna::handle_poten_select(world, client_id, ex_body)
        }
        exop::REQUEST_NEW_HENNA_POTEN_ENCHANT => {
            crate::game_loop::character::henna::handle_poten_enchant(world, client_id, ex_body)
        }
        exop::EX_REQUEST_NEW_HENNA_ENCHANT_RESET => {
            crate::game_loop::character::henna::handle_enchant_reset(world, client_id, ex_body)
        }
        exop::REQUEST_NEW_HENNA_POTEN_OPENSLOT_PROB_INFO => {
            crate::game_loop::character::henna::handle_openslot_prob_info(world, client_id, ex_body)
        }
        exop::REQUEST_NEW_HENNA_POTEN_OPENSLOT => {
            crate::game_loop::character::henna::handle_openslot(world, client_id, ex_body)
        }
        exop::EX_ELEMENTAL_SPIRIT_INFO => {
            crate::game_loop::character::elemental_spirits::handle_info(world, client_id, ex_body)
        }
        exop::EX_ELEMENTAL_SPIRIT_SET_TALENT => {
            crate::game_loop::character::elemental_spirits::handle_set_talent(
                world, client_id, ex_body,
            )
        }
        exop::EX_ELEMENTAL_SPIRIT_INIT_TALENT => {
            crate::game_loop::character::elemental_spirits::handle_init_talent(
                world, client_id, ex_body,
            )
        }
        exop::EX_ELEMENTAL_SPIRIT_ABSORB_INFO => {
            crate::game_loop::character::elemental_spirits::handle_absorb_info(
                world, client_id, ex_body,
            )
        }
        exop::EX_ELEMENTAL_SPIRIT_ABSORB => {
            crate::game_loop::character::elemental_spirits::handle_absorb(world, client_id, ex_body)
        }
        exop::EX_ELEMENTAL_SPIRIT_EXTRACT_INFO => {
            crate::game_loop::character::elemental_spirits::handle_extract_info(
                world, client_id, ex_body,
            )
        }
        exop::EX_ELEMENTAL_SPIRIT_EXTRACT => {
            crate::game_loop::character::elemental_spirits::handle_extract(
                world, client_id, ex_body,
            )
        }
        exop::EX_ELEMENTAL_SPIRIT_EVOLUTION_INFO => {
            crate::game_loop::character::elemental_spirits::handle_evolution_info(
                world, client_id, ex_body,
            )
        }
        exop::EX_ELEMENTAL_SPIRIT_EVOLUTION => {
            crate::game_loop::character::elemental_spirits::handle_evolution(
                world, client_id, ex_body,
            )
        }
        exop::REQUEST_NEW_HENNA_COMPOSE => {
            crate::game_loop::character::henna::handle_compose(world, client_id, ex_body)
        }
        exop::REQUEST_NEW_HENNA_COMPOSE_PROB_LIST => {
            crate::game_loop::character::henna::handle_compose_prob_list(world, client_id)
        }
        exop::REQUEST_NEW_HENNA_UNEQUIP_INFO => {
            if let Some(id) = cp::combat::read_symbol_id(ex_body) {
                crate::game_loop::character::henna::handle_new_henna_unequip_info(
                    world, client_id, id,
                );
            }
        }
        exop::REQUEST_REFINE_CANCEL => augment::handle_refine_cancel(world, client_id, ex_body),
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
        // RequestDispel (IN_GAME): alt+click a buff icon to cancel the buff.
        exop::REQUEST_DISPEL => handle_request_dispel(world, client_id, ex_body),
        // RequestBuySellUIClose: Java answers `sendItemList(true)`, i.e. the
        // same refresh as RequestItemList — including its
        // `isInventoryDisabled()` gate, which `handle_request_item_list`
        // applies for both.
        exop::REQUEST_BUY_SELL_UI_CLOSE => handle_request_item_list(world, client_id),
        // RequestRefundItem (IN_GAME): buy back from the sell window's refund tab.
        exop::REQUEST_REFUND_ITEM => {
            crate::game_loop::commerce::shop::handle_request_refund_item(world, client_id, ex_body)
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
                        server_id: world.login.server_id.unwrap_or_default(),
                        transmog: world.cfg.transmog.enabled,
                        styles: &world.data.character_styles,
                    },
                );
                session.send(body);
            }
        }
        _ => report_probe(world, client_id, Probe::ExOpcode(sub, ex_body)),
    }
}

/// Log an unrecognised request once per connection (see
/// [`super::probes`]). A missing session drops it: the connection is already
/// gone, so there is nothing to rate-limit and nobody to tell.
pub(super) fn report_probe(world: &mut World, client_id: u32, probe: Probe<'_>) {
    if let Some(session) = world.clients.get_mut(&client_id) {
        session.probes_mut().report(client_id, probe);
    }
}

/// The `DlgAnswer` claim chain: which system does a `ConfirmDlg` answer
/// belong to? Tried in order — revive request, then the message-id-matched
/// prompts (Summon Friend, `.offline`'s exit confirm) — with the admin
/// command confirms as the unclaimed fallback.
fn dispatch_dlg_answer(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(answer) = cp::social::DlgAnswer::read(body) else {
        return;
    };
    let oid = match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => Some(s.player_object_id()),
        _ => None,
    };
    let claimed = oid
        .is_some_and(|oid| crate::game_loop::death::handle_revive_answer(world, oid, answer.answer == 1))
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
        // `MercTicket`'s "Place $s1 in the current location and direction" —
        // claimed by the pending ticket on the player rather than the message
        // id, since Java gates it on `removeAction(MERCENARY_CONFIRM)`.
        || oid.is_some_and(|oid| {
            crate::game_loop::siege::handle_mercenary_confirm(world, oid, answer.answer == 1)
        })
        // `.offline`'s "Do you wish to exit and continue trading?", the first
        // `S1_3` owner Java's `DlgAnswer` asks.
        || crate::game_loop::commerce::offline_trade::handle_offline_trade_answer(
            world,
            client_id,
            answer.message_id,
            answer.answer == 1,
        )
        // `.offlineplay`'s "Do you wish to exit and continue auto play?", the
        // next one.
        || crate::game_loop::automation::offline_play::handle_answer(
            world,
            client_id,
            answer.message_id,
            answer.answer == 1,
        );
    // `.engage`'s "… is asking to engage you", an `S1_3` claimed by the
    // pending `USER_ENGAGE` action.
    // `DoorClick`'s "Would you like to open/close the gate?".
    let claimed = claimed
        || oid.is_some_and(|oid| {
            crate::game_loop::combat::object_click::handle_gate_answer(
                world,
                oid,
                answer.message_id,
                answer.answer == 1,
            )
        });
    let claimed = claimed
        || oid.is_some_and(|oid| {
            crate::game_loop::character::wedding::handle_engage_dialog(
                world,
                oid,
                answer.message_id,
                answer.answer,
            )
        });
    // `//zone_build_save`'s "Do you wish to save the zone?", claimed by the
    // pending `ADMIN_SAVE_ZONE` action (Java checks it after `USER_ENGAGE`).
    let claimed = claimed
        || oid.is_some_and(|oid| {
            crate::game_loop::admin::zone_build::handle_save_answer(
                world,
                client_id,
                oid,
                answer.message_id,
                answer.answer,
            )
        });
    // `SevenSignsDungeons`' catacombs offer, an `S1_3` like the admin
    // confirmation; it leaves the answer to the admin command while one is
    // pending.
    let claimed = claimed
        || oid.is_some_and(|oid| {
            crate::scripts::seven_signs_dungeons::handle_offer_answer(
                world,
                client_id,
                oid,
                answer.message_id,
                answer.answer == 1,
            )
        });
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
