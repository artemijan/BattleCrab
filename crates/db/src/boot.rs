use super::DbEvent;
use super::EventTx;
use super::clear_ground_items;
use super::load_all_block_lists;
use super::load_buffer_schemes;
use super::load_castle_functions;
use super::load_castles;
use super::load_char_ids_by_name;
use super::load_clan_notices;
use super::load_clan_wars;
use super::load_clans;
use super::load_crests;
use super::load_cursed_weapons;
use super::load_favorites;
use super::load_forts;
use super::load_grandboss_data;
use super::load_ground_items;
use super::load_hero_diary;
use super::load_hero_fights;
use super::load_heroes;
use super::load_hired_siege_guards;
use super::load_instance_times;
use super::load_item_auctions;
use super::load_mail;
use super::load_manor;
use super::load_mdt_history;
use super::load_mentees;
use super::load_npc_respawns;
use super::load_offline_traders;
use super::load_olympiad;
use super::load_or_empty;
use super::load_premium;
use super::load_punishments;
use super::load_recruit_applicants;
use super::load_recruit_clans;
use super::load_recruit_waiting;
use super::load_residence_functions;
use super::load_siege_clans;
use super::load_siege_guards;
use entities::entity::{
    airships, announcements, bot_reported_char_data, buylists, clanhall, clanhall_auctions_bidders,
    global_variables, mdt_bets, underground_coliseum,
};
use entities::sea_orm::{DatabaseConnection, DbErr, EntityTrait};
use tracing::info;
use tracing::warn;
#[derive(Debug, Clone, Copy, Default)]
pub struct GroundItemBootConfig {
    pub save_dropped_item: bool,
    pub clear_dropped_item_table: bool,
    pub empty_dropped_item_table_after_load: bool,
}

pub(crate) async fn verify_schema(db: &DatabaseConnection) -> Result<(), String> {
    let missing = commons::db::missing_tables(db, &["characters", "accounts"])
        .await
        .map_err(|e| format!("cannot inspect database schema: {e}"))?;
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "database is missing required table(s): {}",
        missing.join(", ")
    ))
}

/// Sent in dependency order; the game loop releases the login link on
/// `ClansLoaded`. An error means items in a container the server later writes
/// back could not be read: the server must not run then.
pub(crate) async fn send_boot_events(
    db: &DatabaseConnection,
    cfg: &GroundItemBootConfig,
    event_tx: &EventTx,
) -> Result<(), DbErr> {
    // Goes first: boot code reads it before the world is up.
    let _ = event_tx.send(DbEvent::GlobalVariablesLoaded {
        entries: load_or_empty(db, global_variables::Entity::find(), |r| {
            (r.var, r.value.unwrap_or_default())
        })
        .await,
    });

    let _ = event_tx.send(DbEvent::AnnouncementsLoaded {
        rows: load_or_empty(db, announcements::Entity::find(), |r| r).await,
    });

    let _ = event_tx.send(DbEvent::AirShipLicensesLoaded {
        entries: load_or_empty(db, airships::Entity::find(), |r| (r.owner_id, r.fuel)).await,
    });

    let _ = event_tx.send(DbEvent::UndergroundColiseumLoaded {
        best_teams: load_or_empty(db, underground_coliseum::Entity::find(), |r| {
            (r.arena_id, r.leader, r.wins)
        })
        .await,
    });

    // Order matters: clear when saving is disabled, then load, then empty the
    // table after the load.
    if cfg.save_dropped_item {
        let items = load_ground_items(db).await;
        info!("ItemsOnGroundManager: loaded {} items.", items.len());
        let _ = event_tx.send(DbEvent::GroundItemsLoaded { items });
        if cfg.empty_dropped_item_table_after_load {
            clear_ground_items(db).await;
        }
    } else if cfg.clear_dropped_item_table {
        clear_ground_items(db).await;
    }

    let _ = event_tx.send(DbEvent::PremiumLoaded {
        entries: load_premium(db).await,
    });

    let _ = event_tx.send(DbEvent::BufferSchemesLoaded {
        entries: load_buffer_schemes(db).await,
    });

    let _ = event_tx.send(DbEvent::MdtLoaded {
        history: load_mdt_history(db).await,
        bets: load_or_empty(db, mdt_bets::Entity::find(), |r| {
            (r.lane_id, r.bet.unwrap_or(0))
        })
        .await,
    });

    let (next_auction_id, auctions) = load_item_auctions(db).await;
    let _ = event_tx.send(DbEvent::ItemAuctionsLoaded {
        next_auction_id,
        auctions,
    });

    let (messages, attachments) = load_mail(db).await?;
    let _ = event_tx.send(DbEvent::MailLoaded {
        messages,
        attachments,
        char_ids_by_name: load_char_ids_by_name(db).await,
        block_lists: load_all_block_lists(db).await,
    });

    let (next_punishment_id, punishments) = load_punishments(db).await;
    let _ = event_tx.send(DbEvent::PunishmentsLoaded {
        next_id: next_punishment_id,
        punishments,
    });

    let _ = event_tx.send(DbEvent::CommissionItemsLoaded {
        rows: crate::load_commission_items(db).await?,
    });

    let (pairs, infos) = load_mentees(db).await;
    let _ = event_tx.send(DbEvent::MenteesLoaded { pairs, infos });

    let _ = event_tx.send(DbEvent::BotReportsLoaded {
        rows: load_or_empty(db, bot_reported_char_data::Entity::find(), |r| {
            (r.bot_id, r.reporter_id, r.report_date)
        })
        .await,
    });

    let _ = event_tx.send(DbEvent::PartyMatchingHistoryLoaded {
        rows: crate::queries::social::load_party_matching_history(db).await,
    });

    let _ = event_tx.send(DbEvent::FavoritesLoaded {
        entries: load_favorites(db).await,
    });

    let _ = event_tx.send(DbEvent::NpcRespawnsLoaded {
        rows: load_npc_respawns(db).await,
    });

    let _ = event_tx.send(DbEvent::InstanceTimesLoaded {
        rows: load_instance_times(db).await,
    });

    let _ = event_tx.send(DbEvent::GrandBossesLoaded {
        bosses: load_grandboss_data(db).await,
    });

    let _ = event_tx.send(DbEvent::CursedWeaponsLoaded {
        rows: load_cursed_weapons(db).await,
    });

    let _ = event_tx.send(DbEvent::CastlesLoaded {
        castles: load_castles(db).await,
        functions: load_castle_functions(db).await,
    });

    // Must follow the castles: the game loop keys sieges off them.
    let _ = event_tx.send(DbEvent::SiegesLoaded {
        rows: load_siege_clans(db).await,
    });

    let (production, procure) = load_manor(db).await;
    let _ = event_tx.send(DbEvent::ManorLoaded {
        production,
        procure,
    });

    let _ = event_tx.send(DbEvent::ClanHallsLoaded {
        rows: load_or_empty(db, clanhall::Entity::find(), |r| r).await,
    });

    let _ = event_tx.send(DbEvent::ClanHallBiddersLoaded {
        rows: load_or_empty(db, clanhall_auctions_bidders::Entity::find(), |r| r).await,
    });

    let _ = event_tx.send(DbEvent::ResidenceFunctionsLoaded {
        rows: load_residence_functions(db).await,
    });

    let _ = event_tx.send(load_olympiad(db).await);

    let (heroes, counts) = load_heroes(db).await;
    let ids: Vec<i32> = heroes.iter().map(|h| h.char_id).collect();
    let _ = event_tx.send(DbEvent::HeroesLoaded {
        heroes,
        counts,
        diary: load_hero_diary(db).await,
        fights: load_hero_fights(db, &ids).await,
    });

    let _ = event_tx.send(DbEvent::BuyListStockLoaded {
        rows: load_or_empty(db, buylists::Entity::find(), |r| {
            (r.buylist_id, r.item_id, r.count, r.next_restock_time)
        })
        .await,
    });

    let _ = event_tx.send(DbEvent::SiegeGuardsLoaded {
        guards: load_siege_guards(db).await,
    });
    let _ = event_tx.send(DbEvent::MercenariesLoaded {
        guards: load_hired_siege_guards(db).await,
    });

    let _ = event_tx.send(DbEvent::ClansLoaded {
        clans: load_clans(db).await?,
        wars: load_clan_wars(db).await,
        crests: load_crests(db).await,
        recruit_clans: load_recruit_clans(db).await,
        recruit_waiting: load_recruit_waiting(db).await,
        recruit_applicants: load_recruit_applicants(db).await,
        notices: load_clan_notices(db).await,
    });

    // Must follow the clans, which own the fortresses.
    let (forts, clans) = load_forts(db).await;
    let _ = event_tx.send(DbEvent::FortsLoaded { forts, clans });

    // Stored shops go last: after the heroes (a hero trader keeps the hero gear
    // on), clans and residences. Always read, so a server with the feature off
    // still clears them.
    let _ = event_tx.send(DbEvent::OfflineTradersLoaded {
        traders: load_offline_traders(db).await,
    });
    Ok(())
}

enum Cleanup {
    Orphan(&'static str, &'static str, &'static str, &'static str),
    Sql(&'static str),
}

/// The order matters: a table is cleaned before its dependents, so a row
/// orphaned by an earlier delete goes in the same pass. Runs once at boot,
/// before the used-id walk.
pub(crate) async fn clean_up_database(db: &DatabaseConnection) {
    use Cleanup::{Orphan, Sql};

    const CLEANUP: &[Cleanup] = &[
        Orphan(
            "account_gsdata",
            "account_name",
            "characters",
            "account_name",
        ),
        Orphan("character_contacts", "charId", "characters", "charId"),
        Orphan("character_contacts", "contactId", "characters", "charId"),
        Orphan("character_friends", "charId", "characters", "charId"),
        Orphan("character_friends", "friendId", "characters", "charId"),
        Orphan("character_hennas", "charId", "characters", "charId"),
        Orphan("character_macroses", "charId", "characters", "charId"),
        Orphan("character_quests", "charId", "characters", "charId"),
        Orphan("character_recipebook", "charId", "characters", "charId"),
        Orphan("character_recipeshoplist", "charId", "characters", "charId"),
        Orphan("character_shortcuts", "charId", "characters", "charId"),
        Orphan("character_skills", "charId", "characters", "charId"),
        Orphan("character_skills_save", "charId", "characters", "charId"),
        Orphan("character_subclasses", "charId", "characters", "charId"),
        Orphan("character_instance_time", "charId", "characters", "charId"),
        // `owner_id = -1` is the mail and auction holding owner and is exempt
        // here.
        Sql(
            "DELETE FROM items WHERE items.owner_id NOT IN (SELECT \"charId\" FROM characters) \
             AND items.owner_id NOT IN (SELECT clan_id FROM clan_data) AND items.owner_id != -1",
        ),
        // The `-1` items are orphaned only when their mail is gone.
        Sql(
            "DELETE FROM items WHERE items.owner_id = -1 AND upper(loc) = 'MAIL' \
             AND loc_data NOT IN (SELECT \"messageId\" FROM messages WHERE \"senderId\" = -1)",
        ),
        Orphan("item_auction_bid", "playerObjId", "characters", "charId"),
        Orphan("item_variations", "itemId", "items", "object_id"),
        Orphan("item_elementals", "itemId", "items", "object_id"),
        Orphan("item_special_abilities", "objectId", "items", "object_id"),
        Orphan("item_variables", "id", "items", "object_id"),
        Orphan("cursed_weapons", "charId", "characters", "charId"),
        Orphan("heroes", "charId", "characters", "charId"),
        Orphan("olympiad_nobles", "charId", "characters", "charId"),
        Orphan("olympiad_nobles_eom", "charId", "characters", "charId"),
        Orphan("pets", "item_obj_id", "items", "object_id"),
        Orphan("merchant_lease", "player_id", "characters", "charId"),
        Orphan("character_reco_bonus", "charId", "characters", "charId"),
        Orphan("clan_data", "leader_id", "characters", "charId"),
        Orphan("clan_data", "clan_id", "characters", "clanid"),
        Orphan("olympiad_fights", "charOneId", "characters", "charId"),
        Orphan("olympiad_fights", "charTwoId", "characters", "charId"),
        Orphan("heroes_diary", "charId", "characters", "charId"),
        Orphan("character_offline_trade", "charId", "characters", "charId"),
        Orphan(
            "character_offline_trade_items",
            "charId",
            "characters",
            "charId",
        ),
        Orphan("character_offline_play", "charId", "characters", "charId"),
        Orphan(
            "character_offline_play_group",
            "charId",
            "characters",
            "charId",
        ),
        Orphan(
            "character_offline_play_group",
            "leaderId",
            "characters",
            "charId",
        ),
        Orphan("character_tpbookmark", "charId", "characters", "charId"),
        Orphan("character_variables", "charId", "characters", "charId"),
        Orphan("bot_reported_char_data", "botId", "characters", "charId"),
        Orphan("clan_privs", "clan_id", "clan_data", "clan_id"),
        Orphan("clan_skills", "clan_id", "clan_data", "clan_id"),
        Orphan("clan_subpledges", "clan_id", "clan_data", "clan_id"),
        Orphan("clan_wars", "clan1", "clan_data", "clan_id"),
        Orphan("clan_wars", "clan2", "clan_data", "clan_id"),
        Orphan("siege_clans", "clan_id", "clan_data", "clan_id"),
        Orphan("clan_notices", "clan_id", "clan_data", "clan_id"),
        Orphan("auction_bid", "bidderId", "clan_data", "clan_id"),
        // A forum's owner is a clan or a character, depending on
        // `forum_parent`.
        Sql(
            "DELETE FROM forums WHERE forums.forum_owner_id NOT IN (SELECT clan_id FROM clan_data) \
             AND forums.forum_parent=2",
        ),
        Sql(
            "DELETE FROM forums WHERE forums.forum_owner_id NOT IN (SELECT \"charId\" FROM characters) \
             AND forums.forum_parent=3",
        ),
        Orphan("posts", "post_forum_id", "forums", "forum_id"),
        Orphan("topic", "topic_forum_id", "forums", "forum_id"),
    ];

    const UPDATES: &[&str] = &[
        "UPDATE clan_data SET auction_bid_at = 0 WHERE auction_bid_at NOT IN \
         (SELECT \"auctionId\" FROM auction_bid)",
        "UPDATE clan_data SET new_leader_id = 0 WHERE new_leader_id <> 0 AND new_leader_id NOT IN \
         (SELECT \"charId\" FROM characters)",
        "UPDATE clan_subpledges SET leader_id = 0 WHERE clan_subpledges.leader_id NOT IN \
         (SELECT \"charId\" FROM characters) AND leader_id > 0",
        "UPDATE castle SET side = 'NEUTRAL' WHERE castle.id NOT IN \
         (SELECT \"hasCastle\" FROM clan_data)",
        "UPDATE characters SET clanid = 0, clan_privs = 0, wantspeace = 0, subpledge = 0, \
         lvl_joined_academy = 0, apprentice = 0, sponsor = 0, clan_join_expiry_time = 0, \
         clan_create_expiry_time = 0 WHERE characters.clanid > 0 AND characters.clanid NOT IN \
         (SELECT clan_id FROM clan_data)",
        "UPDATE fort SET owner = 0 WHERE owner NOT IN (SELECT clan_id FROM clan_data)",
    ];

    let started = std::time::Instant::now();
    let mut cleaned = 0u64;
    for entry in CLEANUP {
        let sql = match *entry {
            // Quoted because the columns are mixed-case, which PostgreSQL folds
            // to lowercase otherwise.
            Orphan(table, column, parent, parent_column) => format!(
                "DELETE FROM \"{table}\" WHERE \"{table}\".\"{column}\" NOT IN \
                 (SELECT \"{parent_column}\" FROM \"{parent}\")"
            ),
            Sql(sql) => sql.to_string(),
        };
        cleaned += execute_logged(db, sql).await;
    }
    info!(
        "DB cleanup: removed {cleaned} orphaned row(s) in {} ms.",
        started.elapsed().as_millis()
    );
    for sql in UPDATES {
        execute_logged(db, (*sql).to_string()).await;
    }
}

async fn execute_logged(db: &DatabaseConnection, sql: String) -> u64 {
    use entities::sea_orm::{ConnectionTrait, Statement};
    match db
        .execute_raw(Statement::from_string(
            db.get_database_backend(),
            sql.clone(),
        ))
        .await
    {
        Ok(r) => r.rows_affected(),
        Err(e) => {
            warn!("DB cleanup: {sql} failed: {e}");
            0
        }
    }
}

/// Runs at every boot, whatever `DatabaseCleanUp` says.
pub(crate) async fn clean_timestamps(db: &DatabaseConnection, now: i64) {
    let mut cleaned = 0u64;
    for sql in [
        format!("DELETE FROM character_instance_time WHERE time <= {now}"),
        format!("DELETE FROM character_skills_save WHERE restore_type = 1 AND systime <= {now}"),
    ] {
        cleaned += execute_logged(db, sql).await;
    }
    info!("DB cleanup: removed {cleaned} expired timestamp(s).");
}
