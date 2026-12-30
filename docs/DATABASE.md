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
([RUNNING.md](RUNNING.md#3-start-the-servers)), or by hand, with the `HexID` from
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

