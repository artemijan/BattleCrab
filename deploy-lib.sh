# Shared by deploy.sh and deploy-dashboard.sh: the env file, SSH to each
# service's host, the user the services run as and their systemd units, and the topology — which services share a machine, and the
# addresses the internal channels use between them. Sourced, never run.
#
# Each service may live on its own host (LOGIN_HOST, GAME_HOST,
# DASHBOARD_HOST, each defaulting to REMOTE_HOST). Whether two of them share a
# machine is decided by the machine itself, not by the names: two hosts with
# the same /etc/machine-id are one box reached two ways, and are treated as
# one. Co-located services talk over loopback, as they always have. Services
# on different machines talk over a private network (docs/MONITORING.md §4):
#
#   LOGIN_PRIVATE_ADDRESS  the login machine's private address — where the
#                          game server's link (LoginPort) and the dashboard's
#                          monitor/status polls reach it
#   GAME_PRIVATE_ADDRESS   the game machine's private address — where the
#                          dashboard's monitor polls reach it
#
# Each is required only when some other service is on another machine, and
# must be a private-range address: these ports have no authentication.

# shellcheck shell=bash

# shellcheck source=deploy-output.sh
source "$SCRIPT_DIR/deploy-output.sh"

# --- Temporary files, and the output of a run in CI -----------------------------
# Removed on exit. bash keeps one EXIT trap, so the scripts add their paths here
# instead of setting their own.
DEPLOY_TMP="$(mktemp -d)"
deploy_on_exit() {
    local status=$?
    if [[ -n "$DEPLOY_LOG" ]]; then
        deploy_keep_log "$status" || true
    fi
    rm -rf "$DEPLOY_TMP"
}
trap deploy_on_exit EXIT

# `deploy_keep_log STATUS`: in CI, says where a failed deploy stopped, and leaves
# the full output on the server. In REMOTE_USER's home, not in REMOTE_PATH: there
# a service could have put a link in its place.
deploy_keep_log() {
    local status="$1" file
    file="l2-$(basename "$0" .sh).log"
    if [[ "$status" != 0 ]]; then
        say "error: the deploy stopped with status $status at this step: $DEPLOY_STEP"
        if [[ "$status" == 255 ]]; then
            say "       255 is from ssh: the host did not answer, refused the key or hung up."
        fi
    fi
    # SSH_OPTS is empty until the settings are read and the host key is known.
    if [[ -n "${SSH_OPTS[*]:-}" ]]; then
        SSH_OPTS+=(-o ConnectTimeout=20)
        # shellcheck disable=SC2016
        if on "$LOGIN_HOST" sh -c 'umask 077; cat >"$HOME/$1"' _ "$file" <"$DEPLOY_LOG"; then
            say "    Full output: ~/$file on LOGIN_HOST (REMOTE_HOST unless set), as REMOTE_USER"
            return
        fi
    fi
    say "    The full output could not be saved on the server. To see it, run the same"
    say "    script from a workstation."
}

# --- Env file -------------------------------------------------------------------
deploy_load_env() {
    deploy_output_start "$DEPLOY_TMP/output.log"
    ENV_FILE="${1:-$SCRIPT_DIR/deploy.env}"
    if [[ ! -f "$ENV_FILE" ]]; then
        say "error: env file not found: $ENV_FILE" >&2
        say "create it from deploy.env.example before deploying." >&2
        exit 1
    fi
    # shellcheck disable=SC1090
    source "$ENV_FILE"

    local v
    for v in REMOTE_USER REMOTE_PATH; do
        if [[ -z "${!v:-}" ]]; then
            say "error: $v must be set in $ENV_FILE." >&2
            exit 1
        fi
    done
    LOGIN_HOST="${LOGIN_HOST:-${REMOTE_HOST:-}}"
    GAME_HOST="${GAME_HOST:-${REMOTE_HOST:-}}"
    DASHBOARD_HOST="${DASHBOARD_HOST:-${REMOTE_HOST:-}}"
    for v in LOGIN_HOST GAME_HOST DASHBOARD_HOST; do
        if [[ -z "${!v}" ]]; then
            say "error: $v is not set, and there is no REMOTE_HOST to default it to ($ENV_FILE)." >&2
            exit 1
        fi
    done
    SSH_PORT="${SSH_PORT:-22}"

    # The user the services run as (deploy_service_user).
    SERVICE_USER="${SERVICE_USER:-l2}"
    if [[ ! "$SERVICE_USER" =~ ^[a-z_][a-z0-9_-]*$ || "$SERVICE_USER" == root || "$SERVICE_USER" == "$REMOTE_USER" ]]; then
        say "error: SERVICE_USER = $SERVICE_USER ($ENV_FILE) must be a plain user name, and neither root" >&2
        say "       nor REMOTE_USER: that one has sudo, and the services face the internet." >&2
        exit 1
    fi

    # A host is only talked to when its key is one we already know. Asking the
    # network for the key at deploy time would accept whoever answers.
    SSH_OPTS=(-p "$SSH_PORT" -o StrictHostKeyChecking=yes)
    RSYNC_SSH="ssh -p $SSH_PORT -o StrictHostKeyChecking=yes"
    local known_hosts=""
    if [[ -n "${SSH_KNOWN_HOSTS:-}" ]]; then
        known_hosts="$DEPLOY_TMP/known_hosts"
        printf '%s\n' "$SSH_KNOWN_HOSTS" | tr -d '\r' >"$known_hosts"
        SSH_OPTS+=(-o "UserKnownHostsFile=$known_hosts" -o GlobalKnownHostsFile=/dev/null)
        RSYNC_SSH="$RSYNC_SSH -o UserKnownHostsFile=$known_hosts -o GlobalKnownHostsFile=/dev/null"
    fi
    for v in "$LOGIN_HOST" "$GAME_HOST" "$DASHBOARD_HOST"; do
        deploy_require_known_host "$v" "$known_hosts"
    done
    if [[ -n "${SSH_KEY:-}" ]]; then
        SSH_OPTS+=(-i "${SSH_KEY/#\~/$HOME}")
        RSYNC_SSH="$RSYNC_SSH -i ${SSH_KEY/#\~/$HOME}"
    fi
}

# `deploy_require_known_host HOST FILE`: HOST's key is in FILE, or without one in
# this machine's own known_hosts.
deploy_require_known_host() {
    local name file files=()
    # What ssh itself will look the key up as: ~/.ssh/config may name the host.
    name="$(ssh -G -p "$SSH_PORT" "$1" 2>/dev/null | awk '
        $1 == "hostname" { host = $2 } $1 == "hostkeyalias" { alias = $2 }
        END { print (alias != "" && alias != "none") ? alias : host }')"
    [[ "$SSH_PORT" == 22 ]] || name="[$name]:$SSH_PORT"
    if [[ -n "$2" ]]; then
        files=("$2")
    else
        files=(~/.ssh/known_hosts ~/.ssh/known_hosts2 /etc/ssh/ssh_known_hosts)
    fi
    for file in "${files[@]}"; do
        if [[ -f "$file" ]] && ssh-keygen -F "$name" -f "$file" >/dev/null 2>&1; then
            return
        fi
    done
    say "error: the SSH host key of $name is not known, so the deploy stops here." >&2
    say "       Set SSH_KNOWN_HOSTS in $ENV_FILE. How to get the line and check it" >&2
    say "       against the server itself: deploy.env.example." >&2
    exit 1
}

# --- SSH ------------------------------------------------------------------------
# `on HOST cmd args...` runs one command on HOST. ssh flattens argv into a
# single string with plain spaces before handing it to the remote shell, so any
# arg containing a space (the sed scripts) would be word-split remotely unless
# it is re-quoted here.
on() {
    local host="$1" cmd
    shift
    printf -v cmd '%q ' "$@"
    ssh "${SSH_OPTS[@]}" "$REMOTE_USER@$host" "$cmd"
}

# `at HOST PATH` is an rsync destination on HOST.
at() {
    printf '%s@%s:%s' "$REMOTE_USER" "$1" "$2"
}

# `push HOST rsync-args... DEST-PATH` rsyncs to DEST-PATH on HOST.
push() {
    local host="$1"
    shift
    local args=("$@")
    local last=$((${#args[@]} - 1))
    local dest="${args[$last]}"
    unset "args[$last]"
    rsync -avz -e "$RSYNC_SSH" "${args[@]}" "$(at "$host" "$dest")"
}

# `set_ini HOST FILE KEY VALUE` sets KEY in FILE on HOST, appending it when the
# file lacks it. A plain sed against a missing key changes nothing and still
# exits 0, which is how a deploy once reported success while leaving a setting
# at its default.
set_ini() {
    # shellcheck disable=SC2016
    on "$1" sh -c '
        if grep -q "^$1[[:space:]]*=" "$3"; then
            sed -i "s|^$1[[:space:]]*=.*|$1 = $2|" "$3"
        else
            printf "%s = %s\n" "$1" "$2" >>"$3"
        fi' _ "$3" "$4" "$2"
}

# `ini_value FILE KEY` reads KEY from a local ini file.
ini_value() {
    sed -n "s/^$2[[:space:]]*=[[:space:]]*//p" "$1" | tail -n 1 | tr -d '\r'
}

# --- Remote prerequisites and target -------------------------------------------
# rsync on each distinct host.
deploy_require_rsync() {
    local host
    for host in "$@"; do
        if ! on "$host" command -v rsync >/dev/null 2>&1; then
            say "==> rsync not found on $host, installing"
            on "$host" sudo apt-get update -qq
            on "$host" sudo apt-get install -y rsync
        fi
    done
}

triple_of() {
    local arch
    arch="$(on "$1" uname -m)"
    case "$arch" in
        x86_64) echo x86_64-unknown-linux-gnu ;;
        aarch64 | arm64) echo aarch64-unknown-linux-gnu ;;
        *)
            say "error: cannot map $1's arch '$arch' to a Rust target triple; set TARGET_TRIPLE in $ENV_FILE" >&2
            return 1
            ;;
    esac
}

# One build serves every host, so they must agree on the target. Pinning
# TARGET_TRIPLE skips the probe (and its round-trips) entirely.
deploy_resolve_triple() {
    if [[ -n "${TARGET_TRIPLE:-}" ]]; then
        return
    fi
    local host triple
    for host in "$@"; do
        triple="$(triple_of "$host")" || exit 1
        if [[ -z "${TARGET_TRIPLE:-}" ]]; then
            TARGET_TRIPLE="$triple"
            say "==> Detected $host -> $TARGET_TRIPLE"
        elif [[ "$triple" != "$TARGET_TRIPLE" ]]; then
            say "error: $host is $triple but another host is $TARGET_TRIPLE; one build cannot serve both." >&2
            exit 1
        fi
    done
}

# --- Service user ---------------------------------------------------------------
# The services run as SERVICE_USER, a system user without a shell, a home or
# sudo. REMOTE_USER, who deploys and may use sudo, keeps the binaries, the
# datapack and the config: a service can read what it runs but not replace it.
# What the services write themselves is theirs:
#
#   salvation.db, metrics.db    and their -wal/-shm files
#   dist/{login,game}/log       logs and audit records
#   dist/backup                 the login server's database backups
#   dist/game/saves             //geosave
#   dist/game/data/spawns       spawns a GM adds or deletes (shared: also synced)
#   dist/game/data/zones        zones a GM draws (shared: also synced)
#   dist/game/config/hexid.txt  the game server's key (shared: also synced)
#
# dist/tls.key, the key that clients know the servers by, they only read.
#
# SQLite creates files next to the database, so REMOTE_PATH itself has to be
# writable for SERVICE_USER. Its sticky bit keeps the rest of it safe: there, a
# user can only rename or delete files of their own. The other side of it: Linux
# (fs.protected_regular) then lets nobody else, not even root, open the database
# the way SQLite does. Whatever uses it runs as SERVICE_USER
# (deploy_run_as_service).

# `deploy_service_user HOST`: sudo works there, and SERVICE_USER exists.
deploy_service_user() {
    local host="$1"
    if ! on "$host" sudo -n true; then
        say "error: $REMOTE_USER needs passwordless sudo on $host (docs/RUNNING.md, \"Deploying\")." >&2
        exit 1
    fi
    # shellcheck disable=SC2016
    on "$host" sudo sh -c '
        set -eu
        if ! id -u "$1" >/dev/null 2>&1; then
            echo "==> Creating the user $1"
            useradd --system --user-group --no-create-home --home-dir /nonexistent \
                --shell /usr/sbin/nologin "$1"
        fi
        if [ "$(id -u "$1")" = 0 ] || id -nG "$1" | tr " " "\n" | grep -qxE "root|sudo|wheel|admin|docker"; then
            echo "error: $1 has administrator rights; the services must not run as it." >&2
            exit 1
        fi' _ "$SERVICE_USER"
}

# `deploy_require_tls_key HOST...`: stops the deploy, before it changes anything,
# when a host has no key file: the servers would not start without it. It is
# never made or sent from here, because clients trust one certain key.
deploy_require_tls_key() {
    local host
    for host in "$@"; do
        if ! on "$host" sudo test -s "$REMOTE_PATH/dist/tls.key"; then
            say "error: no $REMOTE_PATH/dist/tls.key on $host, so the servers would not start." >&2
            say "       Put the key there that the released client knows: docs/RUNNING.md," >&2
            say "       \"The TLS key\". Nothing was changed." >&2
            exit 1
        fi
    done
}

# `deploy_own_synced HOST`: before a sync of dist/game, REMOTE_USER owns the
# files in it that the game server may have written.
deploy_own_synced() {
    # shellcheck disable=SC2016
    on "$1" sudo sh -c '
        set -eu
        for p in "$2/dist/game/data/spawns" "$2/dist/game/data/zones" \
            "$2/dist/game/config/hexid.txt"; do
            [ ! -e "$p" ] || chown -hR "$1" "$p"
        done' _ "$REMOTE_USER" "$REMOTE_PATH"
}

# `deploy_grant_service HOST PATH...` hands the listed paths, relative to
# REMOTE_PATH, to SERVICE_USER; missing ones are skipped. Run it while the
# services that use them are stopped. The group of databases, logs and backups
# is REMOTE_USER's, who can then read the logs and copy the backups.
deploy_grant_service() {
    local host="$1"
    shift
    # shellcheck disable=SC2016
    on "$host" sudo sh -c '
        set -eu
        svc=$1 dep=$2 root=$3
        shift 3
        group=$(id -gn "$dep")
        chown "$dep:$svc" "$root"
        chmod 1770 "$root"
        for name in "$@"; do
            p="$root/$name"
            # Never through a link: a service could have put one there.
            if [ -L "$p" ] || [ ! -e "$p" ]; then continue; fi
            case "$name" in
                dist/game/data/spawns | dist/game/data/zones)
                    chown -hR "$dep:$svc" "$p"
                    find "$p" -type d -exec chmod 2775 {} +
                    find "$p" -type f -exec chmod 664 {} + ;;
                dist/game/config/hexid.txt)
                    chown "$dep:$svc" "$p"
                    chmod 660 "$p" ;;
                dist/tls.key)
                    chown "$dep:$svc" "$p"
                    chmod 640 "$p" ;;
                *.db | *.db-wal | *.db-shm | *.db.pre-migrate.bak)
                    chown "$svc:$group" "$p"
                    chmod 660 "$p" ;;
                *)
                    chown -hR "$svc:$group" "$p"
                    chmod 2750 "$p" ;;
            esac
        done' _ "$SERVICE_USER" "$REMOTE_USER" "$REMOTE_PATH" "$@"
}

# `deploy_unit_user HOST UNIT` prints the user UNIT runs as; nothing when it is
# not installed.
deploy_unit_user() {
    # shellcheck disable=SC2016
    on "$1" sh -c '
        systemctl cat "$1" >/dev/null 2>&1 || exit 0
        user=$(systemctl show --property=User --value "$1")
        echo "${user:-root}"' _ "$2"
}

# The [Service] lines every unit shares. The whole file system is read-only
# except REMOTE_PATH, where the ownership above decides, and /home is empty
# but for it: no ~/.ssh, and REMOTE_USER's home can stay closed to others.
# AF_NETLINK is for listing the network interfaces (ipconfig.xml).
deploy_unit_sandbox() {
    cat <<EOF
User=$SERVICE_USER
Group=$SERVICE_USER
UMask=0027
NoNewPrivileges=yes
CapabilityBoundingSet=
AmbientCapabilities=
ProtectSystem=strict
ProtectHome=tmpfs
BindPaths=$REMOTE_PATH
ReadWritePaths=$REMOTE_PATH
PrivateTmp=yes
PrivateDevices=yes
ProtectProc=invisible
ProtectClock=yes
ProtectHostname=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX AF_NETLINK
RestrictNamespaces=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
SystemCallArchitectures=native
SystemCallFilter=@system-service
SystemCallErrorNumber=EPERM
EOF
}

# `deploy_run_as_service HOST COMMAND...` runs a command as SERVICE_USER, with
# the same view of the files as the services. Not `sudo -u`: SERVICE_USER may
# not be able to enter REMOTE_USER's home, where REMOTE_PATH can be.
deploy_run_as_service() {
    local host="$1" line options=(-p "WorkingDirectory=$REMOTE_PATH")
    shift
    while IFS= read -r line; do
        case "$line" in
            User=* | Group=* | UMask=* | NoNewPrivileges=* | ProtectSystem=* | \
                ProtectHome=* | BindPaths=* | ReadWritePaths=*) options+=(-p "$line") ;;
        esac
    done < <(deploy_unit_sandbox)
    on "$host" sudo systemd-run --quiet --pipe --wait --collect "${options[@]}" "$@"
}

# `deploy_install_unit HOST UNIT <FILE` installs and enables a systemd unit. It
# goes through stdin, not a file in /tmp that another user could have put there.
deploy_install_unit() {
    on "$1" sudo install -o root -g root -m 644 /dev/stdin "/etc/systemd/system/$2"
    on "$1" sudo systemctl daemon-reload
    on "$1" sudo systemctl enable "$2"
}

# --- Topology -------------------------------------------------------------------
# What identifies the machine behind HOST: its machine-id, or its hostname
# where there is none.
machine_of() {
    on "$1" sh -c 'cat /etc/machine-id 2>/dev/null || hostname' | tr -d '[:space:]'
}

# Loopback, RFC 1918, RFC 6598 (100.64/10, Tailscale) and IPv6 unique-local —
# the same ranges the servers accept for their internal channels
# (commons::network::internal).
is_private_address() {
    local a="$1" o1 o2 rest
    case "$a" in
        127.* | 10.* | 192.168.*) return 0 ;;
        fc* | fd* | FC* | FD* | ::1) return 0 ;;
    esac
    IFS=. read -r o1 o2 rest <<<"$a"
    [[ "$o1" =~ ^[0-9]+$ && "$o2" =~ ^[0-9]+$ ]] || return 1
    if [[ "$o1" == 172 ]] && ((o2 >= 16 && o2 <= 31)); then return 0; fi
    if [[ "$o1" == 100 ]] && ((o2 >= 64 && o2 <= 127)); then return 0; fi
    return 1
}

require_private_address() {
    local name="$1" why="$2"
    local value="${!name:-}"
    if [[ -z "$value" ]]; then
        say "error: $name must be set: $why." >&2
        say "       Use that machine's private-network address (LAN, VPC, WireGuard/Tailscale)." >&2
        exit 1
    fi
    if ! is_private_address "$value"; then
        say "error: $name = $value is not a private-network address." >&2
        say "       The internal ports have no authentication and must never face the internet." >&2
        exit 1
    fi
}

# Sets LOGIN_MACHINE / GAME_MACHINE / DASHBOARD_MACHINE, then every address the
# services use to reach each other:
#
#   GS_LINK_ADDRESS        login's LoginHostname (where it listens for game
#                          servers) and game's LoginHost (where it connects)
#   LOGIN_CHANNEL_ADDRESS  where login binds its monitor and status channels,
#                          and where the dashboard reaches them
#   GAME_CHANNEL_ADDRESS   the same for the game server's monitor channel
deploy_resolve_topology() {
    LOGIN_MACHINE="$(machine_of "$LOGIN_HOST")"
    if [[ "$GAME_HOST" == "$LOGIN_HOST" ]]; then
        GAME_MACHINE="$LOGIN_MACHINE"
    else
        GAME_MACHINE="$(machine_of "$GAME_HOST")"
    fi
    if [[ "$DASHBOARD_HOST" == "$LOGIN_HOST" ]]; then
        DASHBOARD_MACHINE="$LOGIN_MACHINE"
    elif [[ "$DASHBOARD_HOST" == "$GAME_HOST" ]]; then
        DASHBOARD_MACHINE="$GAME_MACHINE"
    else
        DASHBOARD_MACHINE="$(machine_of "$DASHBOARD_HOST")"
    fi
    local m
    for m in LOGIN_MACHINE GAME_MACHINE DASHBOARD_MACHINE; do
        if [[ -z "${!m}" ]]; then
            say "error: could not identify the machine behind ${m%_MACHINE} (no machine-id or hostname)." >&2
            exit 1
        fi
    done

    if [[ "$LOGIN_MACHINE" == "$GAME_MACHINE" ]]; then
        GS_LINK_ADDRESS=127.0.0.1
    else
        require_private_address LOGIN_PRIVATE_ADDRESS "the game server ($GAME_HOST) is on another machine than login ($LOGIN_HOST)"
        GS_LINK_ADDRESS="$LOGIN_PRIVATE_ADDRESS"
    fi
    if [[ "$LOGIN_MACHINE" == "$DASHBOARD_MACHINE" ]]; then
        LOGIN_CHANNEL_ADDRESS=127.0.0.1
    else
        require_private_address LOGIN_PRIVATE_ADDRESS "the dashboard ($DASHBOARD_HOST) is on another machine than login ($LOGIN_HOST)"
        LOGIN_CHANNEL_ADDRESS="$LOGIN_PRIVATE_ADDRESS"
    fi
    if [[ "$GAME_MACHINE" == "$DASHBOARD_MACHINE" ]]; then
        GAME_CHANNEL_ADDRESS=127.0.0.1
    else
        require_private_address GAME_PRIVATE_ADDRESS "the dashboard ($DASHBOARD_HOST) is on another machine than the game server ($GAME_HOST)"
        GAME_CHANNEL_ADDRESS="$GAME_PRIVATE_ADDRESS"
    fi

    # Ports as the repo configures them: the deploy syncs these very files.
    LOGIN_LINK_PORT="$(ini_value dist/login/config/Server.ini LoginPort)"
    LOGIN_STATUS_PORT="$(ini_value dist/login/config/Server.ini InternalStatusPort)"
    LOGIN_MONITOR_PORT="$(ini_value dist/login/config/Monitor.ini InternalMonitorPort)"
    GAME_MONITOR_PORT="$(ini_value dist/game/config/Monitor.ini InternalMonitorPort)"

    deploy_check_database
}

# SQLite is one file on one disk: login, game and dashboard can share it only
# on one machine. A database server (the URL in each service's ini) lifts that.
deploy_check_database() {
    DB_URL="$(ini_value dist/login/config/Database.ini URL)"
    local f url
    for f in dist/game/config/Database.ini dist/game/config/Dashboard.ini; do
        url="$(ini_value "$f" URL)"
        if [[ "$url" != "$DB_URL" ]]; then
            say "error: $f has URL = $url, but dist/login/config/Database.ini has $DB_URL." >&2
            say "       All three services must open the same database." >&2
            exit 1
        fi
    done
    DB_IS_SQLITE=""
    if [[ "$DB_URL" == jdbc:sqlite:* || "$DB_URL" == sqlite:* ]]; then
        DB_IS_SQLITE=1
        if [[ "$LOGIN_MACHINE" != "$GAME_MACHINE" || "$LOGIN_MACHINE" != "$DASHBOARD_MACHINE" ]]; then
            say "error: the services are on more than one machine, but the database is SQLite" >&2
            say "       ($DB_URL): one file on one disk, which they can only share on one machine" >&2
            say "       — SQLite over a network filesystem is not safe. Point URL in" >&2
            say "       both Database.ini files and Dashboard.ini at PostgreSQL first" >&2
            say "       (docs/DATABASE.md)." >&2
            exit 1
        fi
    fi
}

# " (same machine as NAME)" when machine A is machine B.
same_note() {
    [[ "$1" == "$2" ]] && printf '  (same machine as %s)' "$3"
    return 0
}

deploy_print_topology() {
    echo "==> Topology"
    echo "    login      $REMOTE_USER@$LOGIN_HOST:$REMOTE_PATH"
    echo "    game       $REMOTE_USER@$GAME_HOST:$REMOTE_PATH$(same_note "$GAME_MACHINE" "$LOGIN_MACHINE" login)"
    local note
    note="$(same_note "$DASHBOARD_MACHINE" "$GAME_MACHINE" game)"
    [[ -z "$note" ]] && note="$(same_note "$DASHBOARD_MACHINE" "$LOGIN_MACHINE" login)"
    echo "    dashboard  $REMOTE_USER@$DASHBOARD_HOST:$REMOTE_PATH$note"
    echo "    game -> login link    $GS_LINK_ADDRESS:$LOGIN_LINK_PORT"
    echo "    dashboard -> login    $LOGIN_CHANNEL_ADDRESS:$LOGIN_MONITOR_PORT (monitor), $LOGIN_CHANNEL_ADDRESS:$LOGIN_STATUS_PORT (status)"
    echo "    dashboard -> game     $GAME_CHANNEL_ADDRESS:$GAME_MONITOR_PORT (monitor)"
}

# --- Database password ----------------------------------------------------------
# A PostgreSQL password does not go in an .ini (they are committed). It comes
# from DATABASE_PASSWORD in deploy.env and reaches the servers as
# L2_DATABASE_PASSWORD (commons::db::PASSWORD_ENV), from a chmod-600 file the
# units load. Written on every deploy — empty when unset — so a removed
# password does not linger.
DATABASE_ENV_FILE_NAME=database.env

# `deploy_database_env HOST` writes $REMOTE_PATH/database.env on HOST.
deploy_database_env() {
    local host="$1" tmp
    case "${DATABASE_PASSWORD:-}" in
        *"'"*)
            say "error: DATABASE_PASSWORD contains a single quote, which the env-file writer cannot escape." >&2
            exit 1
            ;;
    esac
    tmp="$DEPLOY_TMP/$DATABASE_ENV_FILE_NAME"
    (umask 077 && : >"$tmp")
    if [[ -n "${DATABASE_PASSWORD:-}" ]]; then
        printf "L2_DATABASE_PASSWORD='%s'\n" "$DATABASE_PASSWORD" >"$tmp"
    fi
    on "$host" touch "$REMOTE_PATH/$DATABASE_ENV_FILE_NAME"
    on "$host" chmod 600 "$REMOTE_PATH/$DATABASE_ENV_FILE_NAME"
    push "$host" --chmod=600 "$tmp" "$REMOTE_PATH/$DATABASE_ENV_FILE_NAME" >/dev/null
    rm -f "$tmp"
}
