use super::CmdRx;
use super::CreateResult;
use super::DbCommand;
use super::DbEvent;
use super::EventTx;
use super::ID_BLOCK_SIZE;
use super::IdManagerBoot;
use super::boot;
use super::clean_up_database;
use super::clear_ground_items;
use super::create_character;
use super::create_checks;
use super::delete_char;
use super::load_hero_fights;
use super::load_next_id;
use super::reload;
use super::send_boot_events;
use super::store_ground_items;
use super::store_player;
use super::verify_schema;
use super::warn_err;
use boot::GroundItemBootConfig;
use models::entity;

use models::sea_orm::DatabaseConnection;
use models::sea_orm::sea_query::SimpleExpr;
use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use tracing::error;
use tracing::info;

mod characters;
mod clans;
mod commerce;
mod minigames;
mod olympiad;
mod residences;
mod social;
mod world;

/// Take up to `count` ids `[start, end)` off the counter, never past
/// `LastObjectId`. A short or empty block is Java's "Ran out of valid ids":
/// the game thread skips what it cannot number and logs it.
fn reserve_ids(next_id: &mut i64, count: i64, last_object_id: i64) -> (i64, i64) {
    let start = *next_id;
    let end = (start + count).min(last_object_id + 1).max(start);
    if end - start < count {
        error!("IdManager: Ran out of valid ids.");
    }
    *next_id = end;
    (start, end)
}

pub(crate) async fn run(
    url: String,
    max_connections: u32,
    max_characters: i32,
    ids: IdManagerBoot,
    ground_items: GroundItemBootConfig,
    mut cmd_rx: CmdRx,
    event_tx: EventTx,
) {
    let db = match commons::db::connect(&url, max_connections).await {
        Ok(db) => db,
        Err(e) => {
            error!("DB thread: failed to open database: {e}");
            return;
        }
    };

    // `create_if_missing(true)` means a wrong path does not fail — SQLite
    // happily makes an empty database, and the server then runs against it,
    // losing every character and account silently. Catch that here rather than
    // letting it surface hours later as "no such table".
    //
    // The usual cause is a relative `URL` resolving somewhere unexpected. It is
    // resolved against the executable's directory, so the database belongs
    // beside the binary — not in the datapack, and not in whatever directory
    // the unit file happened to start the process in.
    if let Err(e) = verify_schema(&db).await {
        error!(
            "DB thread: {e}\n  URL = {url}\n  relative paths resolve next to the executable, in {}\n\
             This is not the game database. Put it beside the binary (the same file the login \
             server opens), or make the URL absolute.",
            commons::db::executable_dir().display(),
        );
        return;
    }

    // Java `IdManager`'s constructor order: clean the orphans first, *then*
    // walk the tables for used object ids. Doing it the other way round would
    // reserve ids belonging to rows this is about to delete.
    if ids.clean_up {
        clean_up_database(&db).await;
    }
    // `DatabaseIdManager`'s `UPDATE characters SET online = 0`: nobody is in a
    // world that has just started, whatever a crash left in the column.
    characters::set_all_offline(&db).await;
    super::boot::clean_timestamps(&db, commons::util::now_millis()).await;

    let mut next_id = load_next_id(&db, ids.first_object_id).await;

    // Hand the game thread its initial runtime-id block unprompted (it can't
    // ask before it knows the DB thread is up; see `DbCommand::ReserveIds`).
    let (start, end) = reserve_ids(&mut next_id, ID_BLOCK_SIZE, ids.last_object_id);
    let _ = event_tx.send(DbEvent::IdBlock { start, end });

    send_boot_events(&db, &ground_items, &event_tx).await;

    while let Some(cmd) = cmd_rx.recv().await {
        match cmd {
            DbCommand::LoadCharacters { client_id, account } => {
                reload(&db, &event_tx, client_id, account, true).await
            }
            DbCommand::CreateCharacter { client_id, data } => {
                let result = if next_id > ids.last_object_id {
                    error!("IdManager: Ran out of valid ids.");
                    CreateResult::Fail
                } else {
                    create_character(&db, &mut next_id, max_characters, &data).await
                };
                if result == CreateResult::Ok {
                    // Java caches the list after creation but does not re-send it. Cache it BEFORE the
                    // CharCreateOk goes out: the client answers that with RequestGotoLobby, which is
                    // served from this cache (events are handled in order on the game loop).
                    reload(&db, &event_tx, client_id, data.account.clone(), false).await;
                }
                let _ = event_tx.send(DbEvent::CharacterCreated { client_id, result });
            }
            DbCommand::RefuseCharacterCreate {
                client_id,
                account,
                name,
            } => {
                let result = match create_checks(&db, max_characters, &account, &name).await {
                    Err(refusal) => refusal,
                    Ok(_) => CreateResult::Fail,
                };
                let _ = event_tx.send(DbEvent::CharacterCreated { client_id, result });
            }
            DbCommand::MarkDelete {
                client_id,
                account,
                char_id,
                delete_time,
            } => {
                characters::mark_delete(&db, &event_tx, client_id, account, char_id, delete_time)
                    .await
            }
            DbCommand::RestoreCharacter {
                client_id,
                account,
                char_id,
            } => characters::restore_character(&db, &event_tx, client_id, account, char_id).await,
            DbCommand::DeleteCharacter { char_id } => delete_char(&db, char_id).await,
            DbCommand::StoreGrandBoss { boss } => world::store_grand_boss(&db, boss).await,
            DbCommand::DeletePetRow { collar_object_id } => {
                world::delete_pet_row(&db, collar_object_id).await
            }
            DbCommand::CountCharacters { account } => {
                characters::send_char_count(&db, &event_tx, account).await
            }
            DbCommand::CheckNameCreatable { client_id, name } => {
                characters::check_name_creatable(&db, &event_tx, client_id, name).await
            }
            DbCommand::StoreGroundItems { items } => store_ground_items(&db, &items).await,
            DbCommand::DeleteQuestRows {
                char_id,
                quest_names,
            } => characters::delete_quest_rows(&db, char_id, quest_names).await,
            DbCommand::ClearGroundItems => clear_ground_items(&db).await,
            DbCommand::StorePlayer { save } => store_player(&db, &save).await,
            DbCommand::ReserveIds { count } => {
                let (start, end) = reserve_ids(&mut next_id, count, ids.last_object_id);
                let _ = event_tx.send(DbEvent::IdBlock { start, end });
            }
            DbCommand::InsertFriendPair { a, b } => social::insert_friend_pair(&db, a, b).await,
            DbCommand::InsertBlock { owner, target } => {
                social::insert_block(&db, owner, target).await
            }
            DbCommand::DeleteBlock { owner, target } => {
                social::delete_block(&db, owner, target).await
            }
            DbCommand::InsertMentee { char_id, mentor_id } => {
                social::insert_mentee(&db, char_id, mentor_id).await
            }
            DbCommand::InsertCommissionItem { row } => {
                commerce::insert_commission_item(&db, row).await
            }
            DbCommand::DeleteCommissionItem {
                commission_id,
                object_id,
            } => commerce::delete_commission_item(&db, commission_id, object_id).await,
            DbCommand::DeleteMentee { mentor_id, char_id } => {
                social::delete_mentee(&db, mentor_id, char_id).await
            }
            DbCommand::DeleteFriendPair { a, b } => social::delete_friend_pair(&db, a, b).await,
            DbCommand::InsertClan {
                clan_id,
                name,
                leader_id,
            } => clans::insert_clan(&db, clan_id, name, leader_id).await,
            DbCommand::UpdateCharClan {
                char_id,
                clan_id,
                clan_privs,
            } => clans::update_char_clan(&db, char_id, clan_id, clan_privs).await,
            DbCommand::SaveClanSkill {
                clan_id,
                skill_id,
                skill_level,
                skill_name,
            } => clans::save_clan_skill(&db, clan_id, skill_id, skill_level, skill_name).await,
            DbCommand::DeleteClanSkill { clan_id, skill_id } => {
                clans::delete_clan_skill(&db, clan_id, skill_id).await
            }
            DbCommand::SaveClanVariable { clan_id, var, val } => {
                clans::save_clan_variable(&db, clan_id, var, val).await
            }
            DbCommand::DeleteClanVariable { clan_id, var } => {
                clans::delete_clan_variable(&db, clan_id, &var).await
            }
            DbCommand::StoreCursedWeapon {
                item_id,
                char_id,
                reputation,
                pk_kills,
                nb_kills,
                end_time,
            } => {
                residences::store_cursed_weapon(
                    &db, item_id, char_id, reputation, pk_kills, nb_kills, end_time,
                )
                .await
            }
            DbCommand::StoreNpcRespawn {
                npc_id,
                x,
                y,
                z,
                heading,
                respawn_time,
                cur_hp,
                cur_mp,
            } => {
                world::store_npc_respawn(
                    &db,
                    npc_id,
                    x,
                    y,
                    z,
                    heading,
                    respawn_time,
                    cur_hp,
                    cur_mp,
                )
                .await
            }
            DbCommand::SaveClanNotice {
                clan_id,
                enabled,
                notice,
            } => clans::save_clan_notice(&db, clan_id, enabled, notice).await,
            DbCommand::WipeSubclassSlot {
                char_id,
                class_index,
                old_class_id,
            } => characters::wipe_subclass_slot(&db, char_id, class_index, old_class_id).await,
            DbCommand::DeleteSkillSave {
                char_id,
                class_index,
            } => characters::delete_skill_save(&db, char_id, class_index).await,
            DbCommand::StoreSubClass {
                char_id,
                class_id,
                class_index,
                level,
                exp,
                sp,
                vitality_points,
                dual,
            } => {
                characters::store_sub_class(
                    &db,
                    char_id,
                    crate::model::SubClass {
                        class_id,
                        class_index,
                        level,
                        exp,
                        sp,
                        vitality_points,
                        dual,
                    },
                )
                .await
            }
            DbCommand::DeleteNpcRespawn { npc_id } => world::delete_npc_respawn(&db, npc_id).await,
            DbCommand::InsertInstanceTime {
                char_id,
                instance_id,
                time,
            } => world::insert_instance_time(&db, char_id, instance_id, time).await,
            DbCommand::DeleteInstanceTime {
                char_id,
                instance_id,
            } => world::delete_instance_time(&db, char_id, instance_id).await,
            DbCommand::RemoveCursedWeapon { item_id } => {
                residences::remove_cursed_weapon(&db, item_id).await
            }
            DbCommand::RestoreOfflineCursedOwner {
                char_id,
                item_id,
                reputation,
                pk_kills,
                skill_ids,
            } => {
                residences::restore_offline_cursed_owner(
                    &db, char_id, item_id, reputation, pk_kills, skill_ids,
                )
                .await
            }
            DbCommand::ControlCursedWeaponHolder {
                item_id,
                reputation,
                pk_kills,
                skill_ids,
            } => {
                residences::control_cursed_weapon_holder(
                    &db, item_id, reputation, pk_kills, skill_ids,
                )
                .await
            }
            DbCommand::UpdateOnlineStatus { char_id, online } => {
                characters::update_online_status(&db, char_id, online).await
            }
            DbCommand::UpdateCastleSide { castle_id, side } => {
                residences::update_castle_side(&db, castle_id, side).await
            }
            DbCommand::UpdateCastleShowNpcCrest { castle_id, show } => {
                residences::update_castle_show_npc_crest(&db, castle_id, show).await
            }
            DbCommand::UpdateClanLeader { clan_id, leader_id } => {
                clans::update_clan_leader(&db, clan_id, leader_id).await
            }
            DbCommand::UpdateClanCastle { clan_id, castle_id } => {
                clans::update_clan_castle(&db, clan_id, castle_id).await
            }
            DbCommand::UpdateClanBloodAlliance { clan_id, count } => {
                clans::update_clan_blood_alliance(&db, clan_id, count).await
            }
            DbCommand::UpdateCastleTicketCount { castle_id, count } => {
                residences::update_castle_ticket_count(&db, castle_id, count).await
            }
            DbCommand::SaveBuyListStock {
                list_id,
                item_id,
                count,
                next_restock_time,
            } => {
                commerce::save_buy_list_stock(&db, list_id, item_id, count, next_restock_time).await
            }
            DbCommand::AddHiredSiegeGuard {
                castle_id,
                npc_id,
                x,
                y,
                z,
                heading,
            } => residences::add_hired_siege_guard(&db, castle_id, npc_id, x, y, z, heading).await,
            DbCommand::RemoveHiredSiegeGuard { npc_id, x, y, z } => {
                residences::remove_hired_siege_guard(&db, npc_id, x, y, z).await
            }
            DbCommand::ClearHiredSiegeGuards { castle_id } => {
                residences::clear_hired_siege_guards(&db, castle_id).await
            }
            DbCommand::AddFreightItems {
                owner_id,
                items,
                stackable,
                max_slots,
                sender_id,
                fee,
            } => {
                commerce::add_freight_items(
                    &db, &event_tx, owner_id, items, stackable, max_slots, sender_id, fee,
                )
                .await
            }
            DbCommand::StoreOfflineTrader {
                char_id,
                time,
                store_type,
                title,
                items,
            } => commerce::store_offline_trader(&db, char_id, time, store_type, title, items).await,
            DbCommand::ClearOfflineTrader { char_id } => {
                commerce::clear_offline_trader(&db, char_id).await
            }
            DbCommand::StoreManor {
                castle_id,
                production,
                procure,
            } => commerce::store_manor(&db, castle_id, production, procure).await,
            DbCommand::UpdateCastleTreasury {
                castle_id,
                treasury,
            } => residences::update_castle_treasury(&db, castle_id, treasury).await,
            DbCommand::UpdateCastleSiegeTime {
                castle_id,
                siege_date,
                time_registration_over,
                siege_time_registration_end,
            } => {
                residences::update_castle_siege_time(
                    &db,
                    castle_id,
                    siege_date,
                    time_registration_over,
                    siege_time_registration_end,
                )
                .await
            }
            DbCommand::SaveAirShip { owner_id, fuel } => {
                world::save_air_ship(&db, owner_id, fuel).await
            }
            DbCommand::SaveGlobalVariable { var, value } => {
                world::save_global_variable(&db, var, value).await
            }
            DbCommand::SaveUndergroundColiseum {
                arena_id,
                leader,
                wins,
            } => world::save_underground_coliseum(&db, arena_id, leader, wins).await,
            DbCommand::SaveAnnouncement {
                id,
                kind,
                initial,
                delay,
                repeat,
                author,
                content,
            } => {
                world::save_announcement(&db, id, kind, initial, delay, repeat, author, content)
                    .await
            }
            DbCommand::DeleteAnnouncement { id } => world::delete_announcement(&db, id).await,
            DbCommand::DeleteGlobalVariable { var } => {
                world::delete_global_variable(&db, var).await
            }
            DbCommand::SaveSiegeClan {
                castle_id,
                clan_id,
                kind,
            } => residences::save_siege_clan(&db, castle_id, clan_id, kind).await,
            DbCommand::RemoveSiegeClan { castle_id, clan_id } => {
                residences::remove_siege_clan(&db, castle_id, clan_id).await
            }
            DbCommand::ClearSiegeClans {
                castle_id,
                owner_clan_id,
            } => residences::clear_siege_clans(&db, castle_id, owner_clan_id).await,
            DbCommand::SaveFort(row) => residences::save_fort(&db, row).await,
            DbCommand::SaveFortFunction {
                fort_id,
                func_type,
                func,
            } => residences::save_fort_function(&db, fort_id, func_type, func).await,
            DbCommand::DeleteFortFunction { fort_id, func_type } => {
                residences::delete_fort_function(&db, fort_id, func_type).await
            }
            DbCommand::SaveCastleFunction {
                castle_id,
                func_type,
                func,
            } => residences::save_castle_function(&db, castle_id, func_type, func).await,
            DbCommand::DeleteCastleFunction {
                castle_id,
                func_type,
            } => residences::delete_castle_function(&db, castle_id, func_type).await,
            DbCommand::SaveFortSiegeClan { fort_id, clan_id } => {
                residences::save_fort_siege_clan(&db, fort_id, clan_id).await
            }
            DbCommand::RemoveFortSiegeClan { fort_id, clan_id } => {
                residences::remove_fort_siege_clan(&db, fort_id, clan_id).await
            }
            DbCommand::UpdateClanBloodOath { clan_id, count } => {
                clans::update_clan_blood_oath(&db, clan_id, count).await
            }
            DbCommand::SaveClanHallBid {
                hall_id,
                clan_id,
                bid,
                bid_time,
            } => residences::save_clan_hall_bid(&db, hall_id, clan_id, bid, bid_time).await,
            DbCommand::RemoveClanHallBid { hall_id, clan_id } => {
                residences::remove_clan_hall_bid(&db, hall_id, clan_id).await
            }
            DbCommand::ClearClanHallBids { hall_id } => {
                residences::clear_clan_hall_bids(&db, hall_id).await
            }
            DbCommand::SaveClanHall {
                id,
                owner_id,
                paid_until,
            } => residences::save_clan_hall(&db, id, owner_id, paid_until).await,
            DbCommand::SaveResidenceFunction {
                residence_id,
                func_id,
                level,
                expiration,
            } => {
                residences::save_residence_function(&db, residence_id, func_id, level, expiration)
                    .await
            }
            DbCommand::RemoveResidenceFunction {
                residence_id,
                func_id,
            } => residences::remove_residence_function(&db, residence_id, func_id).await,
            DbCommand::SaveOlympiad {
                current_cycle,
                period,
                olympiad_end,
                validation_end,
                next_weekly_change,
                nobles,
            } => {
                olympiad::save_olympiad(
                    &db,
                    current_cycle,
                    period,
                    olympiad_end,
                    validation_end,
                    next_weekly_change,
                    nobles,
                )
                .await
            }
            DbCommand::DeleteOlympiadNobles => olympiad::delete_olympiad_nobles(&db).await,
            DbCommand::SaveHeroes { heroes } => olympiad::save_heroes(&db, heroes).await,
            DbCommand::DeleteHeroItems { item_ids } => {
                olympiad::delete_hero_items(&db, item_ids).await
            }
            DbCommand::SnapshotOlympiadEom => olympiad::snapshot_olympiad_eom(&db).await,
            DbCommand::ClaimHero { char_id } => olympiad::claim_hero(&db, char_id).await,
            DbCommand::UpdateHeroMessage { char_id, message } => {
                olympiad::update_hero_message(&db, char_id, message).await
            }
            DbCommand::SaveHeroDiary {
                char_id,
                time,
                action,
                param,
            } => olympiad::save_hero_diary(&db, char_id, time, action, param).await,
            DbCommand::SaveOlympiadFight {
                char_ids,
                classes,
                winner,
                start,
                time,
                classed,
            } => olympiad::save_fight(&db, char_ids, classes, winner, start, time, classed).await,
            DbCommand::LoadHeroFights { char_ids } => {
                let fights = load_hero_fights(&db, &char_ids).await;
                let _ = event_tx.send(DbEvent::HeroFightsLoaded { fights });
            }
            DbCommand::UpdateClanLevel { clan_id, level } => {
                clans::update_clan_level(&db, clan_id, level).await
            }
            DbCommand::UpdateClanReputation {
                clan_id,
                reputation,
            } => clans::update_clan_reputation(&db, clan_id, reputation).await,
            DbCommand::UpdateClanPenalties {
                clan_id,
                char_penalty_expiry_time,
                dissolving_expiry_time,
            } => {
                clans::update_clan_penalties(
                    &db,
                    clan_id,
                    char_penalty_expiry_time,
                    dissolving_expiry_time,
                )
                .await
            }
            DbCommand::RemoveClanMember {
                char_id,
                clan_join_expiry,
                clan_create_expiry,
            } => {
                clans::remove_clan_member(&db, char_id, clan_join_expiry, clan_create_expiry).await
            }
            DbCommand::SaveClanRankPrivs {
                clan_id,
                rank,
                privs,
            } => clans::save_clan_rank_privs(&db, clan_id, rank, privs).await,
            DbCommand::UpdateCharPowerGrade {
                char_id,
                power_grade,
            } => clans::update_char_power_grade(&db, char_id, power_grade).await,
            DbCommand::UpdateClanAlly {
                clan_id,
                ally_id,
                ally_name,
                penalty_expiry,
                penalty_type,
            } => {
                clans::update_clan_ally(
                    &db,
                    clan_id,
                    ally_id,
                    ally_name,
                    penalty_expiry,
                    penalty_type,
                )
                .await
            }
            DbCommand::InsertSubPledge {
                clan_id,
                pledge_type,
                name,
                leader_id,
            } => clans::insert_sub_pledge(&db, clan_id, pledge_type, name, leader_id).await,
            DbCommand::UpdateSubPledge {
                clan_id,
                pledge_type,
                name,
                leader_id,
            } => clans::update_sub_pledge(&db, clan_id, pledge_type, name, leader_id).await,
            DbCommand::UpdateCharAcademyLevel {
                char_id,
                lvl_joined_academy,
            } => clans::update_char_academy_level(&db, char_id, lvl_joined_academy).await,
            DbCommand::UpdateCharApprenticeSponsor {
                char_id,
                apprentice,
                sponsor,
            } => clans::update_char_apprentice_sponsor(&db, char_id, apprentice, sponsor).await,
            DbCommand::UpdateCharPledgeType {
                char_id,
                pledge_type,
            } => clans::update_char_pledge_type(&db, char_id, pledge_type).await,
            DbCommand::InsertCrest { id, data, kind } => {
                clans::insert_crest(&db, id, data, kind).await
            }
            DbCommand::DeleteCrest { id } => clans::delete_crest(&db, id).await,
            DbCommand::UpdateClanCrest { clan_id, crest_id } => {
                clans::update_clan_crest(&db, clan_id, crest_id).await
            }
            DbCommand::UpdateClanCrestLarge {
                clan_id,
                crest_large_id,
            } => clans::update_clan_crest_large(&db, clan_id, crest_large_id).await,
            DbCommand::UpdateClanAllyCrestSelf {
                clan_id,
                ally_crest_id,
            } => clans::update_clan_ally_crest_self(&db, clan_id, ally_crest_id).await,
            DbCommand::UpdateAllyCrestForAlliance {
                ally_id,
                ally_crest_id,
            } => clans::update_ally_crest_for_alliance(&db, ally_id, ally_crest_id).await,
            DbCommand::UpsertPledgeApplicant {
                player_id,
                clan_id,
                karma,
                message,
            } => clans::upsert_pledge_applicant(&db, player_id, clan_id, karma, message).await,
            DbCommand::DeletePledgeApplicant { player_id, clan_id } => {
                clans::delete_pledge_applicant(&db, player_id, clan_id).await
            }
            DbCommand::InsertPledgeWaiting { player_id, karma } => {
                clans::insert_pledge_waiting(&db, player_id, karma).await
            }
            DbCommand::DeletePledgeWaiting { player_id } => {
                clans::delete_pledge_waiting(&db, player_id).await
            }
            DbCommand::InsertPledgeRecruit {
                clan_id,
                karma,
                information,
                detailed_information,
                application_type,
                recruit_type,
            } => {
                clans::insert_pledge_recruit(
                    &db,
                    clan_id,
                    karma,
                    information,
                    detailed_information,
                    application_type,
                    recruit_type,
                )
                .await
            }
            DbCommand::UpdatePledgeRecruit {
                clan_id,
                karma,
                information,
                detailed_information,
                application_type,
                recruit_type,
            } => {
                clans::update_pledge_recruit(
                    &db,
                    clan_id,
                    karma,
                    information,
                    detailed_information,
                    application_type,
                    recruit_type,
                )
                .await
            }
            DbCommand::DeletePledgeRecruit { clan_id } => {
                clans::delete_pledge_recruit(&db, clan_id).await
            }
            DbCommand::SaveClanWar {
                attacker,
                attacked,
                attacker_kills,
                attacked_kills,
                winner,
                start_time,
                end_time,
                state,
            } => {
                clans::save_clan_war(
                    &db,
                    attacker,
                    attacked,
                    attacker_kills,
                    attacked_kills,
                    winner,
                    start_time,
                    end_time,
                    state,
                )
                .await
            }
            DbCommand::DeleteClanWar { clan1, clan2 } => {
                clans::delete_clan_war(&db, clan1, clan2).await
            }
            DbCommand::UpdateClanNewLeader {
                clan_id,
                new_leader_id,
            } => clans::update_clan_new_leader(&db, clan_id, new_leader_id).await,
            DbCommand::UpdateCharClanJoinExpiry { char_id, expiry } => {
                clans::update_char_clan_join_expiry(&db, char_id, expiry).await
            }
            DbCommand::UpdateCharClanCreateExpiry { char_id, expiry } => {
                clans::update_char_clan_create_expiry(&db, char_id, expiry).await
            }
            DbCommand::DestroyClan {
                clan_id,
                leader_id,
                leader_expiry,
            } => clans::destroy_clan(&db, clan_id, leader_id, leader_expiry).await,
            DbCommand::StoreClanWarehouse { clan_id, items } => {
                clans::store_clan_warehouse(&db, clan_id, items).await
            }
            DbCommand::SetAccessLevel { char_id, level } => {
                characters::set_access_level(&db, char_id, level).await
            }
            DbCommand::LoadSecondaryAuth { client_id, account } => {
                characters::load_secondary_auth(&db, &event_tx, client_id, account).await
            }
            DbCommand::StoreAccountVar {
                account_name,
                var,
                value,
            } => characters::store_account_var(&db, account_name, var, value).await,
            DbCommand::DeleteCharVarForAll { var } => {
                characters::delete_char_var_for_all(&db, var).await
            }
            DbCommand::DeleteAccountVar { account_name, var } => {
                characters::delete_account_var(&db, account_name, var).await
            }
            DbCommand::DeleteAccountVarForAll { var } => {
                characters::delete_account_var_for_all(&db, var).await
            }
            DbCommand::UpdateFriendMemo {
                char_id,
                friend_id,
                memo,
            } => social::update_friend_memo(&db, char_id, friend_id, memo).await,
            DbCommand::UpdatePremiumItem {
                char_id,
                item_num,
                count,
            } => social::update_premium_item(&db, char_id, item_num, count).await,
            DbCommand::DeletePremiumItem { char_id, item_num } => {
                social::delete_premium_item(&db, char_id, item_num).await
            }
            DbCommand::InsertPartyMatchingHistory { title, leader } => {
                social::insert_party_matching_history(&db, title, leader).await
            }
            DbCommand::StoreContact {
                char_id,
                contact_id,
            } => social::store_contact(&db, char_id, contact_id).await,
            DbCommand::DeleteContact {
                char_id,
                contact_id,
            } => social::delete_contact(&db, char_id, contact_id).await,
            DbCommand::StorePet { owner_id, row } => {
                if let Err(e) =
                    crate::db::queries::character_store::upsert_pet(&db, owner_id, &row).await
                {
                    tracing::warn!("DB thread: store pet {} failed: {e}", row.collar_object_id);
                }
            }
            DbCommand::LoadFreightPreview { client_id, char_id } => {
                commerce::load_freight_preview(&db, &event_tx, client_id, char_id).await
            }
            DbCommand::CheckPetName {
                client_id,
                name,
                pet_item_id,
            } => social::check_pet_name(&db, &event_tx, client_id, name, pet_item_id).await,
            DbCommand::LoadCharDetail {
                client_id,
                name,
                char_id,
            } => social::load_char_detail(&db, &event_tx, client_id, name, char_id).await,
            DbCommand::StoreDailyMission {
                char_id,
                reward_id,
                status,
                progress,
                last_completed,
            } => {
                characters::store_daily_mission(
                    &db,
                    char_id,
                    reward_id,
                    status,
                    progress,
                    last_completed,
                )
                .await
            }
            DbCommand::DeleteCharVar { char_id, var } => {
                characters::delete_char_var(&db, char_id, var).await
            }
            DbCommand::StoreCharVar {
                char_id,
                var,
                value,
            } => characters::store_char_var(&db, char_id, var, value).await,
            DbCommand::StorePremium {
                account_name,
                enddate,
            } => characters::store_premium(&db, account_name, enddate).await,
            DbCommand::DeletePremium { account_name } => {
                characters::delete_premium(&db, account_name).await
            }
            DbCommand::StoreMail { message } => social::store_mail(&db, message).await,
            DbCommand::UpdateMailFlags {
                message_id,
                unread,
                has_attachments,
                deleted_by_sender,
                deleted_by_receiver,
            } => {
                social::update_mail_flags(
                    &db,
                    message_id,
                    unread,
                    has_attachments,
                    deleted_by_sender,
                    deleted_by_receiver,
                )
                .await
            }
            DbCommand::DeleteMail { message_id } => social::delete_mail(&db, message_id).await,
            DbCommand::StoreOfflineItems {
                owner_id,
                loc,
                items,
            } => commerce::store_offline_items(&db, owner_id, loc, items).await,
            DbCommand::StoreMailItems {
                message_id,
                owner_id,
                items,
            } => social::store_mail_items(&db, message_id, owner_id, items).await,
            DbCommand::LoadCustomMail => social::load_custom_mail(&db, &event_tx).await,
            DbCommand::DeleteItemsByItemId { item_id } => {
                commerce::delete_items_by_item_id(&db, item_id).await
            }
            DbCommand::DeleteOwnerItemsByItemId { owner_id, item_id } => {
                commerce::delete_owner_items_by_item_id(&db, owner_id, item_id).await
            }
            DbCommand::LoadBirthdays { days } => social::load_birthdays(&db, &event_tx, days).await,
            DbCommand::DeleteCustomMail { date, receiver } => {
                social::delete_custom_mail(&db, date, receiver).await
            }
            DbCommand::SaveMdtHistory {
                race_id,
                first,
                second,
                odd_rate,
            } => minigames::save_mdt_history(&db, race_id, first, second, odd_rate).await,
            DbCommand::SaveMdtBet { lane, bet } => minigames::save_mdt_bet(&db, lane, bet).await,
            DbCommand::ClearMdtBets => minigames::clear_mdt_bets(&db).await,
            DbCommand::StoreItemAuction {
                auction_id,
                instance_id,
                auction_item_id,
                starting_time,
                ending_time,
                state_id,
            } => {
                commerce::store_item_auction(
                    &db,
                    auction_id,
                    instance_id,
                    auction_item_id,
                    starting_time,
                    ending_time,
                    state_id,
                )
                .await
            }
            DbCommand::StoreItemAuctionBid {
                auction_id,
                player_obj_id,
                bid,
            } => commerce::store_item_auction_bid(&db, auction_id, player_obj_id, bid).await,
            DbCommand::DeleteItemAuctionBid {
                auction_id,
                player_obj_id,
            } => commerce::delete_item_auction_bid(&db, auction_id, player_obj_id).await,
            DbCommand::DeleteItemAuction { auction_id } => {
                commerce::delete_item_auction(&db, auction_id).await
            }
            DbCommand::StoreBotReports { rows } => social::store_bot_reports(&db, rows).await,
            DbCommand::StorePunishment {
                id,
                key,
                affect,
                ptype,
                expiration,
                reason,
                punished_by,
            } => {
                social::store_punishment(
                    &db,
                    id,
                    key,
                    affect,
                    ptype,
                    expiration,
                    reason,
                    punished_by,
                )
                .await
            }
            DbCommand::ExpirePunishment { id, at } => social::expire_punishment(&db, id, at).await,
            DbCommand::BanIp {
                ip,
                expires_at,
                reason,
            } => social::ban_ip(&db, &ip, expires_at, &reason).await,
            DbCommand::StorePetitionFeedback {
                char_name,
                gm_name,
                rate,
                message,
                date,
            } => {
                social::store_petition_feedback(&db, char_name, gm_name, rate, message, date).await
            }
            DbCommand::StoreOfflineWarehouseItem {
                owner_id,
                object_id,
                item_id,
                count,
                enchant,
            } => {
                commerce::store_offline_warehouse_item(
                    &db, owner_id, object_id, item_id, count, enchant,
                )
                .await
            }
            DbCommand::StoreBufferScheme {
                object_id,
                scheme_name,
                skills,
            } => characters::store_buffer_scheme(&db, object_id, scheme_name, skills).await,
            DbCommand::DeleteBufferScheme {
                object_id,
                scheme_name,
            } => characters::delete_buffer_scheme(&db, object_id, scheme_name).await,
            DbCommand::StoreFavorite {
                fav_id,
                player_id,
                title,
                bypass,
                add_date,
            } => characters::store_favorite(&db, fav_id, player_id, title, bypass, add_date).await,
            DbCommand::DeleteFavorite { player_id, fav_id } => {
                characters::delete_favorite(&db, player_id, fav_id).await
            }
            DbCommand::ResetRecommends => characters::reset_recommends(&db).await,
            DbCommand::ResetWorldChatPoints => characters::reset_world_chat_points(&db).await,
            DbCommand::DeleteCharacterVariableEverywhere { var } => {
                characters::delete_char_var_for_all(&db, var).await
            }
            DbCommand::ResetDailySkillReuse { skill_ids } => {
                characters::reset_daily_skill_reuse(&db, skill_ids).await
            }
            DbCommand::ResetDailyItemReuse { item_ids } => {
                characters::reset_daily_item_reuse(&db, item_ids).await
            }
            DbCommand::ResetVitality { weekly } => characters::reset_vitality(&db, weekly).await,
            DbCommand::RepairCharacter { char_name } => {
                characters::repair_character(&db, char_name).await
            }
            DbCommand::MoveOfflineCharacter {
                client_id,
                char_name,
                x,
                y,
                z,
            } => {
                characters::move_offline_character(&db, &event_tx, client_id, char_name, (x, y, z))
                    .await
            }
            DbCommand::Shutdown => break,
        }
    }

    let _ = db.close().await;
    info!("DB thread: stopped.");
}

/// Drop every item attached to a mail message.
///
/// `loc = 'MAIL'` **and** `loc_data = <message id>` together: `loc_data` is a
/// generic slot number reused by every storage kind, so filtering on it alone
/// would take warehouse and paperdoll rows with it.
///
/// Both the delete of a message and the store of one begin here — the store
/// because it rewrites the attachment set wholesale, and re-inserting over a
/// stale row would leave items the sender has already taken back.
async fn clear_mail_items(db: &DatabaseConnection, message_id: i32) {
    warn_err(
        entity::items::Entity::delete_many()
            .filter(entity::items::Column::Loc.eq("MAIL"))
            .filter(entity::items::Column::LocData.eq(message_id))
            .exec(db)
            .await,
    );
}

/// `UPDATE <E> SET … WHERE key = id` — the shape most of the `DbCommand` arms
/// above reduce to. **One statement**, however many columns are passed: the
/// arms that set several fields set them together, and issuing a statement per
/// column would make a half-applied write visible.
///
/// `update_many` rather than a loaded `ActiveModel`: the game thread already
/// holds the authoritative value, so re-reading the row first would be a round
/// trip to learn something we are about to overwrite. Failures are logged and
/// swallowed by [`warn_err`], like every other write on this thread — the DB
/// mirrors live state rather than owning it, so a lost write must not take the
/// server down with it.
async fn set_cols<E: EntityTrait>(
    db: &DatabaseConnection,
    key: E::Column,
    id: i32,
    cols: Vec<(E::Column, SimpleExpr)>,
) {
    let mut q = E::update_many();
    for (col, val) in cols {
        q = q.col_expr(col, val);
    }
    warn_err(q.filter(key.eq(id)).exec(db).await);
}

/// [`set_cols`] for the one-column case, which is most of them.
async fn set_col<E: EntityTrait>(
    db: &DatabaseConnection,
    key: E::Column,
    id: i32,
    col: E::Column,
    val: SimpleExpr,
) {
    set_cols::<E>(db, key, id, vec![(col, val)]).await;
}

/// [`set_col`] on `characters`, keyed by `char_id`.
async fn set_char_col(
    db: &DatabaseConnection,
    char_id: i32,
    col: entity::characters::Column,
    val: SimpleExpr,
) {
    set_char_cols(db, char_id, vec![(col, val)]).await;
}

/// [`set_cols`] on `characters`, keyed by `char_id`.
async fn set_char_cols(
    db: &DatabaseConnection,
    char_id: i32,
    cols: Vec<(entity::characters::Column, SimpleExpr)>,
) {
    set_cols::<entity::characters::Entity>(db, entity::characters::Column::CharId, char_id, cols)
        .await;
}

/// [`set_cols`] on `clan_data`, keyed by `clan_id`.
async fn set_clan_cols(
    db: &DatabaseConnection,
    clan_id: i32,
    cols: Vec<(entity::clan_data::Column, SimpleExpr)>,
) {
    set_cols::<entity::clan_data::Entity>(db, entity::clan_data::Column::ClanId, clan_id, cols)
        .await;
}

/// [`set_col`] on `clan_data`, keyed by `clan_id`.
async fn set_clan_col(
    db: &DatabaseConnection,
    clan_id: i32,
    col: entity::clan_data::Column,
    val: SimpleExpr,
) {
    set_clan_cols(db, clan_id, vec![(col, val)]).await;
}

/// [`set_col`] on `castle`, keyed by `castle_id`.
async fn set_castle_col(
    db: &DatabaseConnection,
    castle_id: i32,
    col: entity::castle::Column,
    val: SimpleExpr,
) {
    set_col::<entity::castle::Entity>(db, entity::castle::Column::Id, castle_id, col, val).await;
}
