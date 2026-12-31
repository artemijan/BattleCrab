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
/// The three `General.ini` keys `ItemsOnGroundManager`'s constructor reads.
/// Passed to the DB thread rather than read there, because the thread has no
/// `Config`. The default keeps nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct GroundItemBootConfig {
    pub save_dropped_item: bool,
    pub clear_dropped_item_table: bool,
    pub empty_dropped_item_table_after_load: bool,
}

/// Confirms the pool actually points at a game database.
///
/// `characters` and `accounts` are the two tables the server cannot run without
/// and that no other database on the box would have together, which makes them
/// a cheap and unambiguous fingerprint.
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

/// The unprompted boot loads: every table the world needs before it comes up,
/// pushed to the game thread as `DbEvent`s. The game loop cannot ask for these —
/// it does not know the DB thread is up yet — so they are sent on our own
/// initiative, in dependency order.
///
/// The tail order is load-bearing: `ClansLoaded` must be sent **last**, because
/// the game loop releases the login link when it arrives.
///
/// An error means that items in a container the server later writes back could
/// not be read; the server must not run then.
pub(crate) async fn send_boot_events(
    db: &DatabaseConnection,
    cfg: &GroundItemBootConfig,
    event_tx: &EventTx,
) -> Result<(), DbErr> {
    // `GlobalVariablesManager.restoreMe()` — small, and read by boot code that
    // runs before the world is up, so it goes first.
    let _ = event_tx.send(DbEvent::GlobalVariablesLoaded {
        entries: load_or_empty(db, global_variables::Entity::find(), |r| {
            (r.var, r.value.unwrap_or_default())
        })
        .await,
    });

    // `AnnouncementsTable.getInstance()`.
    let _ = event_tx.send(DbEvent::AnnouncementsLoaded {
        rows: load_or_empty(db, announcements::Entity::find(), |r| r).await,
    });

    // `AirShipManager.load()`.
    let _ = event_tx.send(DbEvent::AirShipLicensesLoaded {
        entries: load_or_empty(db, airships::Entity::find(), |r| (r.owner_id, r.fuel)).await,
    });

    // `UndergroundColiseumManager.restoreBestTeams`.
    let _ = event_tx.send(DbEvent::UndergroundColiseumLoaded {
        best_teams: load_or_empty(db, underground_coliseum::Entity::find(), |r| {
            (r.arena_id, r.leader, r.wins)
        })
        .await,
    });

    // `ItemsOnGroundManager` construction, in Java's own order: the
    // clear-on-disabled case first, then the load, then the empty-after-load.
    if !cfg.save_dropped_item {
        // "may want to delete all items previously stored to avoid add old
        // items on reactivate" — only when the operator asked for it.
        if cfg.clear_dropped_item_table {
            clear_ground_items(db).await;
        }
    } else {
        let items = load_ground_items(db).await;
        info!("ItemsOnGroundManager: loaded {} items.", items.len());
        let _ = event_tx.send(DbEvent::GroundItemsLoaded { items });
        if cfg.empty_dropped_item_table_after_load {
            clear_ground_items(db).await;
        }
    }

    // Premium table cache, before clans so `ClansLoaded` stays the last boot
    // event (the game loop releases the login link on it).
    let _ = event_tx.send(DbEvent::PremiumLoaded {
        entries: load_premium(db).await,
    });

    // `SchemeBufferTable.load` — likewise unprompted, before `ClansLoaded`.
    let _ = event_tx.send(DbEvent::BufferSchemesLoaded {
        entries: load_buffer_schemes(db).await,
    });

    // Monster Race history + lane bets (Java `MonsterRace` constructor) —
    // likewise unprompted, before `ClansLoaded`.
    let _ = event_tx.send(DbEvent::MdtLoaded {
        history: load_mdt_history(db).await,
        bets: load_or_empty(db, mdt_bets::Entity::find(), |r| {
            (r.lane_id, r.bet.unwrap_or(0))
        })
        .await,
    });

    // Item auctions + bids (Java `ItemAuctionManager` boot load, G30.5) —
    // likewise unprompted, before `ClansLoaded`.
    let (next_auction_id, auctions) = load_item_auctions(db).await;
    let _ = event_tx.send(DbEvent::ItemAuctionsLoaded {
        next_auction_id,
        auctions,
    });

    // Mail + attachments + the offline name->id table (Java `MailManager.load`
    // and `CharInfoTable`, G30) — likewise unprompted, before `ClansLoaded`.
    let (messages, attachments) = load_mail(db).await?;
    let _ = event_tx.send(DbEvent::MailLoaded {
        messages,
        attachments,
        char_ids_by_name: load_char_ids_by_name(db).await,
        block_lists: load_all_block_lists(db).await,
    });

    // Active punishments (Java `PunishmentManager.load`, G31) — likewise
    // unprompted, before `ClansLoaded`.
    let (next_punishment_id, punishments) = load_punishments(db).await;
    let _ = event_tx.send(DbEvent::PunishmentsLoaded {
        next_id: next_punishment_id,
        punishments,
    });

    // `ItemCommissionManager`'s constructor — likewise unprompted.
    let _ = event_tx.send(DbEvent::CommissionItemsLoaded {
        rows: crate::load_commission_items(db).await?,
    });

    // `MentorManager.load` — likewise unprompted.
    let (pairs, infos) = load_mentees(db).await;
    let _ = event_tx.send(DbEvent::MenteesLoaded { pairs, infos });

    // Java `BotReportTable`'s constructor load — likewise unprompted.
    let _ = event_tx.send(DbEvent::BotReportsLoaded {
        rows: load_or_empty(db, bot_reported_char_data::Entity::find(), |r| {
            (r.bot_id, r.reporter_id, r.report_date)
        })
        .await,
    });

    // `PartyMatchingHistoryTable`'s constructor load — likewise unprompted.
    let _ = event_tx.send(DbEvent::PartyMatchingHistoryLoaded {
        rows: crate::queries::social::load_party_matching_history(db).await,
    });

    // `FavoriteBoard` favorites cache — likewise unprompted, before `ClansLoaded`.
    let _ = event_tx.send(DbEvent::FavoritesLoaded {
        entries: load_favorites(db).await,
    });

    // `DBSpawnManager.load` — likewise unprompted, before `ClansLoaded`.
    let _ = event_tx.send(DbEvent::NpcRespawnsLoaded {
        rows: load_npc_respawns(db).await,
    });

    // `InstanceManager.restoreInstanceTimes` — likewise unprompted.
    let _ = event_tx.send(DbEvent::InstanceTimesLoaded {
        rows: load_instance_times(db).await,
    });

    // `GrandBossManager.init` — likewise unprompted, before `ClansLoaded`.
    let _ = event_tx.send(DbEvent::GrandBossesLoaded {
        bosses: load_grandboss_data(db).await,
    });

    // `CursedWeaponsManager.restore` — likewise unprompted, before `ClansLoaded`.
    let _ = event_tx.send(DbEvent::CursedWeaponsLoaded {
        rows: load_cursed_weapons(db).await,
    });

    // `CastleManager.load` — likewise unprompted, before `ClansLoaded`.
    let _ = event_tx.send(DbEvent::CastlesLoaded {
        castles: load_castles(db).await,
        functions: load_castle_functions(db).await,
    });

    // `Siege.loadSiegeClan` — after castles (the game loop keys sieges off them).
    let _ = event_tx.send(DbEvent::SiegesLoaded {
        rows: load_siege_clans(db).await,
    });

    // `CastleManorManager.loadDb` — the manor production/procure state.
    let (production, procure) = load_manor(db).await;
    let _ = event_tx.send(DbEvent::ManorLoaded {
        production,
        procure,
    });

    // Clan-hall ownership — overlaid onto the static hall defs at boot.
    let _ = event_tx.send(DbEvent::ClanHallsLoaded {
        rows: load_or_empty(db, clanhall::Entity::find(), |r| r).await,
    });

    // Clan-hall auction bids — restored so escrowed adena stays accounted for.
    let _ = event_tx.send(DbEvent::ClanHallBiddersLoaded {
        rows: load_or_empty(db, clanhall_auctions_bidders::Entity::find(), |r| r).await,
    });

    // Active clan-hall function upgrades.
    let _ = event_tx.send(DbEvent::ResidenceFunctionsLoaded {
        rows: load_residence_functions(db).await,
    });

    // `Olympiad.load` — the period/cycle row + every noble's record.
    let _ = event_tx.send(load_olympiad(db).await);

    // `Hero.init` — the currently-crowned heroes (`played = 1`) + their diaries.
    let (heroes, counts) = load_heroes(db).await;
    let ids: Vec<i32> = heroes.iter().map(|h| h.char_id).collect();
    let _ = event_tx.send(DbEvent::HeroesLoaded {
        heroes,
        counts,
        diary: load_hero_diary(db).await,
        fights: load_hero_fights(db, &ids).await,
    });

    // `BuyListData.load`'s second half: the merchant stock that survived the
    // last shutdown, and how long each has left before it refills. Rows for
    // lists or items the datapack no longer declares are dropped on the game
    // thread, where the lists are.
    let _ = event_tx.send(DbEvent::BuyListStockLoaded {
        rows: load_or_empty(db, buylists::Entity::find(), |r| {
            (r.buylist_id, r.item_id, r.count, r.next_restock_time)
        })
        .await,
    });

    // `SiegeGuardManager` — the stationed siege guards, spawned at siege start,
    // and the mercenaries the owning clans hired between sieges.
    let _ = event_tx.send(DbEvent::SiegeGuardsLoaded {
        guards: load_siege_guards(db).await,
    });
    let _ = event_tx.send(DbEvent::MercenariesLoaded {
        guards: load_hired_siege_guards(db).await,
    });

    // `ClanTable`'s boot restore, likewise unprompted.
    let _ = event_tx.send(DbEvent::ClansLoaded {
        clans: load_clans(db).await?,
        wars: load_clan_wars(db).await,
        crests: load_crests(db).await,
        recruit_clans: load_recruit_clans(db).await,
        recruit_waiting: load_recruit_waiting(db).await,
        recruit_applicants: load_recruit_applicants(db).await,
        notices: load_clan_notices(db).await,
    });

    // `FortManager.loadInstances` — after the clans, which own the fortresses.
    let (forts, clans) = load_forts(db).await;
    let _ = event_tx.send(DbEvent::FortsLoaded { forts, clans });

    // `OfflineTraderTable.restoreOfflineTraders` — the stored shops, last, as
    // in `GameServer`: after the heroes (a hero trader keeps the hero gear on),
    // the clans and the residences. The rows are always read (the config lives
    // on the game thread), which also means a server that turned the feature
    // off still gets to clear them.
    let _ = event_tx.send(DbEvent::OfflineTradersLoaded {
        traders: load_offline_traders(db).await,
    });
    Ok(())
}

/// One `DatabaseIdManager.cleanDatabase` statement: the common
/// `DELETE FROM t WHERE t.c NOT IN (SELECT pc FROM pt)` shape as
/// `(table, column, parent table, parent column)`, or a statement spelled out.
enum Cleanup {
    Orphan(&'static str, &'static str, &'static str, &'static str),
    Sql(&'static str),
}

/// Java `DatabaseIdManager.cleanDatabase` (`Config.DATABASE_CLEAN_UP`):
/// delete every child row whose owner is gone, then reset the references
/// that point nowhere. Runs once at boot, before the used-id walk.
///
/// The statements run **in Java's order**, which matters: `items` is cleaned
/// before the item side tables and `pets`, and `forums` before `posts` and
/// `topic`, so a row orphaned by an earlier delete goes in the same pass.
/// Every one of Java's target tables exists in this schema. The wedding pair
/// (`AllowWedding`) is left out: the wedding mod is not ported.
///
/// Deleting nothing is the expected outcome on a healthy database. It is worth
/// running anyway because the rows it removes are invisible: an orphaned
/// `items` row still consumes its object id, which is exactly what the walk
/// after this reads.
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
        // An item belongs to a character *or* a clan warehouse; `-1` is the
        // mail/auction holding owner and is exempt.
        Sql(
            "DELETE FROM items WHERE items.owner_id NOT IN (SELECT \"charId\" FROM characters) \
             AND items.owner_id NOT IN (SELECT clan_id FROM clan_data) AND items.owner_id != -1",
        ),
        // …and the `-1` ones are orphaned only when their mail is gone.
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
        // A forum's owner is a clan or a character depending on `forum_parent`.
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

    /// Java's `UPDATE_QUERIES`: the references left pointing nowhere once the
    /// rows above are gone go back to "none".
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
            // Quoted: the columns are mixed-case (`charId`), which PostgreSQL
            // folds to lowercase unless quoted. SQLite reads the quotes alike.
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

/// One raw statement, its affected-row count, or 0 with a warning: a missing
/// table is not fatal — Java logs and carries on too, and an operator on a
/// trimmed schema should still boot.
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

/// Java `DatabaseIdManager.cleanTimestamps`, run at every boot whatever
/// `DatabaseCleanUp` says: instance re-entry stamps and saved skill reuses
/// that have already run out.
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
