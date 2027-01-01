<p align="center">
  <img src="docs/assets/battlecrab.png" alt="L2R Battlecrab — Lineage 2 Rust server" width="360">
</p>

<h1 align="center">L2R</h1>

<p align="center">
  A Lineage 2 <b>Salvation</b> server (protocol 140) written in Rust.
</p>

<p align="center">
  🦀 <b>Play it live: <a href="https://battlecrab.com">battlecrab.com</a></b> —
  create an account and jump in.
</p>

> [!IMPORTANT]
> The `main` branch is the live **BattleCrab** server, with its own custom rates,
> shops and rules. If you want the original **Salvation** server, clone the
> `salvation` branch instead:
>
> ```sh
> git clone -b salvation https://github.com/artemijan/BattleCrab.git
> ```

---

L2R is a login server, a game server and a web dashboard. It follows the
behaviour of [L2J Mobius](https://l2jmobius.org) Salvation and works with an
existing Mobius setup:

- **Same config files:** the `.ini` files under `dist/game/config` and
  `dist/login/config`, with the same keys and defaults. Keys that only the Java
  server needs (thread pools, buffers, MySQL tools) are gone; left in an old copy,
  they are ignored.
- **Same datapack:** the XML and HTML under `dist/game/data`.
- **Same database schema:** an existing SQLite database is adopted, not
  converted. PostgreSQL works too.
- **Same protocol:** unmodified clients connect.

## Quick start

You need a Rust toolchain. The database is a file, and the datapack is in this
repository.

```sh
cargo build --release
export DB="jdbc:sqlite:$PWD/salvation.db?journal_mode=WAL&busy_timeout=5000"
./target/release/l2r-migrate up -u "$DB"

# terminal 1, from the repository root
DIST_LOGIN_CONFIG_DATABASE_URL="$DB" ./target/release/loginserver

# terminal 2 (set DB there too)
CONFIG_DATABASE_URL="$DB" ./target/release/gameserver
```

Then point a Salvation client at `127.0.0.1`. Creating accounts, the dashboard,
ports, config overrides and common problems are in
**[docs/RUNNING.md](docs/RUNNING.md)**.

## How it works

One **game thread** owns the whole world and runs a 100 ms tick. Network,
database and pathfinding run on other threads and talk to it over channels, so
game logic has no locks. Game objects are stored in an ECS (`bevy_ecs`). The
details are in [docs/THREADING_MODEL.md](docs/THREADING_MODEL.md).

## Documentation

| Read this | To learn |
|---|---|
| **[Conventions](docs/CONVENTIONS.md)** | **Start here before changing the game server:** where code goes, the rules, tests and checks |
| [Running](docs/RUNNING.md) | Running everything locally, ports, config overrides, connecting a client |
| [Threading model](docs/THREADING_MODEL.md) | The game thread, the tick, and what may not run on it |
| [Database](docs/DATABASE.md) | Migrations, backups, restoring, PostgreSQL |
| [Security](docs/SECURITY.md) | Flood and abuse protection, and the known gap |
| [Logging](docs/LOGGING.md) | Diagnostic logs, audit records, metrics |
| [Monitoring](docs/MONITORING.md) | Metrics charts, log search, live client list, alerts |
| [Dashboard](docs/DASHBOARD.md) | How the website and its API work, accounts, the admin panel |

## Contributing

Bug reports with steps to reproduce are the most useful help:
[open an issue](https://github.com/artemijan/BattleCrab/issues). For code, read
the [conventions](docs/CONVENTIONS.md) first.

## License

Copyright (C) 2024 Artem Fedorov

[GNU General Public License, version 3](LICENSE) or, at your option, any later
version. Files that carry their own notice keep it.
