# Database

One database holds both the login and the game schema. **SQLite is the default**
and needs no setup; PostgreSQL is supported as an alternative backend for those
who prefer a database server ([below](#postgresql)). The servers open it through
`commons::db`, which accepts the JDBC-style URL the `.ini` files already carry
(`jdbc:sqlite:salvation.db?journal_mode=WAL&busy_timeout=5000`) and
resolves a **relative SQLite path against the executable's directory** — so the
database belongs beside the binaries, and one URL string is correct for the
login server, the game server, the dashboard and the migration tool alike.

The schema is defined by the migrations in `crates/migration`, written with
SeaORM/sea-query, and nothing else. The baselines were transcribed from the Java
installer's SQL (`dist/db_installer`), which has since been removed: the
migrations are the only source of the schema now.

The tables and how they relate are drawn [at the end of this page](#diagram).

## Applying migrations

The binary is `l2r-migrate` (`cargo build -p migration --release` →
`target/release/l2r-migrate`).

```bash
l2r-migrate status -u jdbc:sqlite:salvation.db   # what is applied
l2r-migrate up     -u jdbc:sqlite:salvation.db   # apply everything pending
l2r-migrate up     -n 1 -u …                             # apply one
l2r-migrate down   -n 1 -u …                             # roll one back
```

`-u` may be omitted when `DATABASE_URL` is set. During development,
`cargo run -p migration -- status -u sqlite://./salvation.db` works the
same way.

Destructive commands refuse to run without `--yes`:

```bash
l2r-migrate fresh   --yes -u …    # drop every table, rebuild from scratch
l2r-migrate refresh --yes -u …    # roll all the way back, then re-apply
l2r-migrate reset   --yes -u …    # roll all the way back
```

## Fresh install

```bash
l2r-migrate up -u jdbc:sqlite:salvation.db
```

That creates all tables and indexes and the starting rows. Some tables belong to
features this server does not have, and stay empty. Add the one row the login server
needs to know about a game server — either through the server's own
registration handshake, which needs `AcceptNewGameServer` on for the first start
([RUNNING.md](RUNNING.md#4-start-the-servers)), or by hand, with the `HexID` from
`dist/game/config/hexid.txt`:

```sql
INSERT INTO gameservers (server_id, hexid, host) VALUES (1, '<hexid>', '127.0.0.1');
```

## Adopting a database that already exists

This is the normal case for an existing deployment, and it is safe:

```bash
l2r-migrate backup -u jdbc:sqlite:salvation.db -o salvation.db.bak-$(date +%Y%m%d)
l2r-migrate status -u jdbc:sqlite:salvation.db   # all "Pending"
l2r-migrate up     -u jdbc:sqlite:salvation.db
```

Every baseline statement is `CREATE TABLE IF NOT EXISTS` / `CREATE INDEX IF NOT
EXISTS`, and the master-account migration checks for its own column before
touching anything. So `up` on a provisioned database creates the
`seaql_migrations` bookkeeping table, records the baselines as applied, and
changes nothing else. `crates/migration/tests/idempotent.rs` checks that a
second `up` is a no-op.

`m20261028_000001_salvation` is the one migration that changes existing tables
on an adopted database. It rebuilds `buffer_schemes` (`skills` becomes
`VARCHAR(512)`) and `character_shortcuts` (`level` becomes `NOT NULL DEFAULT
0`, and a stored `NULL` becomes 0). It also inserts Salvation's grand-boss rows
without overwriting a row already there. `crates/migration/tests/salvation.rs`
covers both on a database that already holds rows.

A database still on the pre-dashboard `accounts` shape (login as a NOT NULL
primary key) is the one case where `up` does rewrite a table: migration
`m20260801_000003_master_accounts` rebuilds `accounts` so `login` may be NULL —
that is what a dashboard master account is. Take the backup first.

## Adding a migration

1. Create `crates/migration/src/m<YYYYMMDD>_<NNNNNN>_<name>.rs` with a
   `Migration` struct implementing `MigrationTrait` (copy the shape of
   `m20260801_000003_master_accounts.rs`).
2. Register it in `Migrator::migrations()` in `crates/migration/src/lib.rs`.
3. Regenerate the entities (below), or write the new one in the same shape, and
   run `cargo nextest run -p migration -p entities`. `entities/tests/schema_parity.rs`
   fails if an entity and the migrated table disagree.
4. Put a new table in `SECTIONS`, and its links in `LINKS`, in
   `crates/migration/tests/diagram.rs`, then redraw the diagram:
   `UPDATE_DIAGRAM=1 cargo nextest run -p migration diagram`.

**SQLite caveat:** before 3.35 there is no `DROP COLUMN`, and there has never
been an `ALTER COLUMN`. Anything beyond adding a column or an index means the
create-copy-drop-rename dance — `m20260801_000003_master_accounts.rs` is the
worked example, including how it stays a no-op on a database that already has
the new shape.

## Regenerating entities

Entities live in `crates/entities/src/entity`, one module per table. They are
generated, not hand-written. For one new table it is easier to write the module
in the shape of its neighbours: `schema_parity.rs` checks it. To regenerate them
all you need the script that fixes the types, which is no longer in the tree;
the first command takes it from history:

```bash
git show 42551abf7^:tools/normalize_entities.py > /tmp/normalize_entities.py

# 1. a throwaway database with the current schema
rm -f /tmp/schema.db
cargo run -p migration -- up -u sqlite:///tmp/schema.db

# 2. generate, then re-type from the declared column types
cargo install sea-orm-cli --version 2.0.0        # once
sea-orm-cli generate entity -u "sqlite:///tmp/schema.db?mode=ro" -o /tmp/gen --with-serde none
python3 /tmp/normalize_entities.py /tmp/schema.db /tmp/gen crates/entities/src/entity
```

Why the second step exists: `sea-orm-cli` infers Rust types from SQLite's
*storage classes*, so it types every integer as `i64`, `TINYINT` as `i8`,
`DECIMAL(20,0)` as `rust_decimal::Decimal`, and the `crests.data` blob as an
ignored `String`. The script re-types each field from the **declared** type
instead, and applies the handful of overrides that the DDL cannot express:

* `characters.curHp/curCp/curMp` and `pets.curHp/curMp` are declared as
  integers but hold doubles (Java writes them that way and SQLite keeps the
  fraction). They become `entities::value::LooseF64`: `i32` would truncate a
  wounded character's HP, and a plain `f64` fails to decode outright, because
  sqlx 0.9 refuses to read a float out of a value SQLite filed as INTEGER —
  which is what happens whenever the HP lands on a whole number.
* Sixteen tables declare no primary key; SeaORM needs one, so the script
  supplies a logical key per table. This changes no schema — entities are
  generated from the migrated database, never the other way round.
* `accounts` keys off SQLite's implicit `rowid`, because its `login` is nullable
  (a NULL login marks a dashboard master account).

## Backup and rollback

**Never back a live database up with `cp`.** With WAL on, committed writes can
still be in `salvation.db-wal`, and a copy of the one file misses them. All
three backups below use SQLite's `VACUUM INTO` and check the result
(`commons::db::backup`):

| Backup | When | Where |
|---|---|---|
| Login server (`BackupDatabase` in `dist/login/config/Database.ini`) | every `BackupIntervalHours` (24), and at every shutdown or restart | `dist/backup/salvation.db.<unix seconds>.bak`, kept `BackupDays` (30) |
| `deploy.sh` | before each migration | `salvation.db.pre-migrate.bak`, one, replaced |
| By hand: `l2r-migrate backup -u jdbc:sqlite:salvation.db -o FILE` | any time, servers running or not; on a deployed host as the services' user ([RUNNING.md](RUNNING.md#deploying)) | `FILE` |

They are all on the database's own disk. Copy `dist/backup/` to another machine
to survive losing the host.

To restore: stop the login server, the game server and the dashboard, delete
`salvation.db-wal` and `salvation.db-shm`, put the backup in place of
`salvation.db`, and start them again. On a deployed host the file must belong to
the services' user: `sudo chown l2 salvation.db`.

To go back a
step, `l2r-migrate down -n 1`; to go back to a known-good file, stop the
services and restore the copy. Note that rolling back
`m20260801_000003_master_accounts` **drops every master account** — they have no
`login`, and the pre-dashboard schema has nowhere to put them.

**Servers from before the salted password hashes** (2026-12-30) cannot check
them. An account that has logged in since, or was made since, is locked out
there until its password is set again or the backup from before is restored.

## PostgreSQL

An alternative to the default SQLite file, for anyone who would rather run the
game on a database server — to use existing PostgreSQL infrastructure, its
backup and replication tooling, or its admin tools. Everything works the same on
either backend, and both are tested in CI.

One thing only PostgreSQL allows: SQLite is one file on one disk, so with it the
login server, game server and dashboard share a machine. Pointed at one
PostgreSQL server, they can run on separate machines on a private network
(`docs/MONITORING.md` §9 item 5; the deploy scripts take a host per service).

```ini
# login + game Database.ini and Dashboard.ini — the same value in all three
URL = jdbc:postgresql://10.0.0.9:5432/l2?user=l2
```

`postgres://` and `postgresql://` URLs work too. The **password** does not go in
the URL — every `.ini` is committed. Set `L2_DATABASE_PASSWORD` in the
environment instead (`commons::db::PASSWORD_ENV`); a password in the URL still
wins if one is there. The deploy scripts install it from `DATABASE_PASSWORD` in
`deploy.env` into a chmod-600 file each service's unit loads. Logs and error
messages show the URL with any password masked.

Create the database (empty) and apply the migrations as for SQLite:

```bash
createdb -U postgres -O l2 l2
L2_DATABASE_PASSWORD=… l2r-migrate up -u 'jdbc:postgresql://10.0.0.9:5432/l2?user=l2'
```

### How the schema is translated

The baselines keep the Java installer's MySQL-flavoured column types. On SQLite
they pass through verbatim; on PostgreSQL `crates/migration/src/dialect.rs` maps
each to the type its entity reads (`INTEGER` for `i32`, `BIGINT` for `i64`,
`TEXT` for a timestamp the entity reads as a `String`, `VARCHAR` for `CHAR` —
which PostgreSQL would pad with spaces — and so on), because PostgreSQL's driver
will not decode across types the way SQLite does.

What else differs, and why it is safe:

- **`accounts.rowid`** is SQLite's implicit row id; on PostgreSQL it is a real
  `SERIAL` column.
- **The repair migrations** (`master_accounts`, `grandboss_real_hp`) rebuild
  SQLite tables that predate them. A PostgreSQL database is built in the final
  shape by the baselines, so on PostgreSQL they only add the master-email index
  (as `lower(email)`, PostgreSQL having no `COLLATE NOCASE`).
- **Case-insensitive matches** (emails, character names) are spelled
  `lower(x) = lower(?)` in code, which both backends read alike for ASCII.
- **No prepared-statement cache** on PostgreSQL: sqlx keys it by SQL text, and
  the game binds integer literals of either width for one column (a character's
  `deletetime` is set from an `i64` and cleared with `0`). A cached statement
  reused with the other width fails the write — silently, where the caller only
  logs. Uncached, each statement is prepared with the types actually bound.

### Testing against PostgreSQL

Every test that needs a database gets it from `commons::db::testing::TestDb`:
an SQLite temp file by default, or a scratch database (created, then dropped) on
the server `L2R_TEST_DATABASE_URL` names. The whole suite runs on either:

```bash
docker run -d --name l2r-pg -e POSTGRES_USER=l2 -e POSTGRES_PASSWORD=l2 -p 55432:5432 postgres:17-alpine
L2R_TEST_DATABASE_URL=postgres://l2:l2@localhost:55432/l2 cargo nextest run --workspace
```

CI does both runs.

### Moving an existing SQLite database

There is no tool for it yet. The schema is the same table by table, so a copy is
`l2r-migrate up` on the empty PostgreSQL database, then the rows of each table
(e.g. `pgloader` with `data only`, or a CSV export per table) — but test it on a
copy first: SQLite will have stored any value in any column, and PostgreSQL will
refuse the ones that do not fit the column's type.

## Diagram

The tables and columns below come from the migrations; the sections and links
from the lists in `crates/migration/tests/diagram.rs`. After a schema change, run
`UPDATE_DIAGRAM=1 cargo nextest run -p migration diagram`.

**The database declares no foreign keys.** The links are the ones the server
keeps itself, so nothing stops a row from pointing at a missing one; the game
server deletes most such rows at start (`clean_up_database` in
`crates/db/src/boot.rs`). `PK` and `UK` are real keys; `FK` marks a column that
holds another table's key. A dotted line is a link that may be unset (0, -1 or
empty). A box without columns is drawn in full in another section.

<!-- diagram: generated by crates/migration/tests/diagram.rs, do not edit -->

### Accounts and servers

A row of `accounts` with no `login` is a dashboard master account; its game accounts carry the same `email`. `punishments.key` is a character, an account, an address or a hardware id, depending on `affect`.

```mermaid
erDiagram
    accounts ||--o{ account_data : "account_name"
    accounts ||--o{ account_gsdata : "account_name"
    accounts ||--o| account_premium : "account_name"
    accounts ||--o{ accounts_ipauth : "login"
    gameservers |o..o{ accounts : "lastServer"
    accounts {
        varchar login UK
        varchar password
        varchar email
        tinyint is_verified
        timestamp created_time
        bigint lastactive
        tinyint accessLevel
        char lastIP
        tinyint lastServer FK
        char pcIp
        char hop1
        char hop2
        char hop3
        char hop4
    }
    account_data {
        varchar account_name PK, FK
        varchar var PK
        varchar value
    }
    account_gsdata {
        varchar account_name PK, FK
        varchar var PK
        text value
    }
    account_premium {
        varchar account_name PK, FK
        decimal enddate
    }
    accounts_ipauth {
        varchar login FK
        char ip
        varchar type
    }
    gameservers {
        int server_id PK
        varchar hexid
        varchar host
    }
    ip_bans {
        varchar ip PK
        bigint expires_at
        varchar reason
        varchar banned_by
        bigint created_at
    }
    punishments {
        integer id PK
        varchar key
        varchar affect
        varchar type
        bigint expiration
        text reason
        varchar punishedBy
    }
```

### Characters

```mermaid
erDiagram
    accounts ||--o{ characters : "account_name"
    clan_data |o..o{ characters : "clanid"
    characters |o..o{ characters : "sponsor"
    characters |o..o{ characters : "apprentice"
    characters ||--o{ character_subclasses : "charId"
    characters ||--o{ character_skills : "charId"
    characters ||--o{ character_skills_save : "charId"
    characters ||--o{ character_hennas : "charId"
    characters ||--o{ character_shortcuts : "charId"
    characters ||--o{ character_macroses : "charId"
    characters ||--o{ character_quests : "charId"
    characters ||--o{ character_variables : "charId"
    characters ||--o| character_reco_bonus : "charId"
    characters {
        varchar account_name FK
        int charId PK
        varchar char_name
        tinyint level
        mediumint maxHp
        mediumint curHp
        mediumint maxCp
        mediumint curCp
        mediumint maxMp
        mediumint curMp
        tinyint face
        tinyint hairStyle
        tinyint hairColor
        tinyint sex
        mediumint heading
        mediumint x
        mediumint y
        mediumint z
        bigint exp
        bigint expBeforeDeath
        bigint sp
        int reputation
        mediumint fame
        mediumint raidbossPoints
        smallint pvpkills
        smallint pkkills
        int clanid FK
        tinyint race
        tinyint classid
        tinyint base_class
        smallint transform_id
        bigint deletetime
        tinyint cancraft
        varchar title
        mediumint title_color
        mediumint accesslevel
        tinyint online
        int onlinetime
        tinyint char_slot
        bigint lastAccess
        int clan_privs
        tinyint wantspeace
        tinyint power_grade
        tinyint nobless
        smallint subpledge
        tinyint lvl_joined_academy
        int apprentice FK
        int sponsor FK
        bigint clan_join_expiry_time
        bigint clan_create_expiry_time
        smallint bookmarkslot
        mediumint vitality_points
        date createDate
        varchar language
        tinyint faction
        int pccafe_points
    }
    character_subclasses {
        int charId PK, FK
        int class_id PK
        bigint exp
        bigint sp
        int level
        mediumint vitality_points
        int class_index
        boolean dual_class
    }
    character_skills {
        int charId PK, FK
        int skill_id PK
        int skill_level
        int skill_sub_level
        int class_index PK
    }
    character_skills_save {
        int charId PK, FK
        int skill_id PK
        int skill_level PK
        int skill_sub_level
        int remaining_time
        int reuse_delay
        bigint systime
        int restore_type
        int class_index PK
        int buff_index
        integer suppressed_time
    }
    character_hennas {
        int charId PK, FK
        int symbol_id
        int slot PK
        int class_index PK
    }
    character_shortcuts {
        int charId PK, FK
        decimal slot PK
        decimal page PK
        decimal type
        decimal shortcut_id
        mediumint level
        int sub_level
        int class_index PK
    }
    character_macroses {
        int charId PK, FK
        int id PK
        int icon
        varchar name
        varchar descr
        varchar acronym
        varchar commands
    }
    character_quests {
        int charId PK, FK
        varchar name PK
        varchar var PK
        varchar value
    }
    character_variables {
        int charId FK
        varchar var
        text val
    }
    character_reco_bonus {
        int charId FK, UK
        tinyint rec_have
        tinyint rec_left
        bigint time_left
    }
```

### Characters: recipes, timers, rewards and bookmarks

Not used by the server: `character_recipeshoplist`, `character_transmogs`.

```mermaid
erDiagram
    characters ||--o{ character_recipebook : "charId"
    characters ||--o{ character_recipeshoplist : "charId"
    characters ||--o{ character_instance_time : "charId"
    characters ||--o{ character_item_reuse_save : "charId"
    items ||--o{ character_item_reuse_save : "itemObjId"
    characters ||--o{ character_daily_rewards : "charId"
    characters ||--o{ character_premium_items : "charId"
    characters ||--o{ character_tpbookmark : "charId"
    characters ||--o{ character_transmogs : "owner"
    characters ||--o{ buffer_schemes : "object_id"
    characters ||--o{ bbs_favorites : "playerId"
    characters ||--o{ bot_reported_char_data : "botId"
    characters ||--o{ bot_reported_char_data : "reporterId"
    character_recipebook {
        int charId PK, FK
        decimal id PK
        tinyint classIndex PK
        int type
    }
    character_recipeshoplist {
        int charId PK, FK
        int recipeId PK
        bigint price
        tinyint index
    }
    character_instance_time {
        int charId PK, FK
        int instanceId PK
        bigint time
    }
    character_item_reuse_save {
        int charId PK, FK
        int itemId PK
        int itemObjId PK, FK
        int reuseDelay
        bigint systime
    }
    character_daily_rewards {
        int charId PK, FK
        int rewardId PK
        tinyint status
        int progress
        bigint lastCompleted
    }
    character_premium_items {
        int charId FK
        int itemNum
        int itemId
        bigint itemCount
        varchar itemSender
    }
    character_tpbookmark {
        int charId PK, FK
        int Id PK
        int x
        int y
        int z
        int icon
        varchar tag
        varchar name
    }
    character_transmogs {
        varchar owner PK, FK
        int itemId PK
    }
    buffer_schemes {
        int object_id PK, FK
        varchar scheme_name PK
        varchar skills
    }
    bbs_favorites {
        integer favId PK
        int playerId FK
        varchar favTitle
        varchar favBypass
        timestamp favAddDate
    }
    bot_reported_char_data {
        int botId PK, FK
        int reporterId PK, FK
        bigint reportDate
    }
```

### Friends, mail and party

`petition_feedback` and `party_matching_history` hold names, not ids.

Not used by the server: `mods_wedding`.

```mermaid
erDiagram
    characters ||--o{ character_contacts : "charId"
    characters ||--o{ character_contacts : "contactId"
    characters ||--o{ character_friends : "charId"
    characters ||--o{ character_friends : "friendId"
    characters ||--o{ character_mentees : "charId"
    characters ||--o{ character_mentees : "mentorId"
    characters ||--o{ mods_wedding : "player1Id"
    characters ||--o{ mods_wedding : "player2Id"
    characters |o..o{ messages : "senderId"
    characters ||--o{ messages : "receiverId"
    characters ||--o{ custom_mail : "receiver"
    character_contacts {
        int charId PK, FK
        int contactId PK, FK
    }
    character_friends {
        int charId PK, FK
        int friendId PK, FK
        int relation
        varchar memo
    }
    character_mentees {
        int charId FK
        int mentorId FK
    }
    mods_wedding {
        integer id PK
        int player1Id FK
        int player2Id FK
        varchar married
        decimal affianceDate
        decimal weddingDate
    }
    messages {
        int messageId PK
        int senderId FK
        int receiverId FK
        tinytext subject
        text content
        bigint expiration
        bigint reqAdena
        varchar hasAttachments
        varchar isUnread
        varchar isDeletedBySender
        varchar isDeletedByReceiver
        varchar isLocked
        tinyint sendBySystem
        varchar isReturned
        int itemId
        int enchantLvl
        varchar elementals
    }
    custom_mail {
        timestamp date
        int receiver FK
        tinytext subject
        text message
        text items
    }
    party_matching_history {
        integer id PK
        varchar title
        varchar leader
    }
    petition_feedback {
        varchar charName
        varchar gmName
        tinyint rate
        text message
        bigint date
    }
```

### Items, pets and servitors

`items.owner_id` is a character or, in a clan warehouse, a clan; -1 holds items in mail and auctions. With `loc` = `MAIL`, `loc_data` is the message.

```mermaid
erDiagram
    characters |o..o{ items : "owner_id"
    clan_data |o..o{ items : "owner_id"
    messages |o..o{ items : "loc_data"
    items ||--o{ item_elementals : "itemId"
    items ||--o{ item_special_abilities : "objectId"
    items ||--o{ item_variables : "id"
    items ||--o| item_variations : "itemId"
    characters ||--o{ cursed_weapons : "charId"
    items ||--o| pets : "item_obj_id"
    characters ||--o{ pets : "ownerId"
    pets ||--o{ character_pet_skills_save : "petObjItemId"
    characters ||--o{ character_summons : "ownerId"
    characters ||--o{ character_summon_skills_save : "ownerId"
    items {
        int owner_id FK
        int object_id PK
        int item_id
        bigint count
        int enchant_level
        varchar loc
        int loc_data FK
        int time_of_use
        int custom_type1
        int custom_type2
        decimal mana_left
        decimal time
    }
    item_elementals {
        int itemId PK, FK
        tinyint elemType PK
        int elemValue
    }
    item_special_abilities {
        int objectId PK, FK
        tinyint type
        int optionId PK
        tinyint position
    }
    item_variables {
        int id FK
        varchar var
        text val
    }
    item_variations {
        int itemId PK, FK
        int mineralId
        int option1
        int option2
    }
    itemsonground {
        int object_id PK
        int item_id
        bigint count
        int enchant_level
        int x
        int y
        int z
        bigint drop_time
        int equipable
    }
    cursed_weapons {
        int itemId PK
        int charId FK
        int playerReputation
        int playerPkKills
        int nbKills
        bigint endTime
    }
    pets {
        int item_obj_id PK, FK
        varchar name
        smallint level
        int curHp
        int curMp
        bigint exp
        bigint sp
        int fed
        int ownerId FK
        varchar restore
    }
    character_pet_skills_save {
        int petObjItemId PK, FK
        int skill_id PK
        int skill_level PK
        int skill_sub_level
        int remaining_time
        int buff_index
    }
    character_summons {
        int ownerId PK, FK
        int summonId PK
        int summonSkillId PK
        int curHp
        int curMp
        int time
    }
    character_summon_skills_save {
        int ownerId PK, FK
        int ownerClassIndex PK
        int summonSkillId PK
        int skill_id PK
        int skill_level PK
        int skill_sub_level
        int remaining_time
        int buff_index
    }
```

### Trade and auctions

Not used by the server: `character_offline_play`, `character_offline_play_group`.

```mermaid
erDiagram
    characters ||--o| character_offline_trade : "charId"
    character_offline_trade ||--o{ character_offline_trade_items : "charId"
    characters ||--o{ character_offline_play : "charId"
    characters ||--o{ character_offline_play_group : "charId"
    characters ||--o{ character_offline_play_group : "leaderId"
    items ||--o{ commission_items : "item_object_id"
    item_auction ||--o{ item_auction_bid : "auctionId"
    characters ||--o{ item_auction_bid : "playerObjId"
    characters ||--o{ merchant_lease : "player_id"
    character_offline_trade {
        int charId PK, FK
        bigint time
        tinyint type
        varchar title
    }
    character_offline_trade_items {
        int charId FK
        int item
        bigint count
        bigint price
    }
    character_offline_play {
        int charId FK
        tinyint type
        int id
    }
    character_offline_play_group {
        int leaderId FK
        int charId FK
        tinyint type
    }
    commission_items {
        integer commission_id PK
        int item_object_id FK
        bigint price_per_unit
        timestamp start_time
        tinyint duration_in_days
        tinyint discount_in_percentage
    }
    item_auction {
        int auctionId PK
        int instanceId
        int auctionItemId
        bigint startingTime
        bigint endingTime
        tinyint auctionStateId
    }
    item_auction_bid {
        int auctionId PK, FK
        int playerObjId PK, FK
        bigint playerBid
    }
    buylists {
        int buylist_id PK
        int item_id PK
        bigint count
        bigint next_restock_time
    }
    merchant_lease {
        int merchant_id PK
        int player_id PK, FK
        int bid
        int type PK
        varchar player_name
    }
```

### Clans

An alliance has no table: `ally_id` is the id of the clan that leads it.

```mermaid
erDiagram
    characters ||--o{ clan_data : "leader_id"
    characters |o..o{ clan_data : "new_leader_id"
    clan_data |o..o{ clan_data : "ally_id"
    castle |o..o{ clan_data : "hasCastle"
    crests |o..o{ clan_data : "crest_id"
    crests |o..o{ clan_data : "crest_large_id"
    crests |o..o{ clan_data : "ally_crest_id"
    auction_bid |o..o{ clan_data : "auction_bid_at"
    clan_data ||--o| clan_notices : "clan_id"
    clan_data ||--o{ clan_privs : "clan_id"
    clan_data ||--o{ clan_skills : "clan_id"
    clan_data ||--o{ clan_subpledges : "clan_id"
    characters |o..o{ clan_subpledges : "leader_id"
    clan_data ||--o{ clan_variables : "clanId"
    clan_data ||--o{ clan_wars : "clan1"
    clan_data ||--o{ clan_wars : "clan2"
    clan_data ||--o{ pledge_recruit : "clan_id"
    clan_data ||--o{ pledge_applicant : "clanId"
    characters ||--o{ pledge_applicant : "charId"
    characters ||--o{ pledge_waiting_list : "char_id"
    clan_data ||--o| airships : "owner_id"
    clan_data {
        int clan_id PK
        varchar clan_name
        int clan_level
        int reputation_score
        int hasCastle FK
        smallint blood_alliance_count
        smallint blood_oath_count
        int ally_id FK
        varchar ally_name
        int leader_id FK
        int crest_id FK
        int crest_large_id FK
        int ally_crest_id FK
        int auction_bid_at FK
        bigint ally_penalty_expiry_time
        tinyint ally_penalty_type
        bigint char_penalty_expiry_time
        bigint dissolving_expiry_time
        int new_leader_id FK
    }
    clan_notices {
        int clan_id PK, FK
        varchar enabled
        text notice
    }
    clan_privs {
        int clan_id PK, FK
        int rank PK
        int party PK
        int privs
    }
    clan_skills {
        int clan_id PK, FK
        int skill_id PK
        int skill_level
        varchar skill_name
        int sub_pledge_id PK
    }
    clan_subpledges {
        int clan_id PK, FK
        int sub_pledge_id PK
        varchar name
        int leader_id FK
    }
    clan_variables {
        int clanId FK
        varchar var
        text val
    }
    clan_wars {
        varchar clan1 PK, FK
        varchar clan2 PK, FK
        int clan1Kill
        int clan2Kill
        varchar winnerClan
        bigint startTime
        bigint endTime
        tinyint state
    }
    crests {
        int crest_id PK
        varbinary data
        tinyint type
    }
    pledge_recruit {
        int clan_id FK
        tinyint karma
        varchar information
        varchar detailed_information
        tinyint application_type
        tinyint recruit_type
    }
    pledge_applicant {
        int charId PK, FK
        int clanId PK, FK
        tinyint karma
        varchar message
    }
    pledge_waiting_list {
        int char_id FK
        tinyint karma
    }
    airships {
        int owner_id PK, FK
        decimal fuel
    }
```

### Castles

Not used by the server: `castle_doorupgrade`, `castle_trapupgrade`.

```mermaid
erDiagram
    castle ||--o{ castle_functions : "castle_id"
    castle ||--o{ castle_doorupgrade : "castleId"
    castle ||--o{ castle_trapupgrade : "castleId"
    castle ||--o{ castle_siege_guards : "castleId"
    castle ||--o{ castle_manor_procure : "castle_id"
    castle ||--o{ castle_manor_production : "castle_id"
    castle ||--o{ siege_clans : "castle_id"
    clan_data ||--o{ siege_clans : "clan_id"
    castle {
        int id PK
        varchar name
        varchar side
        bigint treasury
        bigint siegeDate
        varchar regTimeOver
        bigint regTimeEnd
        varchar showNpcCrest
        smallint ticketBuyCount
    }
    castle_functions {
        int castle_id PK, FK
        int type PK
        int lvl
        int lease
        decimal rate
        bigint endTime
    }
    castle_doorupgrade {
        int doorId PK
        tinyint ratio
        tinyint castleId FK
    }
    castle_trapupgrade {
        tinyint castleId PK, FK
        tinyint towerIndex PK
        tinyint level
    }
    castle_siege_guards {
        tinyint castleId FK
        integer id PK
        smallint npcId
        mediumint x
        mediumint y
        mediumint z
        mediumint heading
        mediumint respawnDelay
        tinyint isHired
    }
    castle_manor_procure {
        tinyint castle_id PK, FK
        int crop_id PK
        int amount
        int start_amount
        int price
        tinyint reward_type
        tinyint next_period PK
    }
    castle_manor_production {
        tinyint castle_id PK, FK
        int seed_id PK
        int amount
        int start_amount
        int price
        tinyint next_period PK
    }
    siege_clans {
        int castle_id PK, FK
        int clan_id PK, FK
        int type
        int castle_owner
    }
```

### Fortresses and clan halls

Not used by the server: `auction_bid`.

```mermaid
erDiagram
    clan_data |o..o{ fort : "owner"
    castle |o..o{ fort : "castleId"
    fort ||--o{ fort_functions : "fort_id"
    fort ||--o{ fort_doorupgrade : "fortId"
    fort ||--o{ fort_siege_guards : "fortId"
    fort ||--o{ fort_spawnlist : "fortId"
    castle |o..o{ fort_spawnlist : "castleId"
    fort ||--o{ fortsiege_clans : "fort_id"
    clan_data ||--o{ fortsiege_clans : "clan_id"
    clan_data |o..o{ clanhall : "ownerId"
    clanhall ||--o{ clanhall_auctions_bidders : "clanHallId"
    clan_data ||--o{ clanhall_auctions_bidders : "clanId"
    clanhall ||--o{ residence_functions : "residenceId"
    clan_data ||--o{ auction_bid : "bidderId"
    fort {
        int id PK
        varchar name
        bigint siegeDate
        bigint lastOwnedTime
        int owner FK
        int fortType
        int state
        int castleId FK
        int supplyLvL
    }
    fort_functions {
        int fort_id PK, FK
        int type PK
        int lvl
        int lease
        decimal rate
        bigint endTime
    }
    fort_doorupgrade {
        int doorId PK
        int fortId FK
        int hp
        int pDef
        int mDef
    }
    fort_siege_guards {
        tinyint fortId FK
        integer id PK
        smallint npcId
        mediumint x
        mediumint y
        mediumint z
        mediumint heading
        mediumint respawnDelay
        tinyint isHired
    }
    fort_spawnlist {
        tinyint fortId FK
        integer id PK
        smallint npcId
        mediumint x
        mediumint y
        mediumint z
        mediumint heading
        tinyint spawnType
        tinyint castleId FK
    }
    fortsiege_clans {
        int fort_id PK, FK
        int clan_id PK, FK
    }
    clanhall {
        int id PK
        int ownerId FK
        bigint paidUntil
    }
    clanhall_auctions_bidders {
        int clanHallId PK, FK
        int clanId PK, FK
        bigint bid
        bigint bidTime
    }
    residence_functions {
        int id PK
        int level PK
        bigint expiration
        int residenceId PK, FK
    }
    auction_bid {
        int id
        int auctionId PK
        int bidderId PK, FK
        varchar bidderName
        varchar clan_name
        bigint maxBid
        bigint time_bid
    }
```

### Olympiad, heroes and games

```mermaid
erDiagram
    characters ||--o| olympiad_nobles : "charId"
    characters ||--o| olympiad_nobles_eom : "charId"
    characters ||--o{ olympiad_fights : "charOneId"
    characters ||--o{ olympiad_fights : "charTwoId"
    characters ||--o| heroes : "charId"
    characters ||--o{ heroes_diary : "charId"
    olympiad_data {
        tinyint id PK
        mediumint current_cycle
        mediumint period
        bigint olympiad_end
        bigint validation_end
        bigint next_weekly_change
    }
    olympiad_nobles {
        int charId PK, FK
        tinyint class_id
        int olympiad_points
        smallint competitions_done
        smallint competitions_won
        smallint competitions_lost
        smallint competitions_drawn
        tinyint competitions_done_week
    }
    olympiad_nobles_eom {
        int charId PK, FK
        tinyint class_id
        int olympiad_points
        smallint competitions_done
        smallint competitions_won
        smallint competitions_lost
        smallint competitions_drawn
    }
    olympiad_fights {
        int charOneId FK
        int charTwoId FK
        tinyint charOneClass
        tinyint charTwoClass
        tinyint winner
        bigint start
        bigint time
        tinyint classed
    }
    heroes {
        int charId PK, FK
        decimal class_id
        decimal count
        decimal played
        varchar claimed
        varchar message
    }
    heroes_diary {
        int charId FK
        bigint time
        tinyint action
        int param
    }
    underground_coliseum {
        int arenaId PK
        varchar leader
        int wins
    }
    mdt_bets {
        int lane_id PK
        bigint bet
    }
    mdt_history {
        mediumint race_id PK
        int first
        int second
        double odd_rate
    }
```

### World and forum

`forums.forum_owner_id` is a clan when `forum_parent` is 2 and a character when it is 3.

Not used by the server: `event_schedulers`, `forums`, `topic`, `posts`.

```mermaid
erDiagram
    clan_data |o..o{ forums : "forum_owner_id"
    characters |o..o{ forums : "forum_owner_id"
    forums ||--o{ topic : "topic_forum_id"
    forums ||--o{ posts : "post_forum_id"
    topic ||--o{ posts : "post_topic_id"
    announcements {
        integer id PK
        int type
        bigint initial
        bigint delay
        int repeat
        text author
        text content
    }
    event_schedulers {
        integer id PK
        varchar eventName
        varchar schedulerName
        timestamp lastRun
    }
    global_variables {
        varchar var PK
        varchar value
    }
    grandboss_data {
        smallint boss_id PK
        mediumint loc_x
        mediumint loc_y
        mediumint loc_z
        mediumint heading
        bigint respawn_time
        double currentHP
        double currentMP
        tinyint status
    }
    npc_respawns {
        int id PK
        int x
        int y
        int z
        int heading
        bigint respawnTime
        double currentHp
        double currentMp
    }
    forums {
        int forum_id PK
        varchar forum_name
        int forum_parent
        int forum_post
        int forum_type
        int forum_perm
        int forum_owner_id FK
    }
    topic {
        int topic_id
        int topic_forum_id FK
        varchar topic_name
        bigint topic_date
        varchar topic_ownername
        int topic_ownerid
        int topic_type
        int topic_reply
    }
    posts {
        int post_id
        varchar post_owner_name
        int post_ownerid
        bigint post_date
        int post_topic_id FK
        int post_forum_id FK
        text post_txt
    }
```

<!-- end of diagram -->
