use super::CmdRx;
use super::CreateResult;
use super::DbCommand;
use super::DbEvent;
use super::EventTx;
use super::ID_BLOCK_SIZE;
use super::IdManagerBoot;
use super::boot;
use super::clean_up_database;
use super::create_character;
use super::create_checks;
use super::health;
use super::load_character;
use super::load_next_id;
use super::reload;
use super::send_boot_events;
use super::verify_schema;
use super::{item_row_model, store_item_extras, upsert, warn_err};
use boot::GroundItemBootConfig;
use data::model::char_data::ItemRow;
use entities::sea_orm::DatabaseConnection;
use std::ops::ControlFlow;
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

    if let Err(e) = send_boot_events(&db, &ground_items, &event_tx).await {
        error!("DB thread: the stored world could not be read, not starting: {e}");
        return;
    }

    while let Some(cmd) = cmd_rx.recv().await {
        let work = handle(&db, &event_tx, &mut next_id, &ids, max_characters, cmd);
        let mut work = std::pin::pin!(work);
        // A command that takes long, above all a save waiting for a full disk,
        // still shows how much piles up behind it.
        let flow = loop {
            tokio::select! {
                flow = &mut work => break flow,
                () = tokio::time::sleep(std::time::Duration::from_secs(1)) => {
                    health::queue_depth().set(cmd_rx.len() as u64);
                }
            }
        };
        health::queue_depth().set(cmd_rx.len() as u64);
        if flow.is_break() {
            break;
        }
    }

    let _ = db.close().await;
    info!("DB thread: stopped.");
}

/// Run one command. The id-block and character-creation commands work on
/// `next_id` here; every other command goes whole to the module that owns its
/// table family. `Break` is `Shutdown`.
async fn handle(
    db: &DatabaseConnection,
    event_tx: &EventTx,
    next_id: &mut i64,
    ids: &IdManagerBoot,
    max_characters: i32,
    cmd: DbCommand,
) -> ControlFlow<()> {
    match cmd {
        DbCommand::LoadCharacters { client_id, account } => {
            reload(db, event_tx, client_id, account, true).await
        }
        DbCommand::LoadSelectedCharacter {
            client_id,
            request,
            char_id,
        } => {
            let chr = match load_character(db, char_id).await {
                Ok(chr) => chr.map(Box::new),
                Err(e) => {
                    error!("DB thread: character {char_id} could not be read: {e}");
                    None
                }
            };
            let _ = event_tx.send(DbEvent::SelectedCharacterLoaded {
                client_id,
                request,
                chr,
            });
        }
        DbCommand::CreateCharacter { client_id, data } => {
            let result = if *next_id > ids.last_object_id {
                error!("IdManager: Ran out of valid ids.");
                CreateResult::Fail
            } else {
                create_character(db, next_id, max_characters, &data).await
            };
            if result == CreateResult::Ok {
                // Java caches the list after creation but does not re-send it. Cache it BEFORE the
                // CharCreateOk goes out: the client answers that with RequestGotoLobby, which is
                // served from this cache (events are handled in order on the game loop).
                reload(db, event_tx, client_id, data.account.clone(), false).await;
            }
            let _ = event_tx.send(DbEvent::CharacterCreated { client_id, result });
        }
        DbCommand::RefuseCharacterCreate {
            client_id,
            account,
            name,
        } => {
            let result = match create_checks(db, max_characters, &account, &name).await {
                Err(refusal) => refusal,
                Ok(_) => CreateResult::Fail,
            };
            let _ = event_tx.send(DbEvent::CharacterCreated { client_id, result });
        }
        DbCommand::ReserveIds { count } => {
            let (start, end) = reserve_ids(next_id, count, ids.last_object_id);
            let _ = event_tx.send(DbEvent::IdBlock { start, end });
        }
        DbCommand::Shutdown => return ControlFlow::Break(()),
        cmd @ (DbCommand::MarkDelete { .. }
        | DbCommand::RestoreCharacter { .. }
        | DbCommand::DeleteCharacter { .. }
        | DbCommand::CountCharacters { .. }
        | DbCommand::CheckNameCreatable { .. }
        | DbCommand::DeleteQuestRows { .. }
        | DbCommand::StorePlayer { .. }
        | DbCommand::StorePlayers { .. }
        | DbCommand::WipeSubclassSlot { .. }
        | DbCommand::DeleteSkillSave { .. }
        | DbCommand::StoreSubClass { .. }
        | DbCommand::UpdateOnlineStatus { .. }
        | DbCommand::SetAccessLevel { .. }
        | DbCommand::LoadSecondaryAuth { .. }
        | DbCommand::StoreAccountVar { .. }
        | DbCommand::DeleteCharVarForAll { .. }
        | DbCommand::DeleteAccountVar { .. }
        | DbCommand::DeleteAccountVarForAll { .. }
        | DbCommand::StoreDailyMission { .. }
        | DbCommand::DeleteCharVar { .. }
        | DbCommand::StoreCharVar { .. }
        | DbCommand::StorePremium { .. }
        | DbCommand::DeletePremium { .. }
        | DbCommand::StoreBufferScheme { .. }
        | DbCommand::DeleteBufferScheme { .. }
        | DbCommand::StoreFavorite { .. }
        | DbCommand::DeleteFavorite { .. }
        | DbCommand::ResetRecommends
        | DbCommand::ResetWorldChatPoints
        | DbCommand::DeleteCharacterVariableEverywhere { .. }
        | DbCommand::ResetDailySkillReuse { .. }
        | DbCommand::ResetDailyItemReuse { .. }
        | DbCommand::ResetVitality { .. }
        | DbCommand::RepairCharacter { .. }
        | DbCommand::MoveOfflineCharacter { .. }) => characters::handle(db, event_tx, cmd).await,
        cmd @ (DbCommand::InsertClan { .. }
        | DbCommand::UpdateCharClan { .. }
        | DbCommand::SaveClanSkill { .. }
        | DbCommand::DeleteClanSkill { .. }
        | DbCommand::SaveClanVariable { .. }
        | DbCommand::DeleteClanVariable { .. }
        | DbCommand::SaveClanNotice { .. }
        | DbCommand::UpdateClanLeader { .. }
        | DbCommand::UpdateClanCastle { .. }
        | DbCommand::UpdateClanBloodAlliance { .. }
        | DbCommand::UpdateClanBloodOath { .. }
        | DbCommand::UpdateClanLevel { .. }
        | DbCommand::UpdateClanReputation { .. }
        | DbCommand::UpdateClanPenalties { .. }
        | DbCommand::RemoveClanMember { .. }
        | DbCommand::SaveClanRankPrivs { .. }
        | DbCommand::UpdateCharPowerGrade { .. }
        | DbCommand::UpdateClanAlly { .. }
        | DbCommand::InsertSubPledge { .. }
        | DbCommand::UpdateSubPledge { .. }
        | DbCommand::UpdateCharAcademyLevel { .. }
        | DbCommand::UpdateCharApprenticeSponsor { .. }
        | DbCommand::UpdateCharPledgeType { .. }
        | DbCommand::InsertCrest { .. }
        | DbCommand::DeleteCrest { .. }
        | DbCommand::UpdateClanCrest { .. }
        | DbCommand::UpdateClanCrestLarge { .. }
        | DbCommand::UpdateClanAllyCrestSelf { .. }
        | DbCommand::UpdateAllyCrestForAlliance { .. }
        | DbCommand::UpsertPledgeApplicant { .. }
        | DbCommand::DeletePledgeApplicant { .. }
        | DbCommand::InsertPledgeWaiting { .. }
        | DbCommand::DeletePledgeWaiting { .. }
        | DbCommand::InsertPledgeRecruit { .. }
        | DbCommand::UpdatePledgeRecruit { .. }
        | DbCommand::DeletePledgeRecruit { .. }
        | DbCommand::SaveClanWar { .. }
        | DbCommand::DeleteClanWar { .. }
        | DbCommand::UpdateClanNewLeader { .. }
        | DbCommand::UpdateCharClanJoinExpiry { .. }
        | DbCommand::UpdateCharClanCreateExpiry { .. }
        | DbCommand::DestroyClan { .. }
        | DbCommand::StoreClanWarehouse { .. }) => clans::handle(db, cmd).await,
        cmd @ (DbCommand::InsertFriendPair { .. }
        | DbCommand::InsertBlock { .. }
        | DbCommand::DeleteBlock { .. }
        | DbCommand::InsertMentee { .. }
        | DbCommand::DeleteMentee { .. }
        | DbCommand::DeleteFriendPair { .. }
        | DbCommand::UpdateFriendMemo { .. }
        | DbCommand::UpdatePremiumItem { .. }
        | DbCommand::DeletePremiumItem { .. }
        | DbCommand::InsertPartyMatchingHistory { .. }
        | DbCommand::StoreContact { .. }
        | DbCommand::DeleteContact { .. }
        | DbCommand::CheckPetName { .. }
        | DbCommand::LoadCharDetail { .. }
        | DbCommand::StoreMail { .. }
        | DbCommand::UpdateMailFlags { .. }
        | DbCommand::DeleteMail { .. }
        | DbCommand::StoreMailItems { .. }
        | DbCommand::LoadCustomMail
        | DbCommand::LoadBirthdays { .. }
        | DbCommand::DeleteCustomMail { .. }
        | DbCommand::StoreBotReports { .. }
        | DbCommand::StorePunishment { .. }
        | DbCommand::ExpirePunishment { .. }
        | DbCommand::BanIp { .. }
        | DbCommand::StorePetitionFeedback { .. }) => social::handle(db, event_tx, cmd).await,
        cmd @ (DbCommand::InsertCommissionItem { .. }
        | DbCommand::DeleteCommissionItem { .. }
        | DbCommand::SaveBuyListStock { .. }
        | DbCommand::AddFreightItems { .. }
        | DbCommand::StoreOfflineTrader { .. }
        | DbCommand::ClearOfflineTrader { .. }
        | DbCommand::StoreManor { .. }
        | DbCommand::LoadFreightPreview { .. }
        | DbCommand::StoreOfflineItems { .. }
        | DbCommand::DeleteItemsByItemId { .. }
        | DbCommand::DeleteOwnerItemsByItemId { .. }
        | DbCommand::StoreItemAuction { .. }
        | DbCommand::StoreItemAuctionBid { .. }
        | DbCommand::DeleteItemAuctionBid { .. }
        | DbCommand::DeleteItemAuction { .. }) => commerce::handle(db, event_tx, cmd).await,
        cmd @ (DbCommand::StoreCursedWeapon { .. }
        | DbCommand::RemoveCursedWeapon { .. }
        | DbCommand::RestoreOfflineCursedOwner { .. }
        | DbCommand::ControlCursedWeaponHolder { .. }
        | DbCommand::UpdateCastleSide { .. }
        | DbCommand::UpdateCastleShowNpcCrest { .. }
        | DbCommand::UpdateCastleTicketCount { .. }
        | DbCommand::AddHiredSiegeGuard { .. }
        | DbCommand::RemoveHiredSiegeGuard { .. }
        | DbCommand::ClearHiredSiegeGuards { .. }
        | DbCommand::UpdateCastleTreasury { .. }
        | DbCommand::UpdateCastleSiegeTime { .. }
        | DbCommand::SaveSiegeClan { .. }
        | DbCommand::RemoveSiegeClan { .. }
        | DbCommand::ClearSiegeClans { .. }
        | DbCommand::SaveFort(..)
        | DbCommand::SaveFortFunction { .. }
        | DbCommand::DeleteFortFunction { .. }
        | DbCommand::SaveCastleFunction { .. }
        | DbCommand::DeleteCastleFunction { .. }
        | DbCommand::SaveFortSiegeClan { .. }
        | DbCommand::RemoveFortSiegeClan { .. }
        | DbCommand::SaveClanHallBid { .. }
        | DbCommand::RemoveClanHallBid { .. }
        | DbCommand::ClearClanHallBids { .. }
        | DbCommand::SaveClanHall { .. }
        | DbCommand::SaveResidenceFunction { .. }
        | DbCommand::RemoveResidenceFunction { .. }) => residences::handle(db, cmd).await,
        cmd @ (DbCommand::SaveOlympiad { .. }
        | DbCommand::DeleteOlympiadNobles
        | DbCommand::SaveHeroes { .. }
        | DbCommand::DeleteHeroItems { .. }
        | DbCommand::SnapshotOlympiadEom
        | DbCommand::ClaimHero { .. }
        | DbCommand::UpdateHeroMessage { .. }
        | DbCommand::SaveHeroDiary { .. }
        | DbCommand::SaveOlympiadFight { .. }
        | DbCommand::LoadHeroFights { .. }) => olympiad::handle(db, event_tx, cmd).await,
        cmd @ (DbCommand::SaveMdtHistory { .. }
        | DbCommand::SaveMdtBet { .. }
        | DbCommand::ClearMdtBets) => minigames::handle(db, cmd).await,
        cmd @ (DbCommand::StoreGrandBoss { .. }
        | DbCommand::DeletePetRow { .. }
        | DbCommand::StoreGroundItems { .. }
        | DbCommand::ClearGroundItems
        | DbCommand::DeleteGroundItem { .. }
        | DbCommand::StoreNpcRespawn { .. }
        | DbCommand::DeleteNpcRespawn { .. }
        | DbCommand::InsertInstanceTime { .. }
        | DbCommand::DeleteInstanceTime { .. }
        | DbCommand::SaveAirShip { .. }
        | DbCommand::SaveGlobalVariable { .. }
        | DbCommand::SaveUndergroundColiseum { .. }
        | DbCommand::SaveAnnouncement { .. }
        | DbCommand::DeleteAnnouncement { .. }
        | DbCommand::DeleteGlobalVariable { .. }
        | DbCommand::StorePet { .. }) => world::handle(db, cmd).await,
    }
    ControlFlow::Continue(())
}

/// Stores `items` under `owner_id` at one `(loc, loc_data)`: a warehouse, a
/// letter or the auction house. An item that kept its object id may still have
/// the row of where it was before, the `INVENTORY` one above all: that row is
/// written over.
async fn store_items_at(
    db: &DatabaseConnection,
    owner_id: i32,
    place: (&str, i32),
    items: &[ItemRow],
) {
    for it in items {
        warn_err(upsert(db, item_row_model(owner_id, it, Some(place))).await);
    }
    warn_err(store_item_extras(db, items).await);
}
