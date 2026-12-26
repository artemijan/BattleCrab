# Running the server

The whole stack is four processes over one database:

```
        L2 client ──▶ loginserver :2106 ──┐
                                          │  registers over :9014
        L2 client ──▶ gameserver  :7777 ──┘
                            │
                            ▼
                      salvation.db  ◀── dashboard_api :8080 ◀── SPA :3000
```

**You need** a Rust toolchain (edition 2024), and [Bun](https://bun.sh) if you
want the dashboard.

## 1. Build

```sh
cargo build --release
cd web/dashboard && bun install && cd ../..   # only for the dashboard
```

Use `--release` for anything you play on. A debug server is much slower.

## 2. Create the database

```sh
export DB="jdbc:sqlite:$PWD/salvation.db?journal_mode=WAL&busy_timeout=5000"
./target/release/l2r-migrate up -u "$DB"
```

It is safe to run on a database that already exists; see
[DATABASE.md](DATABASE.md).

> **Use an absolute path, as above.** A relative SQLite path is resolved against
> the folder of the *executable*, not the one you are in. From a checkout the
> server would look for `target/release/salvation.db` and create an empty one.
> You then see "no such table", or a login that accepts nobody.

## 3. Start the servers

Each in its own terminal, with `DB` set as above:

```sh
# login server: run it from the repository root
DIST_LOGIN_CONFIG_DATABASE_URL="$DB" ./target/release/loginserver

# game server
CONFIG_DATABASE_URL="$DB" ./target/release/gameserver
```

The game server finds the datapack at `dist/game`. To keep it elsewhere, set
`DATAPACK_ROOT=/srv/l2/dist/game`.

If the game server logs `LoginServer not available, trying to reconnect...`,
check `LoginHost` and `LoginPort` in `dist/game/config/Server.ini`.

## 4. Start the dashboard (optional)

```sh
# the API
export DASHBOARD_SESSION_SECRET=$(openssl rand -hex 32)
DIST_GAME_CONFIG_DASHBOARD_URL="$DB" ./target/release/dashboard_api

# the website, with hot reload
cd web/dashboard && bun run dev
```

Open <http://localhost:3000>. It passes `/api/*` on to the API on 8080.

- A release build will not start without `DASHBOARD_SESSION_SECRET`. A debug
  build uses a fixed key and warns.
- A release build contains the website, so run `bun run build` in
  `web/dashboard` before `cargo build --release` if you want it on 8080.
- Without `DASHBOARD_SMTP_*` set, email links are written to the log.

More in [DASHBOARD.md](DASHBOARD.md) and the
[API's README](../crates/dashboard_api/README.md).

## Accounts

Players register on the dashboard. For a local test server you can set
`AutoCreateAccounts = True` in `dist/login/config/Server.ini`: an unknown login
then creates the account.

## Connecting a client

Point a Salvation (protocol 140) client at the login server. The address the
client is then sent to for the game server comes from
`dist/game/config/ipconfig.xml`, by the network the client is on. A client on the
same machine works as it is; for others, put your own addresses there.

The macOS client takes the login server's address on the command line:

```sh
open -a BattleCrab --args -L2LoginHost=127.0.0.1
```

## Ports

| Port | Process | For |
|---:|---|---|
| 2106 | loginserver | game clients |
| 9014 | loginserver | game servers registering |
| 7778 | loginserver | internal status, loopback only |
| 7777 | gameserver | game clients |
| 7779, 7780 | gameserver, loginserver | internal monitoring ([MONITORING.md](MONITORING.md) §4) |
| 8080 | dashboard_api | HTTP API and the built website |
| 3000 | Bun dev server | the website, with hot reload |

## Overriding config with environment variables

An environment variable beats the value in the `.ini` file. Its name is the
config file's path plus the key, in capitals:

| Process | Prefix | Example |
|---|---|---|
| loginserver | `DIST_LOGIN_CONFIG_<FILE>_` | `DIST_LOGIN_CONFIG_DATABASE_URL` |
| gameserver | `CONFIG_<FILE>_` | `CONFIG_SERVER_GAMESERVERPORT=7787` |
| dashboard_api | `DIST_GAME_CONFIG_DASHBOARD_` | `DIST_GAME_CONFIG_DASHBOARD_URL` |

On a running game server, `//reload config` reads the `.ini` files again.

## Playing test scenarios without a client

`fake-client` logs in over the network and plays text scenarios: see
[its README](../crates/fake_client/scenarios/README.md).
