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

## 3. Make the TLS key

```sh
./target/release/loginserver --make-tls-key dist/tls.key
```

It prints the key's fingerprint, which the client needs. Both servers read this
file and do not start without it. More under [The TLS key](#the-tls-key).

## 4. Start the servers

Each in its own terminal, with `DB` set as above:

```sh
# login server: run it from the repository root
DIST_LOGIN_CONFIG_DATABASE_URL="$DB" ./target/release/loginserver

# game server
CONFIG_DATABASE_URL="$DB" ./target/release/gameserver
```

**On a new database, start the login server once with `AcceptNewGameServer` on:**

```sh
DIST_LOGIN_CONFIG_SERVER_ACCEPTNEWGAMESERVER=True \
DIST_LOGIN_CONFIG_DATABASE_URL="$DB" ./target/release/loginserver
```

The login server refuses a game server it does not know, and a new database
knows none. When the game server logs `Registered on login as Server 1`, it is in
the `gameservers` table and is recognised by the key in
`dist/game/config/hexid.txt`. Restart the login server without the variable: with
it, anyone who reaches port 9014 can add a game server. If the game server logs
`Registration Failed`, this step was missed.

The game server finds the datapack at `dist/game`. To keep it elsewhere, set
`DATAPACK_ROOT=/srv/l2/dist/game`.

If the game server logs `LoginServer not available, trying to reconnect...`,
check `LoginHost` and `LoginPort` in `dist/game/config/Server.ini`.

## 5. Start the dashboard (optional)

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

The client takes the login server's address on the command line, and a
development build also the fingerprint of its key:

```sh
-L2LoginHost=127.0.0.1 -L2ServerKey=<fingerprint>
```

Only our own client works: the original one does not speak TLS.

## The TLS key

Clients talk to both servers over TLS 1.3. They recognise them by the key in
`dist/tls.key` (`TlsKeyFile` in both `Server.ini`), not by a name or a
certificate, so nothing expires. The client has two fingerprints built in: the
main key's and a spare's.

| Command | |
|---|---|
| `loginserver --make-tls-key FILE` | makes a key and prints its fingerprint; never replaces a file |
| `loginserver --tls-fingerprint FILE` | prints the fingerprint again |

- **For a public server**, make two keys on your own machine. Put both
  fingerprints into the client (`L2ServerKeys.h`), copy the main key to
  `dist/tls.key` on the server, and keep the spare's file offline.
- **If the main key leaks or is lost**, put the spare in its place and restart
  both servers. Every client already trusts it. The next client release then gets
  a new spare.
- **Without either key** nobody can connect until players have a new client.
  That is why a server never makes a key by itself.
- Whoever has the file can pose as the server. It is in `.gitignore`; keep it
  readable by the server's user only. With the game server on another machine,
  both machines need the same file.

## Ports

| Port | Process | For |
|---:|---|---|
| 2106 | loginserver | game clients |
| 9014 | loginserver | game servers registering, loopback or a private address only |
| 7778 | loginserver | internal status, loopback only |
| 7777 | gameserver | game clients |
| 7779, 7780 | gameserver, loginserver | internal monitoring ([MONITORING.md](MONITORING.md) §4) |
| 8080 | dashboard_api | HTTP API and the built website |
| 3000 | Bun dev server | the website, with hot reload |

If the game server runs on another machine, set `LoginHostname` in
`dist/login/config/Server.ini` to the login machine's private address. The login
server does not start with `*`, `0.0.0.0` or a public address there. `deploy.sh`
sets it by itself.

## Overriding config with environment variables

An environment variable beats the value in the `.ini` file. Its name is the
config file's path plus the key, in capitals:

| Process | Prefix | Example |
|---|---|---|
| loginserver | `DIST_LOGIN_CONFIG_<FILE>_` | `DIST_LOGIN_CONFIG_DATABASE_URL` |
| gameserver | `CONFIG_<FILE>_` | `CONFIG_SERVER_GAMESERVERPORT=7787` |
| dashboard_api | `DIST_GAME_CONFIG_DASHBOARD_` | `DIST_GAME_CONFIG_DASHBOARD_URL` |

On a running game server, `//reload config` reads the `.ini` files again.

## Deploying

Copy `deploy.env.example` to `deploy.env`, fill it in, and run:

| Script | Deploys |
|---|---|
| `./deploy.sh` | login and game server, datapack, database migrations |
| `./deploy-dashboard.sh` | the dashboard API, and its Cloudflare Tunnel |
| `./deploy-web.sh` | the website, to Cloudflare |

A push to `main` runs the same three from `.github/workflows/deploy.yml`. What is
built there comes from `deploy-build.sh`, in a job that has none of the secrets.

**What a deploy prints.** The log of a public repository can be read by anyone.
In GitHub Actions the scripts therefore print only their steps and errors, with
hosts, users and paths replaced by the names of their settings
(`deploy-output.sh`). The full output is in `~/l2-deploy.log` and
`~/l2-deploy-dashboard.log` of `REMOTE_USER` on the login server's host.
In GitHub, passwords, tokens and keys have to be secrets. Hosts, users, paths and
the like may be variables; GitHub prints their values with the steps that use them.

**The host key.** The scripts only connect to a host whose SSH key is known:
`SSH_KNOWN_HOSTS` in `deploy.env`, or `~/.ssh/known_hosts` on a workstation. They
stop when it is missing or different. `deploy.env.example` says how to get it.

**The TLS key.** `deploy.sh` stops before it changes anything when the host has no
`dist/tls.key`. It does not make one or copy one there: see
[The TLS key](#the-tls-key).

**Two users on the host.** `REMOTE_USER` deploys, and needs passwordless `sudo`
to install services. The services run as `SERVICE_USER` (default `l2`), a system
user without a shell or `sudo`, which the scripts create. It can write only the
databases, `dist/backup`, the `log` folders, `dist/game/saves`,
`dist/game/data/spawns` and `zones`, and `hexid.txt`. Programs, config and the
rest of the datapack belong to `REMOTE_USER`. The units also close off the rest
of the system (`deploy_unit_sandbox` in `deploy-lib.sh`); a server that needs a
new folder to write to has to be given it there.

**Using the database by hand** also has to happen as `SERVICE_USER`. Linux does
not let another user open it, not even root:

```bash
cd /home/debian/app    # REMOTE_PATH
sudo systemd-run --pipe --wait --collect -p User=l2 -p Group=l2 \
    -p WorkingDirectory="$PWD" -p ProtectHome=tmpfs -p BindPaths="$PWD" \
    "$PWD/l2r-migrate" backup -u "jdbc:sqlite:$PWD/salvation.db" -o "$PWD/dist/backup/by-hand.bak"
```

A host from before `SERVICE_USER` is converted by the first `./deploy.sh`. It
leaves the dashboard stopped until `./deploy-dashboard.sh` has run too.

## Playing test scenarios without a client

`fake-client` logs in over the network and plays text scenarios: see
[its README](../crates/fake_client/scenarios/README.md).
