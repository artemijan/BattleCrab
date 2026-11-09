//! G3 persistence test: drive the real DB thread through
//! create → load → mark-delete → restore against a temp database (SQLite, or
//! PostgreSQL under `L2R_TEST_DATABASE_URL`) using
//! the stock `characters` schema. This is the heart of the G3 gate
//! ("create a character, it persists, delete works").

use std::time::Duration;

use gameserver::db::{self, CreateResult, DbCommand, DbEvent, NewCharacter};

/// Builds the full schema in the temp database at `url`, the way production
/// gets it: the migrations.
async fn migrate(url: &str) {
    use migration::MigratorTrait;
    let db = commons::db::connect(url, 1).await.unwrap();
    migration::Migrator::up(&db, None).await.unwrap();
    db.close().await.unwrap();
}

fn new_char(name: &str) -> NewCharacter {
    NewCharacter {
        account: "acc".into(),
        name: name.into(),
        race: 0,
        class_id: 0,
        sex: 0,
        face: 1,
        hair_style: 2,
        hair_color: 3,
        x: -71338,
        y: 258271,
        z: -3104,
        max_hp: 80,
        max_mp: 30,
        skills: vec![(1177, 1)],
        items: vec![],
        shortcuts: vec![],
        macros: vec![],
        vitality_points: 0,
        variables: Vec::new(),
        title: String::new(),
    }
}

/// Build a full `PlayerSaveData` from a loaded character, mirroring what the
/// game thread's `build_save_data` gathers — the memory-first flush unit. Tests
/// mutate the child vecs, then send one `StorePlayer` to exercise the DB
/// thread's transactional reconcile (adds, in-place updates, and deletions).
fn save_from(c: &gameserver::db::CharData) -> db::PlayerSaveData {
    db::PlayerSaveData {
        store_items: true,
        base: db::PlayerSnapshot {
            object_id: c.object_id,
            name: c.name.clone(),
            level: c.level,
            max_hp: c.max_hp,
            cur_hp: c.cur_hp,
            // `CharData` carries no max CP (it is recomputed from the template
            // at spawn); current CP round-trips, so feed it back through.
            max_cp: 0,
            cur_cp: c.cur_cp,
            max_mp: c.max_mp,
            cur_mp: c.cur_mp,
            face: c.face,
            hair_style: c.hair_style,
            hair_color: c.hair_color,
            sex: c.sex,
            heading: 0,
            x: c.x,
            y: c.y,
            z: c.z,
            exp_before_death: 0,
            exp: c.exp,
            sp: c.sp,
            reputation: c.reputation,
            pvp_kills: c.pvp_kills,
            total_kills: c.total_kills,
            total_deaths: c.total_deaths,
            pk_kills: c.pk_kills,
            raidboss_points: c.raidboss_points,
            rec_have: c.rec_have,
            rec_left: c.rec_left,
            race: c.race,
            class_id: c.class_id,
            base_class_id: c.base_class_id,
            vitality_points: c.vitality_points,
            pccafe_points: c.pccafe_points,
            noble: false,
            title: c.title.clone(),
            title_color: c.title_color,
            faction: c.faction,
            language: c.language.clone(),
        },
        items: c.items.clone(),
        skills: c.skills.clone(),
        skills_by_index: Default::default(),
        hennas_by_index: Default::default(),
        shortcuts_by_index: Default::default(),
        class_index: 0,
        hennas: c.hennas.clone(),
        recipe_book: c.recipe_book.iter().map(|&id| (id, true)).collect(),
        variables: c.variables.clone(),
        pets: c.pets.clone(),
        summons: c.summons.clone(),
        daily_missions: c.daily_missions.clone(),
        purge: c.purge.clone(),
        challenge_points: c.challenge_points.clone(),
        challenge_recharges: c.challenge_recharges.clone(),
        henna_potens: c.henna_potens.clone(),
        spirits: None,
        aden_lab: vec![],
        random_craft: c.random_craft.unwrap_or_default(),
        achievement_box: c.achievement_box,
        hunt_pass: None,
        shortcuts: c.shortcuts.clone(),
        macros: c.macros.clone(),
        quests: c.quests.clone(),
        skill_reuses: c.skill_reuses.clone(),
        item_reuses: c.item_reuses.clone(),
        skill_buffs: c.skill_buffs.clone(),
    }
}

fn recv(rx: &std::sync::mpsc::Receiver<gameserver::events::GameEvent>) -> DbEvent {
    loop {
        let gameserver::events::GameEvent::Db(event) =
            rx.recv_timeout(Duration::from_secs(5)).expect("db event")
        else {
            unreachable!("the DB thread only sends DB events");
        };
        match event {
            // Boot-time pushes (id reservation, premium/grand-boss/cursed-weapon/
            // clan tables), not part of any exchange.
            DbEvent::IdBlock { .. }
            | DbEvent::GlobalVariablesLoaded { .. }
            | DbEvent::AnnouncementsLoaded { .. }
            | DbEvent::InstanceTimesLoaded { .. }
            | DbEvent::ClansLoaded { .. }
            | DbEvent::PremiumLoaded { .. }
            | DbEvent::RebirthsLoaded { .. }
            | DbEvent::MdtLoaded { .. }
            | DbEvent::ItemAuctionsLoaded { .. }
            | DbEvent::WorldExchangeLoaded { .. }
            | DbEvent::ItemTransactionsLoaded { .. }
            | DbEvent::RevengeHistoryLoaded { .. }
            | DbEvent::MableGameLoaded { .. }
            | DbEvent::LeonasRankingLoaded { .. }
            | DbEvent::ClanDungeonRankingLoaded { .. }
            | DbEvent::PunishmentsLoaded { .. }
            | DbEvent::BotReportsLoaded { .. }
            | DbEvent::CouplesLoaded { .. }
            | DbEvent::BufferSchemesLoaded { .. }
            | DbEvent::FavoritesLoaded { .. }
            | DbEvent::GrandBossesLoaded { .. }
            | DbEvent::CursedWeaponsLoaded { .. }
            | DbEvent::CastlesLoaded { .. }
            | DbEvent::FortsLoaded { .. }
            | DbEvent::SiegesLoaded { .. }
            | DbEvent::ManorLoaded { .. }
            | DbEvent::MailLoaded { .. }
            | DbEvent::ClanHallsLoaded { .. }
            | DbEvent::ClanHallBiddersLoaded { .. }
            | DbEvent::ResidenceFunctionsLoaded { .. }
            | DbEvent::SiegeGuardsLoaded { .. }
            | DbEvent::MercenariesLoaded { .. }
            | DbEvent::BuyListStockLoaded { .. }
            | DbEvent::OlympiadLoaded { .. }
            | DbEvent::HeroesLoaded { .. }
            | DbEvent::NpcRespawnsLoaded { .. }
            | DbEvent::OfflineTradersLoaded { .. }
            | DbEvent::OfflinePlayersLoaded { .. } => continue,
            other => return other,
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn create_persist_delete_restore() {
    // Temp database with the migrated schema.
    let test_db = commons::db::testing::TestDb::new("g3").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    // Run the DB thread against it.
    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    // Create a character, with the first-login variable.
    let mut hero = new_char("Hero");
    hero.variables = vec![("FIRST_LOGIN_BUFF".into(), "true".into())];
    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: hero,
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharacterCreated { result, .. } => assert_eq!(result, CreateResult::Ok),
        _ => panic!("expected CharacterCreated"),
    }
    let char_id = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(chars.len(), 1);
            assert_eq!(chars[0].name, "Hero");
            assert_eq!(chars[0].x, -71338);
            assert_eq!(chars[0].max_hp, 80);
            assert!(chars[0].object_id >= 0x10000000);
            assert_eq!(
                chars[0].variables,
                vec![("FIRST_LOGIN_BUFF".to_string(), "true".to_string())]
            );
            chars[0].object_id
        }
        _ => panic!("expected CharactersLoaded"),
    };

    // Duplicate name is rejected.
    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: new_char("Hero"),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharacterCreated { result, .. } => assert_eq!(result, CreateResult::NameExists),
        _ => panic!("expected CharacterCreated(NameExists)"),
    }

    // It persists: a fresh load still finds it.
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => assert_eq!(chars.len(), 1),
        _ => panic!("expected CharactersLoaded"),
    }

    // Mark for deletion (3-day timer) → still listed, now with a delete time.
    let delete_time = commons::util::now_millis() + 3 * 86_400_000;
    cmd_tx
        .send(DbCommand::MarkDelete {
            client_id: 1,
            account: "acc".into(),
            char_id,
            delete_time,
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(chars.len(), 1);
            assert_eq!(chars[0].delete_time, delete_time);
        }
        _ => panic!("expected CharactersLoaded"),
    }

    // Restore → delete time cleared.
    cmd_tx
        .send(DbCommand::RestoreCharacter {
            client_id: 1,
            account: "acc".into(),
            char_id,
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(chars.len(), 1);
            assert_eq!(chars[0].delete_time, 0);
        }
        _ => panic!("expected CharactersLoaded"),
    }

    // Char count for the login server's ReplyCharacters.
    cmd_tx
        .send(DbCommand::CountCharacters {
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharCount {
            count, del_times, ..
        } => {
            assert_eq!(count, 1);
            assert!(del_times.is_empty());
        }
        _ => panic!("expected CharCount"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// The login server-select char count (`CountCharacters` → `ReplyCharacters`)
/// must match the char-select list the client sees: a character whose deletion
/// timer has expired is purged and excluded from the count, while one still
/// counting down is kept. Regression for the login screen over-reporting when
/// an expired-deletion row lingered (no GS load had purged it yet).
#[tokio::test]
async fn login_char_count_excludes_expired_deletions() {
    let test_db = commons::db::testing::TestDb::new("charcount").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    // Three characters on the account.
    for name in ["Alive", "Pending", "Doomed"] {
        cmd_tx
            .send(DbCommand::CreateCharacter {
                client_id: 1,
                data: new_char(name),
            })
            .unwrap();
        recv(&event_rx); // CharacterCreated
        recv(&event_rx); // CharactersLoaded
    }
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    let chars = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => chars,
        _ => panic!("expected CharactersLoaded"),
    };
    let id_of = |n: &str| chars.iter().find(|c| c.name == n).unwrap().object_id;
    let now = commons::util::now_millis();

    // "Pending" is counting down (future); "Doomed" already expired — stamped
    // directly so no `LoadCharacters` purge intervenes before the count.
    cmd_tx
        .send(DbCommand::MarkDelete {
            client_id: 1,
            account: "acc".into(),
            char_id: id_of("Pending"),
            delete_time: now + 3 * 86_400_000,
        })
        .unwrap();
    recv(&event_rx); // CharactersLoaded (Pending kept — still counting down)
    {
        use models::entity::characters::{Column, Entity};
        use models::sea_orm::sea_query::Expr;
        use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
        let db = commons::db::connect(&url, 1).await.unwrap();
        Entity::update_many()
            .col_expr(Column::Deletetime, Expr::value(1_i64))
            .filter(Column::CharId.eq(id_of("Doomed")))
            .exec(&db)
            .await
            .unwrap();
        db.close().await.unwrap();
    }

    // The login count: 3 rows → 2 (Doomed purged), 1 pending-deletion timestamp.
    cmd_tx
        .send(DbCommand::CountCharacters {
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharCount {
            count, del_times, ..
        } => {
            assert_eq!(count, 2, "expired deletion excluded from the login count");
            assert_eq!(
                del_times.len(),
                1,
                "only the still-counting-down deletion is reported"
            );
        }
        _ => panic!("expected CharCount"),
    }

    // …and the expired row is actually purged, so the char-select list agrees.
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(chars.len(), 2, "two characters remain");
            assert!(
                !chars.iter().any(|c| c.name == "Doomed"),
                "expired char purged"
            );
        }
        _ => panic!("expected CharactersLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// G9.6: initial shortcuts/macros persist at creation (ITEM entries resolved
/// to the created items' object ids, missing items dropped), the runtime
/// upsert/delete commands round-trip, and macro commands survive the
/// `type,d1,d2[,cmd];` column encoding.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shortcuts_and_macros_persist() {
    use gameserver::model::shortcut::{Macro, MacroCmd, MacroType, ShortcutType};

    let test_db = commons::db::testing::TestDb::new("g96").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    let sc = |slot: i32, kind: ShortcutType, id: i32, level: i32| db::NewShortcut {
        slot,
        page: 0,
        kind,
        id,
        level,
    };
    let preset = Macro {
        id: 10000,
        icon: 1,
        name: "preset".into(),
        descr: "d".into(),
        acronym: "p".into(),
        commands: vec![
            MacroCmd {
                entry: 0,
                kind: MacroType::Skill,
                d1: 1177,
                d2: 1,
                cmd: String::new(),
            },
            MacroCmd {
                entry: 1,
                kind: MacroType::Text,
                d1: 0,
                d2: 0,
                cmd: "/loc".into(),
            },
        ],
    };
    let mut data = new_char("Shorty");
    data.items = vec![db::NewItem {
        item_id: 2369,
        count: 1,
        paperdoll_index: Some(5),
    }];
    data.shortcuts = vec![
        sc(0, ShortcutType::Action, 2, 0),
        sc(1, ShortcutType::Item, 2369, 0),
        sc(2, ShortcutType::Item, 999, 0), // item the class didn't get — dropped
        sc(3, ShortcutType::Skill, 1177, 1),
        sc(4, ShortcutType::Macro, 10000, 0),
    ];
    data.macros = vec![preset.clone()];

    cmd_tx
        .send(DbCommand::CreateCharacter { client_id: 1, data })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharacterCreated { result, .. } => assert_eq!(result, CreateResult::Ok),
        _ => panic!("expected CharacterCreated"),
    }
    let loaded = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            let c = &chars[0];
            assert_eq!(c.items.len(), 1);
            let item_oid = c.items[0].object_id;
            assert_eq!(c.shortcuts.len(), 4, "missing-item shortcut dropped");
            let item_sc = c
                .shortcuts
                .iter()
                .find(|s| s.kind == ShortcutType::Item)
                .unwrap();
            assert_eq!(
                item_sc.id, item_oid,
                "ITEM shortcut resolved to the created object id"
            );
            assert!(
                c.shortcuts
                    .iter()
                    .any(|s| s.kind == ShortcutType::Skill && s.id == 1177 && s.level == 1)
            );
            assert!(
                c.shortcuts
                    .iter()
                    .any(|s| s.kind == ShortcutType::Macro && s.id == 10000)
            );
            assert_eq!(c.macros.len(), 1);
            assert_eq!(
                c.macros[0].commands, preset.commands,
                "commands column round-trips"
            );
            c.clone()
        }
        _ => panic!("expected CharactersLoaded"),
    };

    // Memory-first flush: the game thread mutates its in-memory copy (overwrite
    // slot 0, delete slot 3, replace the preset macro with a user macro) and
    // sends one `StorePlayer`. The DB thread's `store_player` reconciles every
    // child table in a transaction — in-place updates, deletions, and untouched
    // rows (the item + skill + surviving shortcuts) all in one write.
    let mut save = save_from(&loaded);
    // A base `characters` column (pccafe_points) round-trips through the flush.
    save.base.pccafe_points = 4200;
    save.base.title = "Good".to_string();
    save.base.title_color = 0x00FF00;
    save.base.faction = 1;
    // The item's transmog look rides `item_variables`; the collection is
    // written by owner, the character's and the account's.
    save.items[0].transmog_id = 2;
    // The blessed state rides `item_variables` too.
    save.items[0].blessed = true;
    for (owner, item_ids) in [
        (loaded.object_id.to_string(), vec![4, 2]),
        ("acc".into(), vec![6]),
    ] {
        cmd_tx
            .send(DbCommand::StoreTransmogs { owner, item_ids })
            .unwrap();
    }
    cmd_tx
        .send(DbCommand::StoreTransmogs {
            owner: loaded.object_id.to_string(),
            item_ids: vec![2],
        })
        .unwrap();
    // Raid points ride the same `characters` row (G23).
    save.base.raidboss_points = 137;
    for sc in save
        .shortcuts
        .iter_mut()
        .filter(|s| s.slot == 0 && s.page == 0)
    {
        sc.kind = ShortcutType::Skill;
        sc.id = 1177;
        sc.level = 2;
    }
    save.shortcuts.retain(|s| !(s.slot == 3 && s.page == 0));
    save.macros = vec![Macro {
        id: 1000,
        icon: 0,
        name: "mine".into(),
        descr: String::new(),
        acronym: String::new(),
        commands: vec![],
    }];
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save),
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            let c = &chars[0];
            assert_eq!(c.shortcuts.len(), 3);
            let slot0 = c
                .shortcuts
                .iter()
                .find(|s| s.slot == 0 && s.page == 0)
                .unwrap();
            assert_eq!(
                (slot0.kind, slot0.id, slot0.level),
                (ShortcutType::Skill, 1177, 2),
                "slot overwritten in place"
            );
            assert!(
                !c.shortcuts.iter().any(|s| s.slot == 3),
                "deleted slot gone"
            );
            assert_eq!(c.macros.len(), 1);
            assert_eq!(c.macros[0].id, 1000, "preset deleted, user macro kept");
            // Untouched child rows survive the reconcile.
            assert_eq!(c.items.len(), 1, "item preserved");
            assert!(
                c.skills.iter().any(|&(id, lvl, _)| id == 1177 && lvl == 1),
                "skill preserved"
            );
            assert_eq!(c.pccafe_points, 4200, "pccafe points persisted");
            assert_eq!(
                (c.title.as_str(), c.title_color, c.faction),
                ("Good", 0x00FF00, 1),
                "title, its color and the faction persisted"
            );
            assert_eq!(c.raidboss_points, 137, "raid points persisted");
            assert_eq!(c.items[0].transmog_id, 2, "the transmog look persisted");
            assert!(c.items[0].blessed, "the blessed state persisted");
            assert_eq!(
                c.transmogs,
                vec![(false, 2), (false, 4), (true, 6)],
                "both owners' looks, by item id, the repeat kept once"
            );
        }
        _ => panic!("expected CharactersLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// G10: friendship rows round-trip — the pair insert writes both directions,
/// the reload joins the friend's name/level/class, and the pair delete
/// removes both rows.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn friendships_persist() {
    let test_db = commons::db::testing::TestDb::new("g10").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    // Two characters on separate accounts.
    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: new_char("Aria"),
        })
        .unwrap();
    recv(&event_rx); // CharacterCreated
    let aria = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => chars[0].object_id,
        _ => panic!("expected CharactersLoaded"),
    };
    let mut second = new_char("Boro");
    second.account = "acc2".into();
    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 2,
            data: second,
        })
        .unwrap();
    recv(&event_rx);
    let boro = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => chars[0].object_id,
        _ => panic!("expected CharactersLoaded"),
    };

    // Befriend + reload: both sides see each other with joined columns.
    cmd_tx
        .send(DbCommand::InsertFriendPair { a: aria, b: boro })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(chars[0].friends.len(), 1);
            let f = &chars[0].friends[0];
            assert_eq!((f.char_id, f.name.as_str(), f.level), (boro, "Boro", 1));
        }
        _ => panic!("expected CharactersLoaded"),
    }
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 2,
            account: "acc2".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(chars[0].friends.len(), 1);
            assert_eq!(chars[0].friends[0].char_id, aria);
        }
        _ => panic!("expected CharactersLoaded"),
    }

    // Unfriend removes both rows.
    cmd_tx
        .send(DbCommand::DeleteFriendPair { a: boro, b: aria })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => assert!(chars[0].friends.is_empty()),
        _ => panic!("expected CharactersLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// G11: quest-state rows persist and reload through the real DB thread —
/// var upserts, the repeatable/non-repeatable delete split, and the
/// orphan-var filter (vars without a `<state>` row don't load).
#[tokio::test]
async fn quest_states_persist() {
    use gameserver::model::quest::{QuestState, state};

    let test_db = commons::db::testing::TestDb::new("g11").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: new_char("Ques"),
        })
        .unwrap();
    recv(&event_rx); // CharacterCreated
    let loaded = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => chars[0].clone(),
        _ => panic!("expected CharactersLoaded"),
    };

    let quest = "Q00623_TheFinestFood";
    // Flush the quest STARTED at cond 2 as one memory-first `StorePlayer`. The DB
    // thread writes one `<state>` row + a `cond` row inside the reconcile
    // transaction; the load path rebuilds the `QuestState`.
    {
        let mut save = save_from(&loaded);
        let mut qs = QuestState {
            state: state::STARTED,
            ..Default::default()
        };
        qs.vars.insert("cond".into(), "2".into());
        save.quests.insert(quest.into(), qs);
        cmd_tx
            .send(DbCommand::StorePlayer {
                save: Box::new(save),
            })
            .unwrap();
    }
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            let quests = &chars[0].quests;
            assert_eq!(quests.len(), 1);
            let qs = &quests[quest];
            assert_eq!(qs.state, state::STARTED);
            assert_eq!(qs.cond(), 2);
        }
        _ => panic!("expected CharactersLoaded"),
    }

    // Non-repeatable exit (COMPLETED, vars cleared): flushing the quest with an
    // empty var set makes the reconcile drop the old `cond` row and keep only
    // the `<state>` row — Java's `keep_state` delete, now a consequence of the
    // full-state rewrite.
    {
        let mut save = save_from(&loaded);
        save.quests.insert(
            quest.into(),
            QuestState {
                state: state::COMPLETED,
                ..Default::default()
            },
        );
        cmd_tx
            .send(DbCommand::StorePlayer {
                save: Box::new(save),
            })
            .unwrap();
    }
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            let qs = &chars[0].quests[quest];
            assert_eq!(qs.state, state::COMPLETED);
            assert!(qs.vars.is_empty(), "COMPLETED keeps only <state>");
        }
        _ => panic!("expected CharactersLoaded"),
    }

    // Repeatable exit (quest forgotten): flushing with no quest at all makes the
    // reconcile delete every row for it.
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save_from(&loaded)),
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => assert!(chars[0].quests.is_empty()),
        _ => panic!("expected CharactersLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// Recommendations round-trip through `character_reco_bonus` (Java
/// `Player.create` seed → `loadRecommendations` → `storeRecommendations`): a new
/// character loads with rec_left=20/rec_have=0, and a flush persists updated
/// counts.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recommendations_persist() {
    let test_db = commons::db::testing::TestDb::new("reco").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    // Create → the seed row grants 20 recommendations to give.
    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: new_char("Recruit"),
        })
        .unwrap();
    assert!(matches!(
        recv(&event_rx),
        DbEvent::CharacterCreated {
            result: CreateResult::Ok,
            ..
        }
    ));
    let loaded = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(
                (chars[0].rec_have, chars[0].rec_left),
                (0, 20),
                "new character seed"
            );
            chars[0].clone()
        }
        _ => panic!("expected CharactersLoaded"),
    };

    // Flush updated counts (recommended a few players, received one).
    let mut save = save_from(&loaded);
    save.base.rec_have = 7;
    save.base.rec_left = 13;
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save),
        })
        .unwrap();

    // Reload → the flushed counts survive.
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(
                (chars[0].rec_have, chars[0].rec_left),
                (7, 13),
                "flushed counts persist"
            );
        }
        _ => panic!("expected CharactersLoaded"),
    }

    // The daily reset command zeroes rec_left and decays rec_have for the
    // offline row (rec_have 7 <= 20 → 0).
    cmd_tx.send(DbCommand::ResetRecommends).unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(
                (chars[0].rec_have, chars[0].rec_left),
                (0, 0),
                "daily reset"
            );
        }
        _ => panic!("expected CharactersLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// G13.9: skill reuse cooldowns round-trip through `character_skills_save`
/// (Java `storeEffect`/`restoreEffects`, reuse half). A cooldown ending in the
/// future survives the reload; one that already elapsed while offline is
/// filtered out; and a flush with no cooldowns clears the table.
#[tokio::test]
async fn skill_reuse_cooldowns_persist() {
    let test_db = commons::db::testing::TestDb::new("g139").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: new_char("Cooldown"),
        })
        .unwrap();
    recv(&event_rx); // CharacterCreated
    let loaded = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => chars[0].clone(),
        _ => panic!("expected CharactersLoaded"),
    };

    let now = commons::util::now_millis();
    let mut save = save_from(&loaded);
    save.skill_reuses = vec![
        db::SkillReuseRow {
            reuse_key: 1177,
            skill_level: 3,
            reuse_delay: 300_000,
            systime_ms: now + 120_000,
        },
        db::SkillReuseRow {
            reuse_key: 1178,
            skill_level: 1,
            reuse_delay: 10_000,
            systime_ms: now - 5_000,
        },
    ];
    // `character_item_reuse_save` rides the same flush; its load keeps every
    // row (the restore applies the floor).
    save.item_reuses = vec![db::ItemReuseRow {
        item_id: 4625,
        item_obj_id: 9001,
        reuse_delay: 5_000,
        systime_ms: now + 3_000,
    }];
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save),
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            let r = &chars[0].skill_reuses;
            assert_eq!(
                r.len(),
                1,
                "the already-elapsed cooldown is filtered on load"
            );
            assert_eq!(
                (r[0].reuse_key, r[0].skill_level, r[0].reuse_delay),
                (1177, 3, 300_000)
            );
            assert!(
                r[0].systime_ms >= now + 120_000 - 5_000,
                "future systime preserved"
            );
            assert_eq!(
                chars[0].item_reuses,
                vec![db::ItemReuseRow {
                    item_id: 4625,
                    item_obj_id: 9001,
                    reuse_delay: 5_000,
                    systime_ms: now + 3_000,
                }]
            );
        }
        _ => panic!("expected CharactersLoaded"),
    }

    // A flush with no live cooldowns clears the table (the reconcile always deletes).
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save_from(&loaded)),
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert!(chars[0].skill_reuses.is_empty());
            assert!(chars[0].item_reuses.is_empty());
        }
        _ => panic!("expected CharactersLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// Active buffs round-trip through `character_skills_save` (Java
/// `storeEffect`/`restoreEffects`, buff half). The stored `remaining_time` is
/// relative and comes back **verbatim** however much wall-clock time passed —
/// a buff's countdown is frozen while the character is offline, which is the
/// whole difference between this and `skill_reuse_cooldowns_persist` above.
/// Buff and reuse rows also have to coexist in the one table without either
/// kind bleeding into the other's load.
#[tokio::test]
async fn active_buffs_persist_with_frozen_countdown() {
    let test_db = commons::db::testing::TestDb::new("buffsave").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: new_char("Buffed"),
        })
        .unwrap();
    recv(&event_rx); // CharacterCreated
    let loaded = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => chars[0].clone(),
        _ => panic!("expected CharactersLoaded"),
    };

    let now = commons::util::now_millis();
    let mut save = save_from(&loaded);
    // Wind Walk with 20 min left, Might with 5 s left, and an already-dead row.
    save.skill_buffs = vec![
        db::SkillBuffRow {
            skill_id: 1204,
            skill_level: 2,
            remaining_time_secs: 1200,
        },
        db::SkillBuffRow {
            skill_id: 1068,
            skill_level: 3,
            remaining_time_secs: 5,
        },
        db::SkillBuffRow {
            skill_id: 1085,
            skill_level: 1,
            remaining_time_secs: 0,
        },
    ];
    // A cooldown shares the table; it must not come back as a buff.
    save.skill_reuses = vec![db::SkillReuseRow {
        reuse_key: 1177,
        skill_level: 3,
        reuse_delay: 300_000,
        systime_ms: now + 120_000,
    }];
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save),
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            let b = &chars[0].skill_buffs;
            // Java's `restoreEffects` has no filter: a non-positive time
            // restores with the skill's own duration (a stored toggle).
            assert_eq!(b.len(), 3, "the zero-remaining buff loads too");
            // `buff_index` order is preserved, so the bar comes back as stored.
            assert_eq!(
                (b[0].skill_id, b[0].skill_level, b[0].remaining_time_secs),
                (1204, 2, 1200)
            );
            assert_eq!(
                (b[1].skill_id, b[1].skill_level, b[1].remaining_time_secs),
                (1068, 3, 5)
            );
            assert_eq!(
                (b[2].skill_id, b[2].skill_level, b[2].remaining_time_secs),
                (1085, 1, 0)
            );
            assert_eq!(
                chars[0].skill_reuses.len(),
                1,
                "the reuse row loads as a reuse, not a buff"
            );
        }
        _ => panic!("expected CharactersLoaded"),
    }

    // A flush with no live buffs clears them (the reconcile always deletes).
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save_from(&loaded)),
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => assert!(chars[0].skill_buffs.is_empty()),
        _ => panic!("expected CharactersLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// G29: a pet row round-trips through the real `pets` table — written by the
/// character flush, keyed by its collar's object id, and reloaded at login.
///
/// This is the gate's "and it persists": the in-memory half is covered by
/// `servitor_tests`, but only this exercises the actual schema, so a column
/// name or bind-order mistake shows up here rather than in production.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pets_persist() {
    let test_db = commons::db::testing::TestDb::new("g29pets").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    let mut data = new_char("Beastmaster");
    // The Wolf Collar this pet is bound to.
    data.items = vec![db::NewItem {
        item_id: 2375,
        count: 1,
        paperdoll_index: None,
    }];
    cmd_tx
        .send(DbCommand::CreateCharacter { client_id: 1, data })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharacterCreated { result, .. } => assert_eq!(result, CreateResult::Ok),
        _ => panic!("expected CharacterCreated"),
    }
    let loaded = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert!(chars[0].pets.is_empty(), "a new character owns no pets");
            chars[0].clone()
        }
        _ => panic!("expected CharactersLoaded"),
    };
    let collar_oid = loaded.items[0].object_id;

    // Summon + wound the pet, then flush the character.
    let mut save = save_from(&loaded);
    save.pets = vec![db::PetRow {
        collar_object_id: collar_oid,
        name: "Wolf".into(),
        level: 5,
        cur_hp: 91.5,
        cur_mp: 20.0,
        exp: 12_345,
        sp: 67,
        fed: 140,
        // Java stores this as the literal string "true"/"false"; the reconnect
        // resummon reads it back to decide whether the pet was out at logout.
        restore: true,
        // Essence `pet_evolves` and `pet_skills` ride with the row.
        evolve: Some((35, 1)),
        skills: vec![(49022, 4), (49201, 2)],
    }];
    // A servitor row rides along: unlike a pet it has no collar, so it is
    // rebuilt from the summoning skill id on the next login.
    save.summons = vec![db::SummonRow {
        summon_skill_id: 1111,
        cur_hp: 320,
        cur_mp: 45,
        remaining_secs: 900,
        // The servitor's own buffs ride with it.
        buffs: vec![db::SkillBuffRow {
            skill_id: 1144,
            skill_level: 1,
            remaining_time_secs: 480,
        }],
    }];
    // Essence daily mission entries ride with the character too.
    let mission = db::DailyMissionRow {
        reward_id: 2005,
        status: 2,
        progress: 417,
        last_completed: 1_700_000_000_000,
    };
    save.daily_missions = vec![mission];
    // And the purge points.
    let purge = db::PurgeRow {
        category: 3,
        points: 412_000,
        keys: 2,
        remaining_keys: 37,
    };
    save.purge = vec![purge];
    // And the enchant challenge points.
    save.challenge_points = vec![(1, 42)];
    save.challenge_recharges = vec![(1, 5, 2)];
    // And the dye potentials.
    save.henna_potens = vec![(1, 3, 2, 15, 2), (2, 0, 1, 0, 1)];
    // And the elemental spirits.
    let spirit = db::SpiritRow {
        experience: 4321,
        attack_points: 2,
        crit_damage_points: 1,
        in_use: true,
        ..db::SpiritRow::new(3)
    };
    save.spirits = Some(vec![spirit]);
    // And the Aden laboratory, written twice: the second replaces.
    let lab = db::AdenLabRow {
        boss_id: 1,
        unlocked_page: 6,
        opened_cards: 2,
        drawn_options: Some(String::new()),
        confirmed_options: Some("1,5,1,7".into()),
        transcend_level: 0,
    };
    save.aden_lab = vec![
        db::AdenLabRow {
            unlocked_page: 3,
            ..lab.clone()
        },
        lab.clone(),
    ];
    // And random craft's row.
    let craft = db::RandomCraftRow {
        full_points: 3,
        points: 1_250_000,
        sayha_roll: true,
        slots: [
            (92408, 1, true, 17),
            (91912, 10_000, false, 20),
            (0, 0, false, 20),
            (0, 0, false, 20),
            (0, 0, false, 20),
        ],
    };
    save.random_craft = craft;
    // And the achievement box's.
    let boxes = db::AchievementBoxRow {
        box_owned: 2,
        monster_points: 412,
        pvp_points: 3,
        pending_slot: 2,
        open_time: 1_800_000_000_000,
        slots: [(4, 1), (3, 3), (0, 0), (0, 0)],
    };
    save.achievement_box = Some(boxes);
    // And the account's hunt pass.
    let pass = db::HuntPassRow {
        current_step: 4,
        points: 1200,
        reward_step: 2,
        premium: true,
        premium_reward_step: 3,
        sayha_available: 12_000,
        sayha_used: 600,
        reward_alert: true,
    };
    save.hunt_pass = Some(("acc".into(), pass));
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save),
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    let reloaded = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            let c = &chars[0];
            assert_eq!(c.daily_missions, vec![mission]);
            assert_eq!(c.purge, vec![purge]);
            assert_eq!(c.challenge_points, vec![(1, 42)]);
            assert_eq!(c.challenge_recharges, vec![(1, 5, 2)]);
            assert_eq!(c.henna_potens, vec![(1, 3, 2, 15, 2), (2, 0, 1, 0, 1)]);
            assert_eq!(c.spirits, vec![spirit]);
            assert_eq!(c.aden_lab, vec![lab.clone()]);
            assert_eq!(c.random_craft, Some(craft));
            assert_eq!(c.achievement_box, Some(boxes));
            assert_eq!(c.hunt_pass, Some(pass));
            assert_eq!(c.pets.len(), 1, "the pet row came back");
            let p = &c.pets[0];
            assert_eq!(
                p.collar_object_id, collar_oid,
                "keyed by the collar's object id"
            );
            assert_eq!(p.level, 5);
            assert_eq!(p.exp, 12_345);
            assert_eq!(p.sp, 67);
            assert_eq!(p.fed, 140);
            assert_eq!(p.evolve, Some((35, 1)));
            assert_eq!(p.skills, vec![(49022, 4), (49201, 2)]);
            assert_eq!(p.cur_hp, 91.5, "fractional HP survives the column type");
            assert!(
                p.restore,
                "the 'was out at logout' flag round-trips as a string column"
            );
            assert_eq!(c.summons.len(), 1, "the servitor row came back");
            assert_eq!(c.summons[0].summon_skill_id, 1111);
            assert_eq!(
                c.summons[0].remaining_secs, 900,
                "its lifetime is not reset by a relog"
            );
            assert_eq!(c.summons[0].buffs.len(), 1, "and its own buffs came back");
            assert_eq!(c.summons[0].buffs[0].skill_id, 1144);
            assert_eq!(
                c.summons[0].buffs[0].remaining_time_secs, 480,
                "with their remaining time"
            );
            assert_eq!(c.items.len(), 1, "the collar itself is untouched");
            c.clone()
        }
        _ => panic!("expected CharactersLoaded"),
    };

    // A second flush must *update* the row, not duplicate it — the upsert runs
    // on every save, so a wrong conflict target would grow the table forever.
    let mut save = save_from(&reloaded);
    save.pets[0].fed = 30;
    save.pets[0].level = 6;
    save.pets[0].restore = false;
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save),
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(
                chars[0].pets.len(),
                1,
                "re-saving updates in place, no duplicate row"
            );
            assert_eq!(chars[0].pets[0].fed, 30);
            assert_eq!(chars[0].pets[0].level, 6);
            assert!(!chars[0].pets[0].restore, "and it can be cleared again");
        }
        _ => panic!("expected CharactersLoaded"),
    }

    // The season reset deletes every pass.
    cmd_tx.send(DbCommand::DeleteAllHuntPass).unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => assert_eq!(chars[0].hunt_pass, None),
        _ => panic!("expected CharactersLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// Current CP round-trips through `characters.curCp` (Java `storeCharBase`
/// writes it, `Player.restore` reads it back). The loader used to drop the
/// column entirely, so a flushed CP value was written and then ignored on the
/// next login.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_cp_persists() {
    let test_db = commons::db::testing::TestDb::new("cp").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: new_char("Cepe"),
        })
        .unwrap();
    assert!(matches!(
        recv(&event_rx),
        DbEvent::CharacterCreated {
            result: CreateResult::Ok,
            ..
        }
    ));
    let loaded = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            // Java stores a fresh character's `curCp` as the status default, 0.
            assert_eq!(chars[0].cur_cp, 0.0, "new character starts at 0 CP");
            chars[0].clone()
        }
        _ => panic!("expected CharactersLoaded"),
    };

    // Log out with a partly-drained CP bar.
    let mut save = save_from(&loaded);
    save.base.max_cp = 210;
    save.base.cur_cp = 137.5;
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save),
        })
        .unwrap();

    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(chars[0].cur_cp, 137.5, "flushed CP survives the reload");
        }
        _ => panic!("expected CharactersLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// **`characters.expBeforeDeath` survives the relog.** Java writes it in
/// `UPDATE_CHARACTER` and reads it in `restore`, which is what lets a player
/// die, log out, come back and *then* be resurrected with a share of the exp
/// the death took. The port kept the value on the live `Player` only, so the
/// logout threw it away and the resurrection restored nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn restorable_exp_survives_a_relog() {
    let test_db = commons::db::testing::TestDb::new("rexp").await;
    let url = test_db.url.clone();

    migrate(&url).await;

    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.clone(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );

    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: new_char("Cepe"),
        })
        .unwrap();
    assert!(matches!(
        recv(&event_rx),
        DbEvent::CharacterCreated {
            result: CreateResult::Ok,
            ..
        }
    ));
    let loaded = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(
                chars[0].lost_exp_on_death, 0,
                "a fresh character has nothing to restore"
            );
            chars[0].clone()
        }
        _ => panic!("expected CharactersLoaded"),
    };

    // Die (the penalty already applied), then log out: the column holds the
    // **pre-death** total, which is what Java's `restoreExp` subtracts from.
    let mut save = save_from(&loaded);
    save.base.exp = 1_000_000;
    save.base.exp_before_death = 1_240_000;
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save),
        })
        .unwrap();

    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(
                chars[0].lost_exp_on_death, 240_000,
                "the resurrection still has 240k of lost exp to hand back"
            );
        }
        _ => panic!("expected CharactersLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// Starts a DB thread on `url` and returns it with its first id block — the
/// one it hands the game thread unprompted at boot.
fn boot_db_thread(
    url: &str,
) -> (
    tokio::sync::mpsc::UnboundedSender<DbCommand>,
    std::sync::mpsc::Receiver<gameserver::events::GameEvent>,
    std::thread::JoinHandle<()>,
    i64,
) {
    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let handle = db::spawn(
        url.to_string(),
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        cmd_rx,
        db::EventTx(event_tx),
    );
    let start = loop {
        let gameserver::events::GameEvent::Db(event) = event_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("db event")
        else {
            unreachable!("the DB thread only sends DB events");
        };
        if let DbEvent::IdBlock { start, .. } = event {
            break start;
        }
    };
    (cmd_tx, event_rx, handle, start)
}

/// After a restart, object ids must resume above every id already stored.
/// The high-water mark comes from `MAX(charId)` / `MAX(object_id)`; on
/// PostgreSQL an `INTEGER`'s `MAX` decoded as `i64` failed, read as "no rows",
/// and ids restarted from the bottom — onto existing characters and items.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ids_resume_above_the_stored_ones_after_a_restart() {
    let test_db = commons::db::testing::TestDb::new("nextid").await;
    let url = test_db.url.clone();
    migrate(&url).await;

    let (cmd_tx, event_rx, handle, _) = boot_db_thread(&url);
    let mut hero = new_char("Hero");
    hero.items = vec![db::NewItem {
        item_id: 57,
        count: 100,
        paperdoll_index: None,
    }];
    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: hero,
        })
        .unwrap();
    assert!(matches!(
        recv(&event_rx),
        DbEvent::CharacterCreated {
            result: CreateResult::Ok,
            ..
        }
    ));
    let char_id = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => chars[0].object_id,
        _ => panic!("expected CharactersLoaded"),
    };
    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();

    let (cmd_tx, _event_rx, handle, start) = boot_db_thread(&url);
    assert!(
        start > i64::from(char_id) + 1,
        "ids restart at {start}, but character {char_id} and its item already hold ids"
    );
    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// Rows a character owns outside its own containers belong to their systems:
/// a mail attachment stored under its sender neither loads into the sender's
/// inventory (where it would exist twice) nor goes when the sender saves.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mail_attachments_stay_out_of_the_senders_items() {
    let test_db = commons::db::testing::TestDb::new("mailrows").await;
    let url = test_db.url.clone();
    migrate(&url).await;
    let (cmd_tx, event_rx, handle, _) = boot_db_thread(&url);
    cmd_tx
        .send(DbCommand::CreateCharacter {
            client_id: 1,
            data: new_char("Sender"),
        })
        .unwrap();
    assert!(matches!(
        recv(&event_rx),
        DbEvent::CharacterCreated {
            result: CreateResult::Ok,
            ..
        }
    ));
    let loaded = match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => chars[0].clone(),
        _ => panic!("expected CharactersLoaded"),
    };
    let attachment = db::ItemRow {
        elementals: Default::default(),
        object_id: 0x7000_0001,
        item_id: 57,
        count: 1000,
        enchant_level: 0,
        loc: "MAIL".into(),
        loc_data: 5,
        custom_type1: 0,
        custom_type2: 0,
        mana_left: -1,
        time: -1,
        augment_mineral: 0,
        augment_option1: 0,
        augment_option2: 0,
        augment_option3: 0,
        ensoul_options: [0; 2],
        ensoul_special_option: 0,
        transmog_id: 0,
        blessed: false,
        visual_id: 0,
        visual_stone_id: 0,
    };
    cmd_tx
        .send(DbCommand::StoreMailItems {
            message_id: 5,
            owner_id: loaded.object_id,
            items: vec![attachment],
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::StorePlayer {
            save: Box::new(save_from(&loaded)),
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::LoadCharacters {
            client_id: 1,
            account: "acc".into(),
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert!(
                chars[0].items.iter().all(|r| r.object_id != 0x7000_0001),
                "the attachment is not the sender's item"
            );
        }
        _ => panic!("expected CharactersLoaded"),
    }
    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();

    use models::sea_orm::EntityTrait;
    let conn = commons::db::connect(&url, 1).await.unwrap();
    let row = models::entity::items::Entity::find_by_id(0x7000_0001)
        .one(&conn)
        .await
        .unwrap();
    assert_eq!(
        row.and_then(|r| r.loc).as_deref(),
        Some("MAIL"),
        "the sender's save left the attachment alone"
    );
    conn.close().await.unwrap();
    test_db.remove().await;
}

/// The world exchange's writes: a listed item is upserted at `EXCHANGE` with
/// its augmentation, its listing row is replaced by id, and both come back
/// at the next boot. A destroyed item takes its attribute rows with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn world_exchange_rows_survive_a_restart() {
    let test_db = commons::db::testing::TestDb::new("wxrows").await;
    let url = test_db.url.clone();
    migrate(&url).await;
    let item = |object_id: i32, loc: &str, option: i32| db::ItemRow {
        elementals: {
            let mut e = gameserver::model::inventory::Elementals::default();
            e.set(gameserver::model::stats::Element::Holy, 40);
            e.set(gameserver::model::stats::Element::Fire, 10);
            e
        },
        object_id,
        item_id: 1060,
        count: 4,
        enchant_level: 0,
        loc: loc.into(),
        loc_data: 0,
        custom_type1: 0,
        custom_type2: 0,
        mana_left: -1,
        time: -1,
        augment_mineral: 0,
        augment_option1: option,
        augment_option2: 0,
        augment_option3: 0,
        ensoul_options: [0; 2],
        ensoul_special_option: 0,
        transmog_id: 0,
        blessed: false,
        visual_id: 0,
        visual_stone_id: 0,
    };
    let row = |status: i32| db::WorldExchangeRow {
        world_exchange_id: 3,
        item_object_id: 0x7000_0001,
        item_status: status,
        category_id: 3,
        price: 5,
        old_owner_id: 77,
        start_time: 10,
        end_time: 20,
    };
    let (cmd_tx, _event_rx, handle, _) = boot_db_thread(&url);
    // Written first at the inventory, then moved to the exchange.
    for loc in ["INVENTORY", "EXCHANGE"] {
        cmd_tx
            .send(DbCommand::StoreExchangeItem {
                owner_id: 77,
                item: item(0x7000_0001, loc, 9),
            })
            .unwrap();
    }
    cmd_tx
        .send(DbCommand::StoreExchangeItem {
            owner_id: 77,
            item: item(0x7000_0002, "EXCHANGE", 8),
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::DeleteItemRow {
            object_id: 0x7000_0002,
        })
        .unwrap();
    for status in [0, 1] {
        cmd_tx
            .send(DbCommand::StoreWorldExchange {
                rows: vec![row(status)],
            })
            .unwrap();
    }
    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();

    let (cmd_tx, event_rx, handle, _) = boot_db_thread(&url);
    let (rows, items) = loop {
        let gameserver::events::GameEvent::Db(event) = event_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("db event")
        else {
            unreachable!("the DB thread only sends DB events");
        };
        if let DbEvent::WorldExchangeLoaded { rows, items } = event {
            break (rows, items);
        }
    };
    assert_eq!(rows, [row(1)]);
    assert_eq!(items.len(), 1);
    assert_eq!(
        (items[0].object_id, items[0].augment_option1, items[0].count),
        (0x7000_0001, 9, 4)
    );
    // Loaded in `elemType` order, as the table's key reads back.
    assert_eq!(
        items[0].elementals.iter().collect::<Vec<_>>(),
        [
            (gameserver::model::stats::Element::Fire, 10),
            (gameserver::model::stats::Element::Holy, 40)
        ]
    );
    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();

    use models::sea_orm::EntityTrait;
    let conn = commons::db::connect(&url, 1).await.unwrap();
    assert!(
        models::entity::item_variations::Entity::find_by_id(0x7000_0002)
            .one(&conn)
            .await
            .unwrap()
            .is_none(),
        "the destroyed item's augmentation went with it"
    );
    conn.close().await.unwrap();
    test_db.remove().await;
}

/// `RankManager`'s character ranking reads the stored characters: recent,
/// access level 0, above level 39, by exp, the race and class places beside;
/// and `RankingHistory` keeps a day's rank and exp, read back latest first.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_character_ranking_and_its_history() {
    let test_db = commons::db::testing::TestDb::new("rank").await;
    let url = test_db.url.clone();
    migrate(&url).await;
    let (cmd_tx, event_rx, handle, _) = boot_db_thread(&url);

    // (name, race, level, exp, kills, deaths, pvp kills)
    let chars = [
        ("Low", 0, 39, 9_000_000_000, 9, 0, 0),
        ("Second", 0, 60, 2_000_000, 5, 1, 4),
        ("First", 1, 70, 5_000_000, 2, 3, 2),
        ("Third", 0, 50, 1_000_000, 1, 7, 0),
    ];
    let mut loaded = Vec::new();
    for (name, race, ..) in chars {
        let mut c = new_char(name);
        c.race = race;
        cmd_tx
            .send(DbCommand::CreateCharacter {
                client_id: 1,
                data: c,
            })
            .unwrap();
        assert!(matches!(
            recv(&event_rx),
            DbEvent::CharacterCreated {
                result: CreateResult::Ok,
                ..
            }
        ));
        if let DbEvent::CharactersLoaded { chars, .. } = recv(&event_rx) {
            loaded = chars;
        }
    }
    for (name, _, level, exp, kills, deaths, pvp) in chars {
        let c = loaded.iter().find(|c| c.name == name).unwrap();
        let mut save = save_from(c);
        save.base.level = level;
        save.base.exp = exp;
        save.base.total_kills = kills;
        save.base.total_deaths = deaths;
        save.base.pvp_kills = pvp;
        cmd_tx
            .send(DbCommand::StorePlayer {
                save: Box::new(save),
            })
            .unwrap();
    }
    let id = |name: &str| loaded.iter().find(|c| c.name == name).unwrap().object_id;
    // Clans led by First and Second; Third leads one it is not in.
    for (clan_id, name, leader, exp, member) in [
        (501, "Alpha", "First", 100, true),
        (502, "Beta", "Second", 300, true),
        (503, "Gamma", "Third", 900, false),
    ] {
        cmd_tx
            .send(DbCommand::InsertClan {
                clan_id,
                name: name.into(),
                leader_id: id(leader),
            })
            .unwrap();
        cmd_tx
            .send(DbCommand::UpdateClanExp { clan_id, exp })
            .unwrap();
        if member {
            cmd_tx
                .send(DbCommand::UpdateCharClan {
                    char_id: id(leader),
                    clan_id,
                    clan_privs: 0,
                })
                .unwrap();
        }
    }

    cmd_tx
        .send(DbCommand::LoadCharacterRanking {
            since: commons::util::now_millis() - 60_000,
        })
        .unwrap();
    let DbEvent::CharacterRankingLoaded { lists } = recv(&event_rx) else {
        panic!("expected CharacterRankingLoaded");
    };
    let db::RankingRows {
        chars: rows,
        pvp,
        clans,
        ..
    } = *lists;
    // By total kills; the race place is the exp one.
    let pvp: Vec<(i32, i32, i32, i32, i32, i32)> = pvp
        .iter()
        .map(|r| {
            (
                r.char_id,
                r.kills,
                r.deaths,
                r.points,
                r.race_rank,
                r.clan_id,
            )
        })
        .collect();
    assert_eq!(
        pvp,
        vec![
            (id("Second"), 5, 1, 4, 1, 502),
            (id("First"), 2, 3, 2, 1, 501),
            (id("Third"), 1, 7, 0, 2, 0),
        ]
    );
    let clans: Vec<(i32, &str, &str, i32, i64)> = clans
        .iter()
        .map(|c| {
            (
                c.clan_id,
                c.clan_name.as_str(),
                c.leader_name.as_str(),
                c.leader_level,
                c.exp,
            )
        })
        .collect();
    assert_eq!(
        clans,
        vec![
            (502, "Beta", "Second", 60, 300),
            (501, "Alpha", "First", 70, 100)
        ]
    );
    let ranked: Vec<(i32, i32, i32, i32)> = rows
        .iter()
        .map(|r| (r.char_id, r.level, r.race_rank, r.class_rank))
        .collect();
    assert_eq!(
        ranked,
        vec![
            (id("First"), 70, 1, 1),
            (id("Second"), 60, 1, 2),
            (id("Third"), 50, 2, 3),
        ]
    );
    // Nobody seen since a minute from now.
    cmd_tx
        .send(DbCommand::LoadCharacterRanking {
            since: commons::util::now_millis() + 60_000,
        })
        .unwrap();
    assert!(matches!(
        recv(&event_rx),
        DbEvent::CharacterRankingLoaded { lists } if lists.chars.is_empty()
    ));

    let first = id("First");
    for (day, ranking, exp) in [(99, 3, 10), (105, 2, 20), (106, 1, 30), (106, 1, 40)] {
        cmd_tx
            .send(DbCommand::StoreRankingHistory {
                char_id: first,
                day,
                ranking,
                exp,
                oldest_day: day - 6,
            })
            .unwrap();
    }
    cmd_tx
        .send(DbCommand::LoadRankingHistory {
            client_id: 7,
            char_id: first,
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::RankingHistoryLoaded {
            client_id, rows, ..
        } => {
            assert_eq!(client_id, 7);
            // Day 99 fell out of the week; the second day-106 store updated.
            assert_eq!(rows, vec![(106, 1, 40), (105, 2, 20)]);
        }
        _ => panic!("expected RankingHistoryLoaded"),
    }

    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// `RankManager`'s olympiad, hero and pet lists, `ExOlympiadMyRankingInfo`'s
/// places this cycle and last, and a new crown keeping the old heroes'
/// rows (uncrowned) and counts.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_olympiad_hero_and_pet_rankings() {
    use gameserver::db::{HeroRow, OlympiadNobleRow};
    use models::sea_orm::{ActiveModelTrait, IntoActiveModel};
    let test_db = commons::db::testing::TestDb::new("rank_oly").await;
    let url = test_db.url.clone();
    migrate(&url).await;
    let (cmd_tx, event_rx, handle, _) = boot_db_thread(&url);

    let mut loaded = Vec::new();
    for (name, sex) in [("Ana", 1), ("Bo", 0)] {
        let mut c = new_char(name);
        c.sex = sex;
        cmd_tx
            .send(DbCommand::CreateCharacter {
                client_id: 1,
                data: c,
            })
            .unwrap();
        assert!(matches!(
            recv(&event_rx),
            DbEvent::CharacterCreated {
                result: CreateResult::Ok,
                ..
            }
        ));
        if let DbEvent::CharactersLoaded { chars, .. } = recv(&event_rx) {
            loaded = chars;
        }
    }
    let id = |name: &str| loaded.iter().find(|c| c.name == name).unwrap().object_id;
    let (ana, bo) = (id("Ana"), id("Bo"));
    for name in ["Ana", "Bo"] {
        let c = loaded.iter().find(|c| c.name == name).unwrap();
        let mut save = save_from(c);
        save.base.level = 50;
        save.base.base_class_id = 88;
        cmd_tx
            .send(DbCommand::StorePlayer {
                save: Box::new(save),
            })
            .unwrap();
    }
    let noble = |char_id, points, won| OlympiadNobleRow {
        char_id,
        class_id: 88,
        points,
        comp_done: 8,
        comp_won: won,
        comp_lost: 1,
        comp_drawn: 2,
        comp_done_week: 0,
    };
    let save_olympiad = |nobles| DbCommand::SaveOlympiad {
        current_cycle: 3,
        period: 0,
        olympiad_end: 0,
        validation_end: 0,
        next_weekly_change: 0,
        nobles,
    };
    // Last cycle Bo led; this one Ana does.
    cmd_tx
        .send(save_olympiad(vec![noble(ana, 30, 5), noble(bo, 50, 7)]))
        .unwrap();
    cmd_tx.send(DbCommand::SnapshotOlympiadEom).unwrap();
    cmd_tx
        .send(save_olympiad(vec![noble(ana, 70, 5), noble(bo, 50, 7)]))
        .unwrap();
    let hero = |char_id| HeroRow {
        char_id,
        class_id: 88,
        count: 1,
        name: String::new(),
        clan_id: 0,
        message: String::new(),
        claimed: false,
    };
    // Ana was crowned, then Bo: Ana's row stays, uncrowned.
    cmd_tx
        .send(DbCommand::SaveHeroes {
            heroes: vec![hero(ana)],
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::SaveHeroes {
            heroes: vec![hero(bo)],
        })
        .unwrap();

    cmd_tx
        .send(DbCommand::LoadOlympiadMyRanking {
            client_id: 4,
            char_id: ana,
            class_id: 88,
        })
        .unwrap();
    match recv(&event_rx) {
        DbEvent::OlympiadMyRankingLoaded {
            client_id,
            current,
            previous,
            hero,
        } => {
            assert_eq!(client_id, 4);
            assert_eq!(current, (1, 5, 1, 2, 70));
            assert_eq!(previous, (2, 5, 1, 2, 30));
            assert_eq!(hero, (1, 0));
        }
        _ => panic!("expected OlympiadMyRankingLoaded"),
    }

    // Ana's pets: one evolved above level 39, one not evolved, one at 39.
    let conn = commons::db::connect(&url, 1).await.unwrap();
    for (collar, level, evolved) in [
        (0x7100_0001, 45, true),
        (0x7100_0002, 60, false),
        (0x7100_0003, 39, true),
    ] {
        models::entity::items::Model {
            owner_id: Some(ana),
            object_id: collar,
            item_id: Some(93_000),
            count: 1,
            enchant_level: Some(0),
            loc: Some("INVENTORY".into()),
            loc_data: Some(0),
            time_of_use: None,
            custom_type1: Some(0),
            custom_type2: Some(0),
            mana_left: -1,
            time: -1,
        }
        .into_active_model()
        .insert(&conn)
        .await
        .unwrap();
        models::entity::pets::Model {
            item_obj_id: collar,
            name: Some("Swift Kitty".into()),
            level,
            cur_hp: None,
            cur_mp: None,
            exp: Some(i64::from(level) * 1000),
            sp: Some(0),
            fed: Some(0),
            owner_id: ana,
            restore: "false".into(),
        }
        .into_active_model()
        .insert(&conn)
        .await
        .unwrap();
        if evolved {
            models::entity::pet_evolves::Model {
                item_obj_id: i64::from(collar),
                index: 2,
                level: 1,
            }
            .into_active_model()
            .insert(&conn)
            .await
            .unwrap();
        }
    }

    cmd_tx
        .send(DbCommand::LoadCharacterRanking {
            since: commons::util::now_millis() - 60_000,
        })
        .unwrap();
    let DbEvent::CharacterRankingLoaded { lists } = recv(&event_rx) else {
        panic!("expected CharacterRankingLoaded");
    };
    let oly: Vec<(i32, i32, i32, i32)> = lists
        .olympiad
        .iter()
        .map(|r| (r.char_id, r.points, r.class_id, r.hero_count))
        .collect();
    assert_eq!(oly, vec![(ana, 70, 88, 1), (bo, 50, 88, 1)]);
    // Only the crowned hero, with last cycle's record.
    let heroes: Vec<(&str, bool, i32, i32)> = lists
        .heroes
        .iter()
        .map(|h| (h.name.as_str(), h.male, h.points, h.won))
        .collect();
    assert_eq!(heroes, vec![("Bo", true, 50, 7)]);
    let pets: Vec<(i32, i32, i32, Option<&str>)> = lists
        .pets
        .iter()
        .map(|p| (p.item_obj_id, p.item_id, p.owner_id, p.name.as_deref()))
        .collect();
    assert_eq!(pets, vec![(0x7100_0001, 93_000, ana, Some("Swift Kitty"))]);

    conn.close().await.unwrap();
    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// The wedding mod's rows: a couple inserted, a second one married and a
/// third deleted come back at the next boot — the married one engaged only,
/// since `married` is stored `"1"` and read with `Boolean.parseBoolean`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn couples_survive_a_restart_unmarried() {
    use gameserver::model::wedding::Couple;
    let test_db = commons::db::testing::TestDb::new("couples").await;
    let url = test_db.url.clone();
    migrate(&url).await;
    let couple = |id: i32| Couple {
        id,
        player1_id: 100 + id,
        player2_id: 200 + id,
        married: false,
        affianced_date: 5,
        wedding_date: 5,
    };
    let (cmd_tx, _event_rx, handle, _) = boot_db_thread(&url);
    for id in [1, 2, 3] {
        cmd_tx
            .send(DbCommand::InsertCouple { couple: couple(id) })
            .unwrap();
    }
    cmd_tx
        .send(DbCommand::MarryCouple {
            id: 2,
            wedding_date: 9,
        })
        .unwrap();
    cmd_tx.send(DbCommand::DeleteCouple { id: 3 }).unwrap();
    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();

    let (cmd_tx, event_rx, handle, _) = boot_db_thread(&url);
    let couples = loop {
        let gameserver::events::GameEvent::Db(event) = event_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("db event")
        else {
            unreachable!("the DB thread only sends DB events");
        };
        if let DbEvent::CouplesLoaded { couples } = event {
            break couples;
        }
    };
    let married = Couple {
        wedding_date: 9,
        ..couple(2)
    };
    assert_eq!(couples, [couple(1), married]);
    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}

/// The boot read of `announcements`, from the shipped rows through the
/// game thread's insert, update and delete.
fn boot_announcements(
    rx: &std::sync::mpsc::Receiver<gameserver::events::GameEvent>,
) -> Vec<db::AnnouncementRow> {
    loop {
        if let gameserver::events::GameEvent::Db(DbEvent::AnnouncementsLoaded { rows }) =
            rx.recv_timeout(Duration::from_secs(5)).expect("db event")
        {
            return rows;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn announcements_load_store_and_delete() {
    let test_db = commons::db::testing::TestDb::new("announcements").await;
    let url = test_db.url.clone();
    migrate(&url).await;

    let (cmd_tx, event_rx, handle, _) = boot_db_thread(&url);
    let shipped = boot_announcements(&event_rx);
    assert_eq!(
        shipped
            .iter()
            .map(|r| r.content.as_str())
            .collect::<Vec<_>>(),
        [
            "Thanks for using L2jMobius!",
            "[=http://www.l2jmobius.org/=]"
        ]
    );
    assert!(
        shipped
            .iter()
            .all(|r| r.kind == 0 && r.author == "L2jMobius")
    );
    let auto = db::AnnouncementRow {
        id: 3,
        kind: 3,
        initial: 5000,
        delay: 60_000,
        repeat: -1,
        author: "GM".into(),
        content: "auto".into(),
    };
    cmd_tx
        .send(DbCommand::InsertAnnouncement {
            row: auto.clone(),
            auto: true,
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::UpdateAnnouncement {
            row: db::AnnouncementRow {
                kind: 1,
                content: "edited".into(),
                author: "GM".into(),
                // Not written for a plain one.
                initial: 99,
                ..shipped[0].clone()
            },
            auto: false,
        })
        .unwrap();
    cmd_tx
        .send(DbCommand::DeleteAnnouncement { id: shipped[1].id })
        .unwrap();
    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();

    let (cmd_tx, event_rx, handle, _) = boot_db_thread(&url);
    let rows = boot_announcements(&event_rx);
    assert_eq!(
        rows,
        [
            db::AnnouncementRow {
                kind: 1,
                content: "edited".into(),
                author: "GM".into(),
                ..shipped[0].clone()
            },
            auto,
        ]
    );
    cmd_tx.send(DbCommand::Shutdown).unwrap();
    tokio::task::spawn_blocking(move || handle.join())
        .await
        .unwrap()
        .unwrap();
    test_db.remove().await;
}
