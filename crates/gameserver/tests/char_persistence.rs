//! G3 persistence test: drive the real DB thread through
//! create → load → mark-delete → restore against a temp database (SQLite, or
//! PostgreSQL under `L2R_TEST_DATABASE_URL`) using
//! the stock `characters` schema. This is the heart of the G3 gate
//! ("create a character, it persists, delete works").

use std::time::Duration;

use data::model::char_data::{CharData, ItemRow};
use db::{CreateResult, DbCommand, DbEvent, NewCharacter};
use gameserver::game_loop::channel::GameEvent;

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
        level: 1,
        exp: 0,
        max_hp: 80,
        max_mp: 30,
        skills: vec![(1177, 1)],
        items: vec![],
        shortcuts: vec![],
        macros: vec![],
        vitality_points: 0,
        variables: Vec::new(),
    }
}

/// Build a full `PlayerSaveData` from a loaded character, mirroring what the
/// game thread's `build_save_data` gathers — the memory-first flush unit. Tests
/// mutate the child vecs, then send one `StorePlayer` to exercise the DB
/// thread's transactional reconcile (adds, in-place updates, and deletions).
fn save_from(c: &CharData) -> db::PlayerSaveData {
    db::PlayerSaveData {
        store_items: true,
        base: db::PlayerSnapshot {
            object_id: c.object_id,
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
            online_time: 0,
            online: 0,
            exp: c.exp,
            sp: c.sp,
            reputation: c.reputation,
            pvp_kills: c.pvp_kills,
            pk_kills: c.pk_kills,
            raidboss_points: c.raidboss_points,
            rec_have: c.rec_have,
            rec_left: c.rec_left,
            race: c.race,
            class_id: c.class_id,
            base_class_id: c.base_class_id,
            vitality_points: c.vitality_points,
            pccafe_points: c.pccafe_points,
            fame: c.fame,
            bookmark_slot: c.bookmark_slot,
            noble: false,
            exalted: false,
            title: c.title.clone(),
            title_color: c.title_color,
            faction: c.faction,
            name: c.name.clone(),
        },
        items: c.items.clone(),
        skills: c.skills.clone(),
        skills_by_index: Default::default(),
        hennas_by_index: Default::default(),
        shortcuts_by_index: Default::default(),
        class_index: 0,
        subclasses: c.subclasses.clone(),
        hennas: c.hennas.clone(),
        recipe_book: c.recipe_book.iter().map(|&id| (id, true)).collect(),
        variables: c.variables.clone(),
        pets: c.pets.clone(),
        summons: c.summons.clone(),
        summon_effects: c.summon_effects.clone(),
        shortcuts: c.shortcuts.clone(),
        macros: c.macros.clone(),
        bookmarks: c.bookmarks.clone(),
        quests: c.quests.clone(),
        skill_reuses: c.skill_reuses.clone(),
        skill_buffs: c.skill_buffs.clone(),
        item_reuses: c.item_reuses.clone(),
    }
}

/// The DB thread on a scratch database with the real schema, driven the way the
/// game thread drives it.
struct TestDb {
    scratch: commons::db::testing::TestDb,
    cmds: tokio::sync::mpsc::UnboundedSender<DbCommand>,
    events: std::sync::mpsc::Receiver<GameEvent>,
    thread: std::thread::JoinHandle<()>,
    /// The start of the first id block, which the DB thread hands the game
    /// thread unprompted at boot.
    first_id: i64,
}

impl TestDb {
    async fn boot(tag: &str) -> Self {
        let scratch = migration::testing::migrated_db(tag).await;
        let url = scratch.url.clone();
        Self::boot_at(scratch, url)
    }

    /// The DB thread connects to `url`, which names the `scratch` database.
    fn boot_at(scratch: commons::db::testing::TestDb, url: String) -> Self {
        let (cmds, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
        let (event_tx, events) = std::sync::mpsc::channel();
        let thread = db::spawn(
            url,
            1,
            7,
            db::IdManagerBoot::dist(false),
            db::GroundItemBootConfig {
                save_dropped_item: false,
                clear_dropped_item_table: false,
                empty_dropped_item_table_after_load: false,
            },
            cmd_rx,
            gameserver::game_loop::channel::db_event_tx(event_tx),
        );
        let mut booted = Self {
            scratch,
            cmds,
            events,
            thread,
            first_id: 0,
        };
        booted.first_id = booted.wait_for(|event| match event {
            DbEvent::IdBlock { start, .. } => Some(start),
            _ => None,
        });
        booted
    }

    /// Ends the DB thread once it has done all it was sent.
    async fn stop(self) -> commons::db::testing::TestDb {
        self.send(DbCommand::Shutdown);
        tokio::task::spawn_blocking(move || self.thread.join())
            .await
            .unwrap()
            .unwrap();
        self.scratch
    }

    /// The server's next start, on the same database.
    async fn restart(self) -> Self {
        let scratch = self.stop().await;
        let url = scratch.url.clone();
        Self::boot_at(scratch, url)
    }

    async fn shutdown(self) {
        self.stop().await.remove().await;
    }

    /// A connection of the test's own, past the DB thread.
    async fn connect(&self) -> entities::sea_orm::DatabaseConnection {
        commons::db::connect(&self.scratch.url, 1).await.unwrap()
    }

    fn send(&self, command: DbCommand) {
        self.cmds.send(command).unwrap();
    }

    fn next_event(&self) -> DbEvent {
        let GameEvent::Db(event) = self
            .events
            .recv_timeout(Duration::from_secs(5))
            .expect("db event")
        else {
            unreachable!("the DB thread only sends DB events");
        };
        event
    }

    /// Reads events until `pick` takes one, the boot's included.
    fn wait_for<T>(&self, mut pick: impl FnMut(DbEvent) -> Option<T>) -> T {
        loop {
            if let Some(picked) = pick(self.next_event()) {
                return picked;
            }
        }
    }

    /// The next event that answers a command.
    fn recv(&self) -> DbEvent {
        loop {
            match self.next_event() {
                // Boot-time pushes (id reservation, premium/grand-boss/cursed-weapon/
                // clan tables), not part of any exchange.
                DbEvent::IdBlock { .. }
                | DbEvent::GlobalVariablesLoaded { .. }
                | DbEvent::AnnouncementsLoaded { .. }
                | DbEvent::UndergroundColiseumLoaded { .. }
                | DbEvent::ClansLoaded { .. }
                | DbEvent::PremiumLoaded { .. }
                | DbEvent::MdtLoaded { .. }
                | DbEvent::ItemAuctionsLoaded { .. }
                | DbEvent::PunishmentsLoaded { .. }
                | DbEvent::BotReportsLoaded { .. }
                | DbEvent::PartyMatchingHistoryLoaded { .. }
                | DbEvent::MenteesLoaded { .. }
                | DbEvent::CommissionItemsLoaded { .. }
                | DbEvent::BufferSchemesLoaded { .. }
                | DbEvent::FavoritesLoaded { .. }
                | DbEvent::AirShipLicensesLoaded { .. }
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
                | DbEvent::InstanceTimesLoaded { .. }
                | DbEvent::OfflineTradersLoaded { .. } => continue,
                other => return other,
            }
        }
    }

    /// The character list, which has to be the next answer.
    fn recv_characters(&self) -> Vec<CharData> {
        match self.recv() {
            DbEvent::CharactersLoaded { chars, .. } => chars,
            _ => panic!("expected CharactersLoaded"),
        }
    }

    /// Creates a character and returns it as its account's list has it. The
    /// list is cached before `CharCreateOk` goes out (b8458176f).
    fn create(&self, data: NewCharacter) -> CharData {
        let name = data.name.clone();
        self.send(DbCommand::CreateCharacter { client_id: 1, data });
        let chars = self.recv_characters();
        match self.recv() {
            DbEvent::CharacterCreated { result, .. } => assert_eq!(result, CreateResult::Ok),
            _ => panic!("expected CharacterCreated"),
        }
        chars
            .into_iter()
            .find(|c| c.name == name)
            .expect("the new character is listed")
    }

    /// Creates a character that carries one stack of each `(item id, count)`.
    fn create_with_items(&self, name: &str, items: &[(i32, i64)]) -> CharData {
        let mut data = new_char(name);
        data.items = items
            .iter()
            .map(|&(item_id, count)| db::NewItem {
                item_id,
                count,
                paperdoll_index: None,
            })
            .collect();
        self.create(data)
    }

    /// The characters of `account` as they are read back.
    fn load(&self, account: &str) -> Vec<CharData> {
        self.send(DbCommand::LoadCharacters {
            client_id: 1,
            account: account.into(),
        });
        self.recv_characters()
    }

    /// [`Self::load`] of the account [`new_char`] creates on.
    fn reload(&self) -> Vec<CharData> {
        self.load("acc")
    }

    /// Stores `save`, then reads the account's characters back.
    fn store(&self, save: db::PlayerSaveData) -> Vec<CharData> {
        self.send(DbCommand::StorePlayer {
            save: Box::new(save),
        });
        self.reload()
    }

    /// Stamps `char_id`'s deletion as long expired, straight into the table:
    /// the next load or count purges the character.
    async fn expire_deletion(&self, char_id: i32) {
        use entities::entity::characters::{Column, Entity};
        use entities::sea_orm::sea_query::Expr;
        use entities::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
        let db = self.connect().await;
        Entity::update_many()
            .col_expr(Column::Deletetime, Expr::value(1_i64))
            .filter(Column::CharId.eq(char_id))
            .exec(&db)
            .await
            .unwrap();
        db.close().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn create_persist_delete_restore() {
    let test_db = TestDb::boot("g3").await;

    // Create a character: the only one of its account.
    let hero = test_db.create(new_char("Hero"));
    assert_eq!((hero.x, hero.max_hp), (-71338, 80));
    assert!(hero.object_id >= 0x10000000);
    let char_id = hero.object_id;

    // Duplicate name is rejected.
    test_db.send(DbCommand::CreateCharacter {
        client_id: 1,
        data: new_char("Hero"),
    });
    match test_db.recv() {
        DbEvent::CharacterCreated { result, .. } => assert_eq!(result, CreateResult::NameExists),
        _ => panic!("expected CharacterCreated(NameExists)"),
    }

    // It persists: a fresh load still finds it.
    let chars = test_db.reload();
    assert_eq!(chars.len(), 1);

    // Mark for deletion (3-day timer) → still listed, now with a delete time.
    let delete_time = commons::util::now_millis() + 3 * 86_400_000;
    test_db.send(DbCommand::MarkDelete {
        client_id: 1,
        account: "acc".into(),
        char_id,
        delete_time,
    });
    let chars = test_db.recv_characters();
    assert_eq!(chars.len(), 1);
    assert_eq!(chars[0].delete_time, delete_time);

    // Restore → delete time cleared.
    test_db.send(DbCommand::RestoreCharacter {
        client_id: 1,
        account: "acc".into(),
        char_id,
    });
    let chars = test_db.recv_characters();
    assert_eq!(chars.len(), 1);
    assert_eq!(chars[0].delete_time, 0);

    // Char count for the login server's ReplyCharacters.
    test_db.send(DbCommand::CountCharacters {
        account: "acc".into(),
    });
    match test_db.recv() {
        DbEvent::CharCount {
            count, del_times, ..
        } => {
            assert_eq!(count, 1);
            assert!(del_times.is_empty());
        }
        _ => panic!("expected CharCount"),
    }

    test_db.shutdown().await;
}

/// A select's read runs behind the saves queued before it, and echoes its
/// request; a character that is not there answers `None`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_selected_character_is_read_after_the_saves_before_it() {
    let test_db = TestDb::boot("selected").await;
    let char_id = test_db.create(new_char("Hero")).object_id;
    let ask = |request, char_id| {
        test_db.send(DbCommand::LoadSelectedCharacter {
            client_id: 1,
            request,
            char_id,
        });
    };
    let selected = || match test_db.recv() {
        DbEvent::SelectedCharacterLoaded { request, chr, .. } => (request, chr),
        _ => panic!("expected SelectedCharacterLoaded"),
    };
    ask(7, char_id);
    let (request, before) = selected();
    let before = before.expect("the character is there");
    assert_eq!((request, before.object_id), (7, char_id));
    let mut save = save_from(&before);
    save.base.sp = before.sp + 5;
    test_db.send(DbCommand::StorePlayer {
        save: Box::new(save),
    });
    ask(8, char_id);
    let (request, after) = selected();
    assert_eq!((request, after.unwrap().sp), (8, before.sp + 5));
    ask(9, 1);
    let (request, missing) = selected();
    assert!(request == 9 && missing.is_none());

    test_db.shutdown().await;
}

/// One child table that cannot be read refuses the character, in the select
/// and in the list: a save of the rest would replace the rows that were not
/// read. Once it can be, the character is whole again, augment included.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unreadable_item_variations_refuse_the_character() {
    use entities::sea_orm::ConnectionTrait;
    let test_db = TestDb::boot("unreadable").await;
    let hero = test_db.create_with_items("Hero", &[(80, 1)]);
    let mut save = save_from(&hero);
    save.items[0].augment_mineral = 8723;
    save.items[0].augment_option1 = 14_561;
    save.items[0].augment_option2 = 16_340;
    test_db.store(save);

    let db = test_db.connect().await;
    for (from, to, there) in [
        ("item_variations", "item_variations_away", false),
        ("item_variations_away", "item_variations", true),
    ] {
        db.execute_unprepared(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .await
            .unwrap();
        test_db.send(DbCommand::LoadSelectedCharacter {
            client_id: 1,
            request: 10,
            char_id: hero.object_id,
        });
        let selected = match test_db.recv() {
            DbEvent::SelectedCharacterLoaded { chr, .. } => chr,
            _ => panic!("expected SelectedCharacterLoaded"),
        };
        let augment = |i: &ItemRow| (i.augment_mineral, i.augment_option1, i.augment_option2);
        let whole = there.then(|| vec![(8723, 14_561, 16_340)]);
        assert_eq!(
            selected.map(|c| c.items.iter().map(augment).collect::<Vec<_>>()),
            whole,
            "selected after {from} -> {to}"
        );
        let listed = test_db.reload();
        assert_eq!(
            listed
                .first()
                .map(|c| c.items.iter().map(augment).collect::<Vec<_>>()),
            whole,
            "listed after {from} -> {to}"
        );
    }
    db.close().await.unwrap();

    test_db.shutdown().await;
}

/// `UpdateItemsOnCharStore = False` (`store_items: false`): the save writes the
/// character and leaves the stored items as they are, whatever the bag in
/// memory holds. The same save with `true` replaces them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_without_items_leaves_the_stored_ones() {
    let test_db = TestDb::boot("storeitems").await;
    let held = |c: &CharData| {
        let mut rows: Vec<_> = c
            .items
            .iter()
            .map(|i| (i.object_id, i.item_id, i.count, i.enchant_level))
            .collect();
        rows.sort_unstable();
        rows
    };
    let loaded = test_db.create_with_items("Keeper", &[(57, 100), (80, 1)]);
    let stored = held(&loaded);
    assert_eq!(stored.len(), 2);

    // In memory the sword is gone, the adena spent down and a potion found.
    let mut changed = loaded.clone();
    changed.items.retain(|i| i.item_id == 57);
    changed.items[0].count = 40;
    let mut potion = changed.items[0].clone();
    potion.object_id = 0x7000_0000;
    potion.item_id = 1060;
    potion.count = 3;
    changed.items.push(potion);

    for (store_items, sp, expected) in [(false, 5, stored), (true, 6, held(&changed))] {
        let mut save = save_from(&changed);
        save.store_items = store_items;
        save.base.sp = sp;
        let after = test_db.store(save);
        assert_eq!(after[0].sp, sp, "the character itself is stored");
        assert_eq!(held(&after[0]), expected, "store_items: {store_items}");
    }

    test_db.shutdown().await;
}

/// `deleteCharByObjId`: a purged character's items go with it, and so do the
/// rows keyed by their object ids (augments, pets), which nothing could reach
/// any more. Another character of the account keeps all of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_purge_takes_the_items_augments_and_pets_along() {
    use entities::entity::{item_variations, items, pets};
    use entities::sea_orm::EntityTrait;
    let test_db = TestDb::boot("purgeitems").await;

    // Each holds a wolf collar with its pet, and an augmented sword.
    let mut owners = Vec::new();
    for name in ["Doomed", "Keeper"] {
        let c = test_db.create_with_items(name, &[(2375, 1), (80, 1)]);
        let object_id = |item_id| {
            c.items
                .iter()
                .find(|i| i.item_id == item_id)
                .unwrap()
                .object_id
        };
        let (collar, sword) = (object_id(2375), object_id(80));
        let mut save = save_from(&c);
        for item in save.items.iter_mut().filter(|i| i.object_id == sword) {
            item.augment_mineral = 8723;
            item.augment_option1 = 14_561;
        }
        save.pets = vec![data::model::rows::PetRow {
            collar_object_id: collar,
            name: None,
            level: 15,
            cur_hp: 50.0,
            cur_mp: 10.0,
            exp: 0,
            sp: 0,
            fed: 100,
            restore: false,
        }];
        test_db.store(save);
        owners.push((c.object_id, collar, sword));
    }
    let (doomed, keeper) = (owners[0], owners[1]);

    // The object ids each table holds: items, item_variations, pets.
    let db = test_db.connect().await;
    let rows = async || {
        let mut held = [
            items::Entity::find()
                .all(&db)
                .await
                .unwrap()
                .into_iter()
                .map(|r| r.object_id)
                .collect::<Vec<_>>(),
            item_variations::Entity::find()
                .all(&db)
                .await
                .unwrap()
                .into_iter()
                .map(|r| r.item_id)
                .collect(),
            pets::Entity::find()
                .all(&db)
                .await
                .unwrap()
                .into_iter()
                .map(|r| r.item_obj_id)
                .collect(),
        ];
        for ids in &mut held {
            ids.sort_unstable();
        }
        held
    };
    let expected = |owners: &[(i32, i32, i32)]| {
        let mut all: Vec<i32> = owners.iter().flat_map(|o| [o.1, o.2]).collect();
        all.sort_unstable();
        [
            all,
            owners.iter().map(|o| o.2).collect(),
            owners.iter().map(|o| o.1).collect(),
        ]
    };
    assert_eq!(rows().await, expected(&[doomed, keeper]));

    test_db.expire_deletion(doomed.0).await;
    let left = test_db.reload();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].object_id, keeper.0);
    assert_eq!(rows().await, expected(&[keeper]));
    db.close().await.unwrap();

    test_db.shutdown().await;
}

/// The login server-select char count (`CountCharacters` → `ReplyCharacters`)
/// must match the char-select list the client sees: a character whose deletion
/// timer has expired is purged and excluded from the count, while one still
/// counting down is kept. Regression for the login screen over-reporting when
/// an expired-deletion row lingered (no GS load had purged it yet).
#[tokio::test]
async fn login_char_count_excludes_expired_deletions() {
    let test_db = TestDb::boot("charcount").await;

    // Three characters on the account.
    for name in ["Alive", "Pending", "Doomed"] {
        test_db.create(new_char(name));
    }
    let chars = test_db.reload();
    let id_of = |n: &str| chars.iter().find(|c| c.name == n).unwrap().object_id;
    let now = commons::util::now_millis();

    // "Pending" is counting down (future); "Doomed" already expired — stamped
    // directly so no `LoadCharacters` purge intervenes before the count.
    test_db.send(DbCommand::MarkDelete {
        client_id: 1,
        account: "acc".into(),
        char_id: id_of("Pending"),
        delete_time: now + 3 * 86_400_000,
    });
    test_db.recv_characters(); // Pending kept — still counting down
    test_db.expire_deletion(id_of("Doomed")).await;

    // The login count: 3 rows → 2 (Doomed purged), 1 pending-deletion timestamp.
    test_db.send(DbCommand::CountCharacters {
        account: "acc".into(),
    });
    match test_db.recv() {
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
    let chars = test_db.reload();
    assert_eq!(chars.len(), 2, "two characters remain");
    assert!(
        !chars.iter().any(|c| c.name == "Doomed"),
        "expired char purged"
    );

    test_db.shutdown().await;
}

/// G9.6: initial shortcuts/macros persist at creation (ITEM entries resolved
/// to the created items' object ids, missing items dropped), the runtime
/// upsert/delete commands round-trip, and macro commands survive the
/// `type,d1,d2[,cmd];` column encoding.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shortcuts_and_macros_persist() {
    use data::model::shortcut::{Macro, MacroCmd, MacroType, ShortcutType};

    let test_db = TestDb::boot("g96").await;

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
    let action = db::NewShortcut {
        slot: 0,
        page: 0,
        kind: ShortcutType::Action,
        id: 2,
        level: 0,
    };
    let item = db::NewShortcut {
        slot: 1,
        kind: ShortcutType::Item,
        id: 2369,
        ..action
    };
    // An item the class didn't get — dropped.
    let missing_item = db::NewShortcut {
        slot: 2,
        id: 999,
        ..item
    };
    let skill = db::NewShortcut {
        slot: 3,
        kind: ShortcutType::Skill,
        id: 1177,
        level: 1,
        ..action
    };
    let macro_shortcut = db::NewShortcut {
        slot: 4,
        kind: ShortcutType::Macro,
        id: 10000,
        ..action
    };
    data.shortcuts = vec![action, item, missing_item, skill, macro_shortcut];
    data.macros = vec![preset.clone()];

    let loaded = test_db.create(data);
    assert_eq!(loaded.items.len(), 1);
    assert_eq!(loaded.shortcuts.len(), 4, "missing-item shortcut dropped");
    let has = |kind, id| {
        loaded
            .shortcuts
            .iter()
            .any(|s| s.kind == kind && s.id == id)
    };
    assert!(
        has(ShortcutType::Item, loaded.items[0].object_id),
        "ITEM shortcut resolved to the created object id"
    );
    assert!(
        loaded
            .shortcuts
            .iter()
            .any(|s| s.kind == ShortcutType::Skill && s.id == 1177 && s.level == 1)
    );
    assert!(has(ShortcutType::Macro, 10000));
    assert_eq!(loaded.macros.len(), 1);
    assert_eq!(
        loaded.macros[0].commands, preset.commands,
        "commands column round-trips"
    );

    // Memory-first flush: the game thread mutates its in-memory copy (overwrite
    // slot 0, delete slot 3, replace the preset macro with a user macro) and
    // sends one `StorePlayer`. The DB thread's `store_player` reconciles every
    // child table in a transaction — in-place updates, deletions, and untouched
    // rows (the item + skill + surviving shortcuts) all in one write.
    let mut save = save_from(&loaded);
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
    let chars = test_db.store(save);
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

    test_db.shutdown().await;
}

/// G10: friendship rows round-trip — the pair insert writes both directions,
/// the reload joins the friend's name/level/class, and the pair delete
/// removes both rows.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn friendships_persist() {
    let test_db = TestDb::boot("g10").await;

    // Two characters on separate accounts.
    let aria = test_db.create(new_char("Aria")).object_id;
    let mut second = new_char("Boro");
    second.account = "acc2".into();
    let boro = test_db.create(second).object_id;

    // Befriend + reload: both sides see each other with joined columns.
    test_db.send(DbCommand::InsertFriendPair { a: aria, b: boro });
    let chars = test_db.reload();
    assert_eq!(chars[0].friends.len(), 1);
    let f = &chars[0].friends[0];
    assert_eq!((f.char_id, f.name.as_str(), f.level), (boro, "Boro", 1));
    let chars = test_db.load("acc2");
    assert_eq!(chars[0].friends.len(), 1);
    assert_eq!(chars[0].friends[0].char_id, aria);

    // Unfriend removes both rows.
    test_db.send(DbCommand::DeleteFriendPair { a: boro, b: aria });
    let chars = test_db.reload();
    assert!(chars[0].friends.is_empty());

    test_db.shutdown().await;
}

/// A bond of mentor and mentee is there at the next start, once, however often
/// it was stored; in (J)'s schema, without a key, it was not stored at all here.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mentees_persist() {
    let test_db = TestDb::boot("mentees").await;
    for _ in 0..2 {
        test_db.send(DbCommand::InsertMentee {
            char_id: 11,
            mentor_id: 12,
        });
    }
    let pairs = |event| match event {
        DbEvent::MenteesLoaded { pairs, .. } => Some(pairs),
        _ => None,
    };
    let test_db = test_db.restart().await;
    assert_eq!(test_db.wait_for(pairs), [(12, 11)]);

    test_db.send(DbCommand::DeleteMentee {
        mentor_id: 12,
        char_id: 11,
    });
    let test_db = test_db.restart().await;
    assert_eq!(test_db.wait_for(pairs), []);
    test_db.shutdown().await;
}

/// G11: quest-state rows persist and reload through the real DB thread —
/// var upserts, the repeatable/non-repeatable delete split, and the
/// orphan-var filter (vars without a `<state>` row don't load).
#[tokio::test]
async fn quest_states_persist() {
    use data::model::quest::{QuestState, state};

    let test_db = TestDb::boot("g11").await;

    let loaded = test_db.create(new_char("Ques"));

    let quest = "Q00623_TheFinestFood";
    // Flush the quest STARTED at cond 2 as one memory-first `StorePlayer`. The DB
    // thread writes one `<state>` row + a `cond` row inside the reconcile
    // transaction; the load path rebuilds the `QuestState`.
    let chars = {
        let mut save = save_from(&loaded);
        let mut qs = QuestState {
            state: state::STARTED,
            ..Default::default()
        };
        qs.vars.insert("cond".into(), "2".into());
        save.quests.insert(quest.into(), qs);
        test_db.store(save)
    };
    let quests = &chars[0].quests;
    assert_eq!(quests.len(), 1);
    let qs = &quests[quest];
    assert_eq!(qs.state, state::STARTED);
    assert_eq!(qs.cond(), 2);

    // A variable of a quest that has no `<state>` row is an orphan: not loaded,
    // while the quest beside it still is.
    {
        use entities::entity::character_quests::{ActiveModel, Entity};
        use entities::sea_orm::{ActiveValue::Set, EntityTrait};
        let db = test_db.connect().await;
        Entity::insert(ActiveModel {
            char_id: Set(loaded.object_id),
            name: Set("Q00999_Orphan".into()),
            var: Set("cond".into()),
            value: Set(Some("5".into())),
        })
        .exec(&db)
        .await
        .unwrap();
        db.close().await.unwrap();
    }
    let chars = test_db.reload();
    assert_eq!(chars[0].quests.keys().collect::<Vec<_>>(), [quest]);
    assert_eq!(chars[0].quests[quest].cond(), 2);

    // Non-repeatable exit (COMPLETED, vars cleared): flushing the quest with an
    // empty var set makes the reconcile drop the old `cond` row and keep only
    // the `<state>` row — Java's `keep_state` delete, now a consequence of the
    // full-state rewrite.
    let chars = {
        let mut save = save_from(&loaded);
        save.quests.insert(
            quest.into(),
            QuestState {
                state: state::COMPLETED,
                ..Default::default()
            },
        );
        test_db.store(save)
    };
    let qs = &chars[0].quests[quest];
    assert_eq!(qs.state, state::COMPLETED);
    assert!(qs.vars.is_empty(), "COMPLETED keeps only <state>");

    // Repeatable exit (quest forgotten): flushing with no quest at all makes the
    // reconcile delete every row for it.
    let chars = test_db.store(save_from(&loaded));
    assert!(chars[0].quests.is_empty());

    test_db.shutdown().await;
}

/// G13.9: skill reuse cooldowns round-trip through `character_skills_save`
/// (Java `storeEffect`/`restoreEffects`, reuse half). A cooldown ending in the
/// future survives the reload; one that already elapsed while offline is
/// filtered out; and a flush with no cooldowns clears the table.
#[tokio::test]
async fn skill_reuse_cooldowns_persist() {
    let test_db = TestDb::boot("g139").await;

    let loaded = test_db.create(new_char("Cooldown"));

    let now = commons::util::now_millis();
    let mut save = save_from(&loaded);
    save.skill_reuses = vec![
        data::model::rows::SkillReuseRow {
            reuse_key: 1177,
            skill_level: 3,
            reuse_delay: 300_000,
            systime_ms: now + 120_000,
        },
        data::model::rows::SkillReuseRow {
            reuse_key: 1178,
            skill_level: 1,
            reuse_delay: 10_000,
            systime_ms: now - 5_000,
        },
    ];
    let chars = test_db.store(save);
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

    // A flush with no live cooldowns clears the table (the reconcile always deletes).
    let chars = test_db.store(save_from(&loaded));
    assert!(chars[0].skill_reuses.is_empty());

    test_db.shutdown().await;
}

/// Item reuse stamps round-trip through `character_item_reuse_save` (Java
/// `storeItemReuseDelay`/`restoreItemReuse`): every row comes back as stored
/// (expiry is judged on restore), and a flush with no stamps clears them.
#[tokio::test]
async fn item_reuse_stamps_persist() {
    let test_db = TestDb::boot("r12f").await;

    let loaded = test_db.create(new_char("Potions"));

    let now = commons::util::now_millis();
    let mut save = save_from(&loaded);
    save.item_reuses = vec![data::model::rows::ItemReuseRow {
        item_id: 10166,
        item_object_id: 7_000_001,
        reuse_delay: 300_000,
        systime_ms: now + 120_000,
    }];
    let chars = test_db.store(save);
    assert_eq!(
        chars[0].item_reuses,
        vec![data::model::rows::ItemReuseRow {
            item_id: 10166,
            item_object_id: 7_000_001,
            reuse_delay: 300_000,
            systime_ms: now + 120_000,
        }]
    );

    let chars = test_db.store(save_from(&loaded));
    assert!(chars[0].item_reuses.is_empty());

    test_db.shutdown().await;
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
    let test_db = TestDb::boot("buffsave").await;

    let loaded = test_db.create(new_char("Buffed"));

    let now = commons::util::now_millis();
    let mut save = save_from(&loaded);
    // Wind Walk with 20 min left, Might with 5 s left, and an already-dead row.
    save.skill_buffs = vec![
        data::model::rows::SkillBuffRow {
            skill_id: 1204,
            skill_level: 2,
            remaining_time_secs: 1200,
            suppressed_secs: 0,
        },
        data::model::rows::SkillBuffRow {
            skill_id: 1068,
            skill_level: 3,
            remaining_time_secs: 5,
            suppressed_secs: 17,
        },
        data::model::rows::SkillBuffRow {
            skill_id: 1040,
            skill_level: 3,
            remaining_time_secs: 0,
            suppressed_secs: 12,
        },
        data::model::rows::SkillBuffRow {
            skill_id: 1085,
            skill_level: 1,
            remaining_time_secs: 0,
            suppressed_secs: 0,
        },
    ];
    // A cooldown shares the table; it must not come back as a buff.
    // Wind Walk's own cooldown still runs: buff and cooldown are one row, and a
    // second row for the skill used to fail the whole save.
    save.skill_reuses = vec![
        data::model::rows::SkillReuseRow {
            reuse_key: 1177,
            skill_level: 3,
            reuse_delay: 300_000,
            systime_ms: now + 120_000,
        },
        data::model::rows::SkillReuseRow {
            reuse_key: 1204,
            skill_level: 2,
            reuse_delay: 90_000,
            systime_ms: now + 60_000,
        },
    ];
    let chars = test_db.store(save);
    let b = &chars[0].skill_buffs;
    assert_eq!(b.len(), 3, "the zero-remaining buff is filtered on load");
    // `buff_index` order is preserved, so the bar comes back as stored.
    assert_eq!(
        (b[0].skill_id, b[0].skill_level, b[0].remaining_time_secs),
        (1204, 2, 1200)
    );
    assert_eq!(
        (b[1].skill_id, b[1].skill_level, b[1].remaining_time_secs),
        (1068, 3, 5)
    );
    let off: Vec<_> = b.iter().map(|b| (b.skill_id, b.suppressed_secs)).collect();
    assert_eq!(
        off,
        [(1204, 0), (1068, 17), (1040, 12)],
        "a cancel's countdown is stored too, even past the buff's end"
    );
    let mut r: Vec<_> = chars[0]
        .skill_reuses
        .iter()
        .map(|r| (r.reuse_key, r.reuse_delay, r.systime_ms))
        .collect();
    r.sort_unstable();
    assert_eq!(
        r,
        [(1177, 300_000, now + 120_000), (1204, 90_000, now + 60_000)],
        "a cooldown loads as one, alone or beside its buff"
    );

    // A flush with no live buffs clears them (the reconcile always deletes).
    let chars = test_db.store(save_from(&loaded));
    assert!(chars[0].skill_buffs.is_empty());

    test_db.shutdown().await;
}

/// G29: a pet row round-trips through the real `pets` table — written by the
/// character flush, keyed by its collar's object id, and reloaded at login.
///
/// This is the gate's "and it persists": the in-memory half is covered by
/// `servitor_tests`, but only this exercises the actual schema, so a column
/// name or bind-order mistake shows up here rather than in production.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pets_persist() {
    let test_db = TestDb::boot("g29pets").await;

    // The Wolf Collar this pet is bound to.
    let loaded = test_db.create_with_items("Beastmaster", &[(2375, 1)]);
    assert!(loaded.pets.is_empty(), "a new character owns no pets");
    let collar_oid = loaded.items[0].object_id;

    // Summon + wound the pet, then flush the character.
    let mut save = save_from(&loaded);
    save.pets = vec![data::model::rows::PetRow {
        collar_object_id: collar_oid,
        name: Some("Wolf".into()),
        level: 5,
        cur_hp: 91.5,
        cur_mp: 20.0,
        exp: 12_345,
        sp: 67,
        fed: 140,
        // Java stores this as the literal string "true"/"false"; the reconnect
        // resummon reads it back to decide whether the pet was out at logout.
        restore: true,
    }];
    // A servitor row rides along: unlike a pet it has no collar, so it is
    // rebuilt from the summoning skill id on the next login.
    save.summons = vec![data::model::rows::SummonRow {
        summon_skill_id: 1111,
        cur_hp: 320,
        cur_mp: 45,
        remaining_secs: 900,
    }];
    // What the servitor and the pet were put away with (`SummonEffectTable`):
    // the servitor's keyed by class index and summoning skill, the pet's by
    // its collar.
    let buff = |skill_id, remaining_time_secs| data::model::rows::SkillBuffRow {
        skill_id,
        skill_level: 1,
        remaining_time_secs,
        suppressed_secs: 0,
    };
    save.summon_effects
        .servitors
        .insert((0, 1111), vec![buff(1144, 480)]);
    save.summon_effects
        .servitors
        .insert((1, 1111), vec![buff(1204, 300)]);
    save.summon_effects
        .pets
        .insert(collar_oid, vec![buff(1068, 600), buff(1040, 200)]);
    test_db.send(DbCommand::StorePlayer {
        save: Box::new(save),
    });
    test_db.send(DbCommand::LoadCharacters {
        client_id: 1,
        account: "acc".into(),
    });
    let reloaded = match test_db.recv() {
        DbEvent::CharactersLoaded { chars, .. } => {
            let c = &chars[0];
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
            let rows = |v: &[data::model::rows::SkillBuffRow]| {
                v.iter()
                    .map(|b| (b.skill_id, b.remaining_time_secs))
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                rows(&c.summon_effects.servitors[&(0, 1111)]),
                vec![(1144, 480)],
                "the servitor's stored buffs came back with their time"
            );
            assert_eq!(
                rows(&c.summon_effects.servitors[&(1, 1111)]),
                vec![(1204, 300)],
                "every class index's, not only the active one's"
            );
            assert_eq!(
                rows(&c.summon_effects.pets[&collar_oid]),
                vec![(1068, 600), (1040, 200)],
                "the pet's, in the order they were stored"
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
    let chars = test_db.store(save);
    assert_eq!(
        chars[0].pets.len(),
        1,
        "re-saving updates in place, no duplicate row"
    );
    assert_eq!(chars[0].pets[0].fed, 30);
    assert_eq!(chars[0].pets[0].level, 6);
    assert!(!chars[0].pets[0].restore, "and it can be cleared again");

    test_db.shutdown().await;
}

/// **An item's appearance survives the relog.** Java keeps it in three
/// `item_variables` rows (`visualId`, `visualAppearanceStoneId`,
/// `visualAppearanceLifetime`); clearing it deletes them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn item_appearance_persists() {
    use data::model::inventory::ItemAppearance;
    let test_db = TestDb::boot("appearance").await;

    let loaded = test_db.create_with_items("Looks", &[(80, 1)]);
    assert_eq!(loaded.items[0].appearance, ItemAppearance::default());

    let look = ItemAppearance {
        visual_id: 2500,
        stone_id: 23494,
        life_time: 1_900_000_000_000,
    };
    let mut save = save_from(&loaded);
    save.items[0].appearance = look;
    let restyled = test_db.store(save);
    assert_eq!(restyled[0].items[0].appearance, look);

    let mut save = save_from(&restyled[0]);
    save.items[0].appearance = ItemAppearance::default();
    let plain = test_db.store(save);
    assert_eq!(plain[0].items[0].appearance, ItemAppearance::default());

    test_db.shutdown().await;
}

/// `CharacterCreate`'s order: a full account is refused as such
/// (`REASON_TOO_MANY_CHARACTERS`) before the name is looked at, so a taken
/// name on a full account reads "too many", as in Java.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_full_account_is_refused_before_the_name_check() {
    let test_db = TestDb::boot("toomany").await;
    let create = |name: &str| {
        test_db.send(DbCommand::CreateCharacter {
            client_id: 1,
            data: new_char(name),
        });
        test_db.wait_for(|event| match event {
            DbEvent::CharacterCreated { result, .. } => Some(result),
            _ => None,
        })
    };
    // `TestDb` allows seven characters an account.
    for name in ["Ana", "Bea", "Cid", "Dot", "Eve", "Fay", "Gus"] {
        assert_eq!(create(name), CreateResult::Ok);
    }
    assert_eq!(create("Ana"), CreateResult::TooMany);
    test_db.shutdown().await;
}

/// After a restart, object ids must resume above every id already stored.
/// The high-water mark comes from `MAX(charId)` / `MAX(object_id)`; on
/// PostgreSQL an `INTEGER`'s `MAX` decoded as `i64` failed, read as "no rows",
/// and ids restarted from the bottom — onto existing characters and items.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ids_resume_above_the_stored_ones_after_a_restart() {
    let test_db = TestDb::boot("nextid").await;
    let char_id = test_db.create_with_items("Hero", &[(57, 100)]).object_id;
    let test_db = test_db.restart().await;
    let start = test_db.first_id;
    assert!(
        start > i64::from(char_id) + 1,
        "ids restart at {start}, but character {char_id} and its item already hold ids"
    );
    test_db.shutdown().await;
}

/// `character_daily_rewards`: `StoreDailyMission` upserts (Java `REPLACE
/// INTO`) and the load reads the rows back. Purging the character (an
/// expired deletion) clears its rows here and in Java's other tables (F15).
#[tokio::test]
async fn daily_missions_persist_and_purge_with_the_character() {
    let test_db = TestDb::boot("dailymissions").await;
    let id = test_db.create(new_char("Missioner")).object_id;

    for (status, last) in [(1, 0_i64), (3, 1234)] {
        test_db.send(DbCommand::StoreDailyMission {
            char_id: id,
            reward_id: 3001,
            status,
            progress: 0,
            last_completed: last,
        });
    }
    test_db.send(DbCommand::StoreCharVar {
        char_id: id,
        var: "DAILY_MISSION_ONE_TIME".into(),
        value: "3001".into(),
    });
    let chars = test_db.reload();
    assert_eq!(chars[0].daily_missions, vec![(3001, 3, 0, 1234)]);

    // Expire the deletion so the next load purges the character.
    test_db.expire_deletion(id).await;
    let chars = test_db.reload();
    assert!(chars.is_empty());
    {
        use entities::entity::{character_daily_rewards, character_skills, character_variables};
        use entities::sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};
        let db = test_db.connect().await;
        let left = character_daily_rewards::Entity::find()
            .filter(character_daily_rewards::Column::CharId.eq(id))
            .count(&db)
            .await
            .unwrap()
            + character_variables::Entity::find()
                .filter(character_variables::Column::CharId.eq(id))
                .count(&db)
                .await
                .unwrap()
            + character_skills::Entity::find()
                .filter(character_skills::Column::CharId.eq(id))
                .count(&db)
                .await
                .unwrap();
        assert_eq!(left, 0, "the purge clears the character's rows");
        db.close().await.unwrap();
    }

    test_db.shutdown().await;
}

/// Instance re-entry penalties: `INSERT IGNORE` keeps the first time, a
/// delete drops one, and the next boot's `InstanceTimesLoaded` restores the
/// rest (Java `restoreInstanceTimes`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn instance_reenter_times_persist() {
    let test_db = TestDb::boot("instancetime").await;
    let char_id = test_db.create(new_char("Penalized")).object_id;
    // Future times: a boot's `cleanTimestamps` deletes every row already due.
    const T: i64 = 4_000_000_000_000;
    for (instance_id, time) in [(253, T + 1_000), (253, T + 2_000), (194, T + 3_000)] {
        test_db.send(DbCommand::InsertInstanceTime {
            char_id,
            instance_id,
            time,
        });
    }
    test_db.send(DbCommand::DeleteInstanceTime {
        char_id,
        instance_id: 194,
    });
    let test_db = test_db.restart().await;
    let rows = test_db.wait_for(|event| match event {
        DbEvent::InstanceTimesLoaded { rows } => Some(rows),
        _ => None,
    });
    assert_eq!(
        rows,
        vec![(char_id, 253, T + 1_000)],
        "the first time kept, 194 gone"
    );
    test_db.shutdown().await;
}

/// **The character's own row and the small tables beside it survive the relog**
/// (Java `storeCharBase`/`UPDATE_CHARACTER` and `Player.restore`), each field
/// from its default to what one save holds:
/// - current CP (`curCp`): the loader used to drop the column, so a flushed
///   value was written and then ignored on the next login;
/// - `expBeforeDeath`, which lets a player die, log out, come back and *then*
///   be resurrected with a share of the exp the death took: the port kept it on
///   the live `Player` only, and the resurrection restored nothing;
/// - recommendations, in `character_reco_bonus` (Java `Player.create` seed →
///   `loadRecommendations` → `storeRecommendations`);
/// - a subclass slot's progress and its dual flag: `storeCharSub` updates every
///   `character_subclasses` row on each store, `restoreSubClassData` reads
///   `vitality_points` and `dual_class` back;
/// - a new name, the rank, the time played, PC cafe points, fame, raid points
///   and My Teleports.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn char_row_roundtrip() {
    let test_db = TestDb::boot("char_row").await;
    let loaded = test_db.create(new_char("Cepe"));
    assert_eq!(
        (loaded.rec_have, loaded.rec_left),
        (0, 20),
        "a new character has 20 recommendations to give"
    );
    // Java stores a fresh character's `curCp` as the status default, 0.
    assert_eq!(loaded.cur_cp, 0.0, "new character starts at 0 CP");
    assert_eq!(
        loaded.lost_exp_on_death, 0,
        "a fresh character has nothing to restore"
    );

    // `addSubClass`'s insert; the save below has the slot moved on.
    test_db.send(DbCommand::StoreSubClass {
        char_id: loaded.object_id,
        class_id: 88,
        class_index: 1,
        level: 85,
        exp: 1,
        sp: 0,
        vitality_points: 140_000,
        dual: true,
    });
    let mut save = save_from(&loaded);
    save.subclasses = vec![data::model::SubClass {
        class_id: 88,
        class_index: 1,
        level: 91,
        exp: 999_999,
        sp: 42,
        vitality_points: 1234,
        dual: true,
    }];
    save.base.rec_have = 7;
    save.base.rec_left = 13;
    // Log out with a partly-drained CP bar.
    save.base.max_cp = 210;
    save.base.cur_cp = 137.5;
    // A Name Change Ticket: `UPDATE_CHARACTER` writes the name.
    save.base.name = "Renamed".into();
    // The Exalted rank, kept as `nobless` 2.
    save.base.noble = true;
    save.base.exalted = true;
    // Dead, the penalty already applied: the column holds the **pre-death**
    // total, which is what Java's `restoreExp` subtracts from.
    save.base.exp = 1_000_000;
    save.base.exp_before_death = 1_240_000;
    save.base.online_time = 7_260;
    save.base.pccafe_points = 4200;
    save.base.fame = 1500;
    save.base.raidboss_points = 137;
    // My Teleports: the slot column and the `character_tpbookmark` rows.
    save.base.bookmark_slot = 6;
    save.bookmarks = vec![data::model::TeleportBookmark {
        id: 2,
        x: 10,
        y: -20,
        z: 30,
        icon: 4,
        tag: "T".into(),
        name: "Home".into(),
    }];
    let bookmarks = save.bookmarks.clone();

    let chars = test_db.store(save);
    let c = &chars[0];
    assert_eq!((c.rec_have, c.rec_left), (7, 13), "recommendations");
    assert_eq!(c.cur_cp, 137.5, "flushed CP survives the reload");
    assert_eq!(c.name, "Renamed");
    assert!(c.noble && c.exalted, "the rank");
    assert_eq!(
        c.lost_exp_on_death, 240_000,
        "the resurrection still has 240k of lost exp to hand back"
    );
    assert_eq!(c.online_time, 7_260, "the time played");
    assert_eq!(c.pccafe_points, 4200, "PC cafe points");
    assert_eq!(c.fame, 1500, "fame");
    assert_eq!(c.raidboss_points, 137, "raid points");
    assert_eq!(c.bookmark_slot, 6, "bookmark slots");
    assert_eq!(c.bookmarks, bookmarks);
    let s = c.subclasses[0];
    assert_eq!(
        (s.class_id, s.level, s.exp, s.sp, s.vitality_points, s.dual),
        (88, 91, 999_999, 42, 1234, true)
    );
    assert_eq!(
        c.level, loaded.level,
        "the subclass leaves the base row alone"
    );

    // The daily reset zeroes rec_left and decays rec_have for the offline row
    // (rec_have 7 <= 20 → 0).
    test_db.send(DbCommand::ResetRecommends);
    let chars = test_db.reload();
    assert_eq!(
        (chars[0].rec_have, chars[0].rec_left),
        (0, 0),
        "daily reset"
    );

    test_db.shutdown().await;
}

/// The next boot's `MailLoaded` and `CommissionItemsLoaded`, in that order.
#[allow(clippy::type_complexity)]
fn boot_mail_and_listings(
    test_db: &TestDb,
) -> (Vec<(i32, Vec<ItemRow>)>, Vec<db::CommissionItemRow>) {
    let mail = test_db.wait_for(|event| match event {
        DbEvent::MailLoaded { attachments, .. } => Some(attachments),
        DbEvent::CommissionItemsLoaded { .. } => panic!("mail loads first"),
        _ => None,
    });
    let listings = test_db.wait_for(|event| match event {
        DbEvent::CommissionItemsLoaded { rows } => Some(rows),
        _ => None,
    });
    (mail, listings)
}

/// R9: an auction house listing and a sent letter's attachment are `items`
/// rows still owned by the seller/sender, at `COMMISSION` and `MAIL`. The
/// character's save must not delete them, its load must not take them into
/// the inventory, and a listing comes back at boot. A whole stack keeps its
/// object id when it moves, so its old `INVENTORY` row is overwritten.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn listings_and_sent_attachments_outlive_the_owners_save() {
    let test_db = TestDb::boot("commission").await;
    let loaded = test_db.create_with_items("Seller", &[(1876, 10), (57, 500)]);
    let char_id = loaded.object_id;
    let row_of = |item_id| {
        let at = loaded.items.iter().position(|r| r.item_id == item_id);
        loaded.items[at.unwrap()].clone()
    };
    let (ore, adena) = (row_of(1876), row_of(57));

    // The ore goes up for sale whole, the adena into a letter.
    let mut listed = ore.clone();
    listed.loc = "COMMISSION".into();
    test_db.send(DbCommand::InsertCommissionItem {
        row: db::CommissionItemRow {
            commission_id: 1,
            owner_id: char_id,
            item: listed,
            price_per_unit: 2000,
            start_millis: 1_765_000_000_000,
            duration_days: 3,
            discount_percent: 30,
        },
    });
    let message_id = 0x7000_0001;
    test_db.send(DbCommand::StoreMail {
        message: db::MailRow {
            message_id,
            sender_id: char_id,
            receiver_id: char_id + 1,
            subject: "s".into(),
            content: "c".into(),
            expiration: i64::MAX / 2,
            req_adena: 0,
            has_attachments: true,
            unread: true,
            deleted_by_sender: false,
            deleted_by_receiver: false,
            send_by_system: 0,
            returned: false,
            item_id: 0,
            enchant_lvl: 0,
            elementals: [0; 6],
        },
    });
    test_db.send(DbCommand::StoreMailItems {
        message_id,
        owner_id: char_id,
        items: vec![adena.clone()],
    });

    // The seller's next save holds neither.
    let mut save = save_from(&loaded);
    save.items.clear();
    let chars = test_db.store(save);
    assert!(chars[0].items.is_empty(), "{:?}", chars[0].items);
    let test_db = test_db.restart().await;
    let (attachments, rows) = boot_mail_and_listings(&test_db);
    let letter = attachments
        .iter()
        .find(|(id, _)| *id == message_id)
        .unwrap();
    assert_eq!(letter.1.len(), 1);
    assert_eq!(
        (letter.1[0].object_id, letter.1[0].count),
        (adena.object_id, 500)
    );
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(
        (
            row.commission_id,
            row.owner_id,
            row.item.object_id,
            row.item.count
        ),
        (1, char_id, ore.object_id, 10)
    );
    assert_eq!(
        (
            row.price_per_unit,
            row.start_millis,
            row.duration_days,
            row.discount_percent
        ),
        (2000, 1_765_000_000_000, 3, 30)
    );

    // Taken down: neither row is left.
    test_db.send(DbCommand::DeleteCommissionItem {
        commission_id: 1,
        object_id: ore.object_id,
    });
    let test_db = test_db.restart().await;
    let (_, rows) = boot_mail_and_listings(&test_db);
    assert!(rows.is_empty());
    // The listing joins the two tables, so each is looked at by itself. The
    // letter's adena stays.
    {
        use entities::entity::{commission_items, items};
        use entities::sea_orm::{EntityTrait, PaginatorTrait};
        let db = test_db.connect().await;
        let listings = commission_items::Entity::find().count(&db).await.unwrap();
        assert_eq!(listings, 0);
        let left = items::Entity::find().all(&db).await.unwrap();
        let left: Vec<i32> = left.iter().map(|i| i.object_id).collect();
        assert_eq!(left, [adena.object_id], "the ore's row went with it");
        db.close().await.unwrap();
    }
    test_db.shutdown().await;
}

/// The account's `account_gsdata` rows come back on every character it lists;
/// a removed one and one wiped for all accounts are gone.
#[tokio::test]
async fn account_variables_load_with_the_characters() {
    let test_db = TestDb::boot("accountvars").await;
    test_db.create(new_char("Trainee"));

    for (var, value) in [
        ("TRAINING_CAMP", "1;0;40;100;-1"),
        ("TRAINING_CAMP_DURATION", "600"),
        ("GONE", "x"),
    ] {
        test_db.send(DbCommand::StoreAccountVar {
            account_name: "acc".into(),
            var: var.into(),
            value: value.into(),
        });
    }
    test_db.send(DbCommand::DeleteAccountVar {
        account_name: "acc".into(),
        var: "GONE".into(),
    });
    let chars = test_db.reload();
    let mut vars = chars[0].account_vars.clone();
    vars.sort();
    assert_eq!(
        vars,
        vec![
            ("TRAINING_CAMP".into(), "1;0;40;100;-1".into()),
            ("TRAINING_CAMP_DURATION".into(), "600".into()),
        ]
    );

    test_db.send(DbCommand::DeleteAccountVarForAll {
        var: "TRAINING_CAMP_DURATION".into(),
    });
    let chars = test_db.reload();
    assert_eq!(
        chars[0].account_vars,
        vec![("TRAINING_CAMP".into(), "1;0;40;100;-1".into())]
    );
    test_db.shutdown().await;
}

/// A bout is written to `olympiad_fights` and read back from either side, the
/// opponent by name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn olympiad_fights_persist() {
    let test_db = TestDb::boot("oly_fights").await;
    let [one, two] = ["Achilles", "Hector"].map(|name| test_db.create(new_char(name)).object_id);
    for (winner, start) in [(1, 1000), (0, 2000)] {
        test_db.send(DbCommand::SaveOlympiadFight {
            char_ids: [one, two],
            classes: [88, 89],
            winner,
            start,
            time: 300,
            classed: false,
        });
    }
    test_db.send(DbCommand::LoadHeroFights {
        char_ids: vec![two],
    });
    let fights = test_db.wait_for(|event| match event {
        DbEvent::HeroFightsLoaded { fights } => Some(fights),
        _ => None,
    });
    assert_eq!(fights.len(), 2);
    assert!(fights.iter().all(|(own, f)| *own == two
        && f.opponent == "Achilles"
        && f.opponent_class == 88
        && f.time == 300));
    assert_eq!(fights[0].1.won, Some(false));
    assert_eq!(fights[1].1.won, None, "a draw");
    test_db.shutdown().await;
}

/// `UndergroundColiseumManager.saveBestTeam`: a better team takes the arena's
/// row over, and the next boot reads it.
#[tokio::test]
async fn the_coliseums_best_teams_persist() {
    let test_db = TestDb::boot("coliseum").await;
    let save = |arena_id, leader: &str, wins| DbCommand::SaveUndergroundColiseum {
        arena_id,
        leader: leader.to_string(),
        wins,
    };

    test_db.send(save(1, "First", 2));
    test_db.send(save(3, "Other", 4));
    test_db.send(save(1, "Second", 5));
    let test_db = test_db.restart().await;
    let mut teams = test_db.wait_for(|event| match event {
        DbEvent::UndergroundColiseumLoaded { best_teams } => Some(best_teams),
        _ => None,
    });
    teams.sort();
    assert_eq!(
        teams,
        [(1, "Second".to_string(), 5), (3, "Other".to_string(), 4)]
    );
    test_db.shutdown().await;
}

/// A save that meets a locked database waits for it, and what was sent after
/// the save waits behind it: nothing is lost and nothing is loaded early.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_waits_for_a_database_that_takes_no_writes() {
    use entities::sea_orm::ConnectionTrait;
    let scratch = migration::testing::migrated_db("saveretry").await;
    let url = scratch.url.clone();
    if !url.contains("sqlite") {
        return; // The lock below is SQLite's.
    }
    // No busy timeout: the lock is reported at once, not after seconds.
    let impatient = if url.contains("busy_timeout=") {
        url.replace("busy_timeout=5000", "busy_timeout=0")
    } else {
        format!(
            "{url}{}busy_timeout=0",
            if url.contains('?') { '&' } else { '?' }
        )
    };
    let test_db = TestDb::boot_at(scratch, impatient);
    let mut save = save_from(&test_db.create(new_char("Hero")));

    let retries = commons::metrics::counter("player_save_retries");
    let before = retries.get();
    let other = test_db.connect().await;
    other.execute_unprepared("BEGIN IMMEDIATE").await.unwrap();
    save.base.fame = 1500;
    test_db.send(DbCommand::StorePlayer {
        save: Box::new(save),
    });
    test_db.send(DbCommand::LoadCharacters {
        client_id: 1,
        account: "acc".into(),
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while retries.get() == before {
        assert!(
            std::time::Instant::now() < deadline,
            "the save never retried"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    other.execute_unprepared("COMMIT").await.unwrap();
    assert_eq!(test_db.recv_characters()[0].fame, 1500);

    other.close().await.unwrap();
    test_db.shutdown().await;
}

/// **An item that changed hands is stored with both players or with neither.**
/// `StorePlayers` writes its characters in one transaction: the item's row goes
/// from one to the other under the same object id, and when one character's
/// rows cannot be written the other's are rolled back as well.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn characters_that_traded_are_stored_together() {
    let test_db = TestDb::boot("traded").await;
    for name in ["Giver", "Taker"] {
        test_db.create_with_items(name, &[(80, 1)]);
    }
    let saves = || {
        let chars = test_db.reload();
        let of = |name: &str| save_from(chars.iter().find(|c| c.name == name).unwrap());
        (of("Giver"), of("Taker"))
    };
    let held = || {
        let (giver, taker) = saves();
        (giver.items.len(), taker.items.len())
    };
    assert_eq!(held(), (1, 1));

    // The taker's half is written first, while the giver's old row is there.
    let (mut giver, mut taker) = saves();
    taker.items.append(&mut giver.items);
    test_db.send(DbCommand::StorePlayers {
        saves: vec![taker, giver],
    });
    assert_eq!(held(), (0, 2), "the item moved");

    // Back again, but the taker's rows name one object id twice and are
    // refused: the giver's, already written, must not stay.
    let (mut giver, mut taker) = saves();
    giver.items.extend(taker.items.pop());
    taker.items.push(taker.items[0].clone());
    test_db.send(DbCommand::StorePlayers {
        saves: vec![giver, taker],
    });
    assert_eq!(held(), (0, 2), "neither half was stored");

    test_db.shutdown().await;
}
