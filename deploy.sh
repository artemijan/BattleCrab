#!/usr/bin/env bash
# Cross-compiles loginserver + gameserver for the remote host and deploys them
# over SSH as systemd services (start-on-boot, graceful SIGTERM stop with a
# 30s grace period before SIGKILL).
#
# `l2r-migrate` ships alongside them and runs against the remote database while
# the services are stopped, so a schema change cannot reach production as code
# without the database following it.
#
# The services log to the journal, NOT to a file: each server owns its own
# rotating files through commons::logging (config/Logging.ini), so the unit
# only needs to catch stdout/stderr — startup output, panics and anything
# written before the subscriber exists. Redirecting stdout to a file here as
# well would recreate the unbounded log this replaced.
#
# Config comes from an env file (default: deploy.env next to this script,
# override with $1). The env file is gitignored — see deploy.env.example for
# the variables it must define. This script is committed and holds no secrets.
#
# The login and game servers may run on separate machines (LOGIN_HOST,
# GAME_HOST; both default to REMOTE_HOST). deploy-lib.sh works out which
# services share a machine and the private addresses between them, and this
# script writes those into each server's config after syncing it.
#
# Cross-compilation uses cargo-zigbuild (https://github.com/rust-cross/cargo-zigbuild):
#   cargo install cargo-zigbuild && brew install zig
#   rustup target add <target-triple>
#
# With DEPLOY_PREBUILT=1 nothing is built: the binaries are there already, from
# deploy-build.sh. CI does this, to build without the deploy secrets.
#
# The remote user needs passwordless sudo: it creates the user the services run
# as, gives it the files they write, and installs the systemd units
# (deploy-lib.sh, "Service user"). The services themselves have no sudo.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# shellcheck source=deploy-lib.sh
source "$SCRIPT_DIR/deploy-lib.sh"
# shellcheck source=deploy-build.sh
source "$SCRIPT_DIR/deploy-build.sh"
deploy_load_env "${1:-}"

deploy_resolve_topology
deploy_print_topology

# --- Remote prerequisites ---------------------------------------------------
if [[ "$GAME_MACHINE" == "$LOGIN_MACHINE" ]]; then
    SERVER_HOSTS=("$LOGIN_HOST")
else
    SERVER_HOSTS=("$LOGIN_HOST" "$GAME_HOST")
fi
deploy_require_tls_key "${SERVER_HOSTS[@]}"
deploy_require_rsync "${SERVER_HOSTS[@]}"
for host in "${SERVER_HOSTS[@]}"; do
    deploy_service_user "$host"
done

# --- Resolve target triple ------------------------------------------------
deploy_resolve_triple "${SERVER_HOSTS[@]}"

# --- Build ------------------------------------------------------------------
BIN_DIR="target/$TARGET_TRIPLE/release"
if ! deploy_is_prebuilt "$BIN_DIR"/{loginserver,gameserver,l2r-migrate}; then
    build_binaries "$TARGET_TRIPLE" loginserver gameserver migration
fi

# --- Remote layout ------------------------------------------------------------
say "==> Ensuring remote directories"
on "$LOGIN_HOST" mkdir -p "$REMOTE_PATH/dist/login/log" "$REMOTE_PATH/dist/backup"
on "$GAME_HOST" mkdir -p "$REMOTE_PATH/dist/game/log" "$REMOTE_PATH/dist/game/saves"

# --- Sync binaries + datapack -------------------------------------------------
# rsync's default temp-file-then-rename means an in-flight service keeps
# running the old (now-unlinked) inode until it's restarted below — safe to
# sync while the services are up.
#
# l2r-migrate goes to the login host, which is where migrations run.
say "==> Syncing binaries"
push "$LOGIN_HOST" "$BIN_DIR/loginserver" "$BIN_DIR/l2r-migrate" "$REMOTE_PATH/"
push "$GAME_HOST" "$BIN_DIR/gameserver" "$REMOTE_PATH/"

say "==> Syncing dist/login and dist/game"
# ipconfig.xml (external IP) and Dashboard.ini (secrets) are per-environment
# with no fixup below — never overwrite a live one; *.db* and log/ are runtime
# state, not datapack.
#
# Both Server.ini, both Database.ini and both Monitor.ini ARE synced. Their only
# per-environment keys are the addresses the topology decides, which the
# set_ini calls below rewrite right after this sync. Excluding the whole file
# instead used to strand every other setting at whatever was seeded on the
# first deploy — that is how the remote ended up running AutoCreateAccounts =
# True while the repo said False, since a missing/stale key silently falls back
# to its built-in default.
#
# log/ is excluded whole, not only what is in it: the folder is the service
# user's, and rsync may not set its times.
deploy_own_synced "$GAME_HOST"
push "$LOGIN_HOST" \
    --exclude='*.db' --exclude='*.db-shm' --exclude='*.db-wal' \
    --exclude='/log/' \
    dist/login/ "$REMOTE_PATH/dist/login/"
push "$GAME_HOST" \
    --exclude='config/ipconfig.xml' \
    --exclude='config/Dashboard.ini' \
    --exclude='*.db' --exclude='*.db-shm' --exclude='*.db-wal' \
    --exclude='/log/' --exclude='/saves/' \
    dist/game/ "$REMOTE_PATH/dist/game/"

if ! on "$GAME_HOST" test -f "$REMOTE_PATH/dist/game/config/ipconfig.xml"; then
    say "==> No ipconfig.xml on $GAME_HOST yet, seeding from local template"
    push "$GAME_HOST" dist/game/config/ipconfig.xml "$REMOTE_PATH/dist/game/config/ipconfig.xml"
    echo "    WARNING: edit $REMOTE_PATH/dist/game/config/ipconfig.xml on $GAME_HOST —"
    echo "    it currently has the dev LAN address, set gameserver address to $GAME_HOST"
    echo "    (or the box's public IP) before external clients can connect."
fi

# The addresses between services, whatever the dev-checked-in defaults
# (loopback, or a LAN IP) say: loopback where two services
# share a machine, the private address where they don't (deploy-lib.sh).
say "==> Applying topology to the server configs"
set_ini "$LOGIN_HOST" "$REMOTE_PATH/dist/login/config/Server.ini" LoginHostname "$GS_LINK_ADDRESS"
set_ini "$GAME_HOST" "$REMOTE_PATH/dist/game/config/Server.ini" LoginHost "$GS_LINK_ADDRESS"
set_ini "$LOGIN_HOST" "$REMOTE_PATH/dist/login/config/Server.ini" InternalStatusBindAddress "$LOGIN_CHANNEL_ADDRESS"
set_ini "$LOGIN_HOST" "$REMOTE_PATH/dist/login/config/Monitor.ini" InternalMonitorBindAddress "$LOGIN_CHANNEL_ADDRESS"
set_ini "$GAME_HOST" "$REMOTE_PATH/dist/game/config/Monitor.ini" InternalMonitorBindAddress "$GAME_CHANNEL_ADDRESS"

say "==> Writing the database password file"
deploy_database_env "$LOGIN_HOST"
if [[ "$GAME_MACHINE" != "$LOGIN_MACHINE" ]]; then
    deploy_database_env "$GAME_HOST"
fi

if [[ -n "$DB_IS_SQLITE" ]] && ! on "$LOGIN_HOST" test -f "$REMOTE_PATH/salvation.db"; then
    echo "    NOTE: no salvation.db found at $REMOTE_PATH — create it with"
    echo "    \`l2r-migrate up -u jdbc:sqlite:$REMOTE_PATH/salvation.db\` (docs/DATABASE.md)"
    echo "    before login will work, and run this script again: it gives $SERVICE_USER the file."
fi

# --- systemd units -------------------------------------------------------------
say "==> Installing systemd units"
deploy_install_unit "$LOGIN_HOST" l2-loginserver.service <<EOF
[Unit]
Description=L2 Rust Login Server
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
$(deploy_unit_sandbox)
EnvironmentFile=-$REMOTE_PATH/$DATABASE_ENV_FILE_NAME
WorkingDirectory=$REMOTE_PATH
ExecStart=$REMOTE_PATH/loginserver
Restart=on-failure
RestartSec=5
KillSignal=SIGTERM
TimeoutStopSec=30
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
EOF

deploy_install_unit "$GAME_HOST" l2-gameserver.service <<EOF
[Unit]
Description=L2 Rust Game Server
After=network-online.target l2-loginserver.service
Wants=network-online.target

[Service]
Type=simple
$(deploy_unit_sandbox)
EnvironmentFile=-$REMOTE_PATH/$DATABASE_ENV_FILE_NAME
WorkingDirectory=$REMOTE_PATH/dist/game
ExecStart=$REMOTE_PATH/gameserver
Restart=on-failure
RestartSec=5
KillSignal=SIGTERM
TimeoutStopSec=30
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
EOF

# --- Restart ---------------------------------------------------------------
# Stop, migrate, start — rather than two `systemctl restart`s. The schema has
# to move while nothing is holding the database: `l2r-migrate` rebuilds tables,
# and a server that booted against the old shape would go on serving it.
#
# Migrating here is not optional bookkeeping. A schema change ships as code the
# moment the binaries sync, and until this step existed the remote database was
# never migrated at all — which is how `grandboss_data` was left on a column
# type the new code could not decode, and the game server booted with no grand
# bosses and only a warning to show for it (#19).
#
# The game server stops first, so it is never left up against a login server
# that is already down.
#
# So does the dashboard where it shares a machine with either server: it has the
# database open and writes to the same log folder.
DASHBOARD_WAS=""
if [[ "$DASHBOARD_MACHINE" == "$LOGIN_MACHINE" || "$DASHBOARD_MACHINE" == "$GAME_MACHINE" ]]; then
    DASHBOARD_WAS="$(deploy_unit_user "$DASHBOARD_HOST" l2-dashboard.service)"
fi
say "==> Stopping services for the migration"
if [[ -n "$DASHBOARD_WAS" ]]; then
    on "$DASHBOARD_HOST" sudo systemctl stop l2-dashboard.service
fi
on "$GAME_HOST" sudo systemctl stop l2-gameserver.service
on "$LOGIN_HOST" sudo systemctl stop l2-loginserver.service

# Before the migration, which runs as SERVICE_USER, and again after it, for the
# files it created.
grant_login_files() {
    deploy_grant_service "$LOGIN_HOST" \
        salvation.db salvation.db-wal salvation.db-shm salvation.db.pre-migrate.bak \
        dist/login/log dist/backup dist/tls.key
}
say "==> Giving $SERVICE_USER the files the services write"
grant_login_files
deploy_grant_service "$GAME_HOST" dist/game/log dist/game/saves dist/backup \
    dist/game/data/spawns dist/game/data/zones dist/game/config/hexid.txt \
    dist/tls.key

if [[ -z "$DB_IS_SQLITE" ]]; then
    # A database server: no file to copy. Back it up with its own tools.
    say "==> Applying database migrations ($LOGIN_HOST)"
    # The password is read from the file on the remote side, never put on a
    # command line where `ps` would show it.
    # shellcheck disable=SC2016
    if ! on "$LOGIN_HOST" sh -c 'set -a; . "$1"; set +a; exec "$2" up -u "$3"' _ \
        "$REMOTE_PATH/$DATABASE_ENV_FILE_NAME" "$REMOTE_PATH/l2r-migrate" "$DB_URL"; then
        say "" >&2
        say "error: migration failed. Both services are STOPPED and were not started." >&2
        say "       Each migration is applied in a transaction; verify the database before" >&2
        say "       restarting: sudo systemctl start l2-loginserver (on $LOGIN_HOST), then" >&2
        say "       sudo systemctl start l2-gameserver (on $GAME_HOST), and l2-dashboard if it" >&2
        say "       shares a machine with either: that one was stopped too." >&2
        exit 1
    fi
elif on "$LOGIN_HOST" test -f "$REMOTE_PATH/salvation.db"; then
    # One rolling copy, overwritten each deploy: the last known-good state from
    # before the most recent schema change, without unbounded disk creep.
    say "==> Backing up the database"
    # Not `cp`: with WAL on, the newest writes may still be in salvation.db-wal
    # (a service that was killed leaves them there), and a copy of the one file
    # would miss them.
    if ! deploy_run_as_service "$LOGIN_HOST" "$REMOTE_PATH/l2r-migrate" backup \
        -u "jdbc:sqlite:$REMOTE_PATH/salvation.db" \
        -o "$REMOTE_PATH/salvation.db.pre-migrate.bak"; then
        say "" >&2
        say "error: backup failed, so nothing was migrated. The services are STOPPED." >&2
        say "       Fix the cause (disk space?) and deploy again." >&2
        exit 1
    fi
    say "==> Applying database migrations"
    # `set -e` would abort here with both services still stopped and nothing
    # said about it, so the failure explains itself. Stopping is the right
    # outcome — booting against a database whose schema is half-moved is worse
    # than being down — but the operator has to be told that is where they are.
    if ! deploy_run_as_service "$LOGIN_HOST" "$REMOTE_PATH/l2r-migrate" up -u "jdbc:sqlite:$REMOTE_PATH/salvation.db"; then
        say "" >&2
        say "error: migration failed. Both services are STOPPED and were not started." >&2
        say "       Each migration is applied in a transaction, so the database is" >&2
        say "       either untouched or fully migrated — but verify before restarting." >&2
        say "       Backup from just before this run:" >&2
        say "         $REMOTE_PATH/salvation.db.pre-migrate.bak" >&2
        say "       Once resolved, bring the services back up with:" >&2
        say "         sudo systemctl start l2-loginserver l2-gameserver l2-dashboard" >&2
        exit 1
    fi
else
    echo "    no salvation.db on remote — skipping migrations"
fi

grant_login_files

say "==> Starting l2-loginserver ($LOGIN_HOST)"
on "$LOGIN_HOST" sudo systemctl start l2-loginserver.service
sleep 2
say "==> Starting l2-gameserver ($GAME_HOST)"
on "$GAME_HOST" sudo systemctl start l2-gameserver.service

if [[ "$DASHBOARD_WAS" == "$SERVICE_USER" ]]; then
    say "==> Starting l2-dashboard ($DASHBOARD_HOST)"
    on "$DASHBOARD_HOST" sudo systemctl start l2-dashboard.service
elif [[ -n "$DASHBOARD_WAS" ]]; then
    say "    WARNING: l2-dashboard is STOPPED. It still runs as $DASHBOARD_WAS, who has no" >&2
    say "    access to the services' files any more. Run ./deploy-dashboard.sh now: it" >&2
    say "    moves it to $SERVICE_USER and starts it." >&2
fi

say "==> Status"
on "$LOGIN_HOST" sudo systemctl --no-pager --lines=5 status l2-loginserver.service || true
on "$GAME_HOST" sudo systemctl --no-pager --lines=5 status l2-gameserver.service || true

say "==> Done."
echo "    Logs (rotating, JSON, 14-day retention; rotation dates the real files,"
echo "    so tail the stable symlink rather than a dated name):"
echo "      $GAME_HOST:$REMOTE_PATH/dist/game/log/game_server.json"
echo "      $LOGIN_HOST:$REMOTE_PATH/dist/login/log/login_server.json"
echo "    Warnings and errors only:"
echo "      $GAME_HOST:$REMOTE_PATH/dist/game/log/game_server_error.log"
echo "      $LOGIN_HOST:$REMOTE_PATH/dist/login/log/login_server_error.log"
echo "    Startup output, panics and pre-subscriber messages go to the journal:"
echo "      journalctl -u l2-gameserver -f"
echo "    Verbosity, rotation and retention: dist/{game,login}/config/Logging.ini"
