#!/usr/bin/env bash
# Deploys dashboard_api to DASHBOARD_HOST. The site itself is deployed by
# deploy-web.sh. Settings come from deploy.env, or the file given as $1.
# REMOTE_USER needs passwordless sudo. With DEPLOY_PREBUILT=1 nothing is built.
#
# Needs: cargo install cargo-zigbuild && brew install zig
#        rustup target add <target-triple>
#        Bun (https://bun.sh)
#
# The API listens on plain HTTP on loopback; a Cloudflare Tunnel (with
# CLOUDFLARE_TUNNEL_TOKEN set) serves it as https://api.battlecrab.com. The
# session cookie is only marked Secure when PublicBaseUrl is https://.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# shellcheck source=deploy-lib.sh
source "$SCRIPT_DIR/deploy-lib.sh"
# shellcheck source=deploy-build.sh
source "$SCRIPT_DIR/deploy-build.sh"
deploy_load_env "${1:-}"

# Written into the remote Dashboard.ini on every deploy.
DASHBOARD_PORT="${DASHBOARD_PORT:-8080}"
DASHBOARD_PUBLIC_URL="${DASHBOARD_PUBLIC_URL:-https://api.battlecrab.com}"
DASHBOARD_SITE_URL="${DASHBOARD_SITE_URL:-https://battlecrab.com}"
DASHBOARD_ALLOWED_ORIGINS="${DASHBOARD_ALLOWED_ORIGINS:-battlecrab.com}"
# Must be absolute: the API is on a different origin from the site.
DASHBOARD_API_BASE_URL="${DASHBOARD_API_BASE_URL:-${DASHBOARD_PUBLIC_URL}/api/v1}"

# Never default it or put it in Dashboard.ini: both files are committed.
# Changing it ends every session and every outstanding password-reset link.
# Generate with:  openssl rand -hex 32
DASHBOARD_SESSION_SECRET="${DASHBOARD_SESSION_SECRET:-}"

# Outside dist/, so no rsync of the deploy scripts can reach it.
DASHBOARD_ENV_FILE="${DASHBOARD_ENV_FILE:-$REMOTE_PATH/dashboard.env}"

# Amazon SES. The username and password are SES *SMTP credentials*, not AWS
# access keys, and the host starts with `email-smtp.`, not `smtp.`.
# DASHBOARD_SMTP_HOST=off deploys without email.
DASHBOARD_SMTP_HOST="${DASHBOARD_SMTP_HOST:-}"
DASHBOARD_SMTP_PORT="${DASHBOARD_SMTP_PORT:-587}"
DASHBOARD_SMTP_FROM="${DASHBOARD_SMTP_FROM:-BattleCrab <no-reply@battlecrab.com>}"
DASHBOARD_SMTP_USERNAME="${DASHBOARD_SMTP_USERNAME:-}"
DASHBOARD_SMTP_PASSWORD="${DASHBOARD_SMTP_PASSWORD:-}"

# Turnstile captcha: hostname battlecrab.com, mode Managed. A secret of `off`
# deploys without it. The site key is public.
DASHBOARD_TURNSTILE_SECRET="${DASHBOARD_TURNSTILE_SECRET:-}"
DASHBOARD_ALERT_WEBHOOK="${DASHBOARD_ALERT_WEBHOOK:-}"
TURNSTILE_SITE_KEY="${TURNSTILE_SITE_KEY:-}"

# Create the tunnel once in Cloudflare: Zero Trust -> Networks -> Tunnels ->
# Cloudflared, with the Public Hostname api.battlecrab.com -> HTTP ->
# localhost:8080. Delete any proxied A record for that name first.
#
# Pinned by checksum because cloudflared terminates TLS for every sign-in. Take
# the version and both digests from
# https://github.com/cloudflare/cloudflared/releases
CLOUDFLARED_VERSION=2026.12.2
CLOUDFLARED_SHA256_AMD64=a260a36f2ca67f64f71c8cdfda0e1c7a5c8bc32c6da0bb186f4a3e4481a11ac9
CLOUDFLARED_SHA256_ARM64=4965447dd47f3a30d3a98cc6b2f17e3bdacf2576d7a987a934b38986397caa33

# Empty skips the tunnel setup.
CLOUDFLARE_TUNNEL_TOKEN="${CLOUDFLARE_TUNNEL_TOKEN:-}"

# 0.0.0.0 exposes the plain HTTP port to the internet.
DASHBOARD_BIND_ADDRESS="${DASHBOARD_BIND_ADDRESS:-127.0.0.1}"

deploy_resolve_topology
deploy_print_topology
say "==> API $DASHBOARD_PUBLIC_URL (port $DASHBOARD_PORT)  site $DASHBOARD_SITE_URL"

if [[ -f "$SCRIPT_DIR/deploy.sh" ]] && ! grep -q "config/Dashboard.ini" "$SCRIPT_DIR/deploy.sh"; then
    echo
    echo "    WARNING: deploy.sh syncs dist/game/ without excluding config/Dashboard.ini."
    echo "    Running it will overwrite the remote dashboard config. Add this to"
    echo "    deploy.sh's dist/game rsync, next to the other --exclude lines:"
    echo
    echo "        --exclude='config/Dashboard.ini' \\"
    echo
fi

if [[ ${#DASHBOARD_SESSION_SECRET} -lt 32 ]]; then
    say "error: DASHBOARD_SESSION_SECRET is ${#DASHBOARD_SESSION_SECRET} chars; dashboard_api requires at least 32 and will refuse to boot." >&2
    say "       Generate one with: openssl rand -hex 32" >&2
    exit 1
fi

# `require_or_off SWITCH NAME...`: every NAME is set, or SWITCH is "off".
require_or_off() {
    local switch="$1" name
    shift
    [[ "${!switch}" != off ]] || return 0
    for name in "$@"; do
        if [[ -z "${!name}" ]]; then
            say "error: $name is not set. Set it in $ENV_FILE, or $switch=off to deploy without." >&2
            exit 1
        fi
    done
}
require_or_off DASHBOARD_TURNSTILE_SECRET DASHBOARD_TURNSTILE_SECRET
require_or_off DASHBOARD_SMTP_HOST DASHBOARD_SMTP_HOST DASHBOARD_SMTP_USERNAME DASHBOARD_SMTP_PASSWORD

deploy_require_rsync "$DASHBOARD_HOST"
deploy_service_user "$DASHBOARD_HOST"

# The dashboard shares the database and the logs of the servers on its machine,
# which deploy.sh must have moved to SERVICE_USER first.
for service in "$LOGIN_MACHINE:$LOGIN_HOST:l2-loginserver" "$GAME_MACHINE:$GAME_HOST:l2-gameserver"; do
    IFS=: read -r machine host unit <<<"$service"
    [[ "$machine" == "$DASHBOARD_MACHINE" ]] || continue
    user="$(deploy_unit_user "$host" "$unit.service")"
    if [[ -n "$user" && "$user" != "$SERVICE_USER" ]]; then
        say "error: $unit still runs as $user, not as $SERVICE_USER. Run ./deploy.sh first." >&2
        exit 1
    fi
done

deploy_resolve_triple "$DASHBOARD_HOST"

# The site is built first: the binary embeds web/dashboard/dist, stale or not.
BIN_DIR="target/$TARGET_TRIPLE/release"
if deploy_is_prebuilt "$BIN_DIR/dashboard_api" web/dashboard/dist/index.html; then
    check_site "$DASHBOARD_API_BASE_URL" "$TURNSTILE_SITE_KEY" web/dashboard/dist
else
    build_site "$DASHBOARD_API_BASE_URL" "$TURNSTILE_SITE_KEY"
    build_binaries "$TARGET_TRIPLE" dashboard_api
fi

say "==> Ensuring remote directories"
on "$DASHBOARD_HOST" mkdir -p "$REMOTE_PATH/dist/game/config" "$REMOTE_PATH/dist/game/log"

if [[ "$DASHBOARD_MACHINE" != "$GAME_MACHINE" ]]; then
    say "==> Syncing dist/game/config and the item data (no game server on this machine)"
    on "$DASHBOARD_HOST" mkdir -p "$REMOTE_PATH/dist/game/data/stats/items"
    push "$DASHBOARD_HOST" \
        --exclude='Dashboard.ini' --exclude='ipconfig.xml' \
        dist/game/config/ "$REMOTE_PATH/dist/game/config/"
    push "$DASHBOARD_HOST" --delete \
        dist/game/data/stats/items/ "$REMOTE_PATH/dist/game/data/stats/items/"
fi

# Safe while the service runs: rsync renames over the file.
say "==> Syncing dashboard_api"
push "$DASHBOARD_HOST" "$BIN_DIR/dashboard_api" "$REMOTE_PATH/"

# Secrets go to a chmod-600 env file, never into Dashboard.ini, which is
# world-readable on the box.
say "==> Writing session secret to $DASHBOARD_ENV_FILE"
# Locked down before writing, so the value is never readable by others.
on "$DASHBOARD_HOST" touch "$DASHBOARD_ENV_FILE"
on "$DASHBOARD_HOST" chmod 600 "$DASHBOARD_ENV_FILE"
# Built locally and copied whole: secrets on a remote command line show in `ps`.
# Values are single-quoted: systemd cuts an unquoted value at '#'.
say "==> Writing $DASHBOARD_ENV_FILE (session secret + SMTP)"

TMP_ENV="$DEPLOY_TMP/dashboard.env"
(umask 077 && : >"$TMP_ENV")

env_line() {
    case "$2" in
        *"'"*)
            say "error: $1 contains a single quote, which this writer cannot escape." >&2
            say "       Regenerate the credential without one." >&2
            exit 1
            ;;
    esac
    printf "%s='%s'\n" "$1" "$2" >>"$TMP_ENV"
}

env_line DASHBOARD_SESSION_SECRET "$DASHBOARD_SESSION_SECRET"
if [[ -n "${DATABASE_PASSWORD:-}" ]]; then
    env_line L2_DATABASE_PASSWORD "$DATABASE_PASSWORD"
fi

env_line DASHBOARD_TURNSTILE_SECRET "$DASHBOARD_TURNSTILE_SECRET"
if [[ "$DASHBOARD_TURNSTILE_SECRET" == off ]]; then
    say "    WARNING: the captcha is off. Registration, password reset and throttled"
    say "    logins will not require a Turnstile check."
else
    echo "    captcha ENABLED (Turnstile)"
fi

if [[ -n "$DASHBOARD_ALERT_WEBHOOK" ]]; then
    echo "    alerts ENABLED"
    env_line DASHBOARD_ALERT_WEBHOOK "$DASHBOARD_ALERT_WEBHOOK"
else
    echo "    NOTE: no alerts, DASHBOARD_ALERT_WEBHOOK is unset."
fi

env_line DASHBOARD_SMTP_HOST "$DASHBOARD_SMTP_HOST"
if [[ "$DASHBOARD_SMTP_HOST" == off ]]; then
    say "    WARNING: email is off. Password-reset and verification links will be"
    say "    written to the server log."
else
    echo "    email ENABLED via $DASHBOARD_SMTP_HOST:$DASHBOARD_SMTP_PORT"
    env_line DASHBOARD_SMTP_PORT "$DASHBOARD_SMTP_PORT"
    env_line DASHBOARD_SMTP_FROM "$DASHBOARD_SMTP_FROM"
    env_line DASHBOARD_SMTP_USERNAME "$DASHBOARD_SMTP_USERNAME"
    env_line DASHBOARD_SMTP_PASSWORD "$DASHBOARD_SMTP_PASSWORD"
fi

push "$DASHBOARD_HOST" --chmod=600 "$TMP_ENV" "$DASHBOARD_ENV_FILE"
on "$DASHBOARD_HOST" chmod 600 "$DASHBOARD_ENV_FILE"
rm -f "$TMP_ENV"

if ! on "$DASHBOARD_HOST" test -f "$REMOTE_PATH/dist/game/config/Dashboard.ini"; then
    say "==> No Dashboard.ini on $DASHBOARD_HOST yet, seeding from local template"
    push "$DASHBOARD_HOST" dist/game/config/Dashboard.ini "$REMOTE_PATH/dist/game/config/Dashboard.ini"
fi

say "==> Applying deployment settings to remote Dashboard.ini"
on "$DASHBOARD_HOST" sed -i "s|^BindAddress[[:space:]]*=.*|BindAddress = $DASHBOARD_BIND_ADDRESS|" \
    "$REMOTE_PATH/dist/game/config/Dashboard.ini"
on "$DASHBOARD_HOST" sed -i "s|^Port[[:space:]]*=.*|Port = $DASHBOARD_PORT|" \
    "$REMOTE_PATH/dist/game/config/Dashboard.ini"
on "$DASHBOARD_HOST" sed -i "s|^PublicBaseUrl[[:space:]]*=.*|PublicBaseUrl = $DASHBOARD_PUBLIC_URL|" \
    "$REMOTE_PATH/dist/game/config/Dashboard.ini"
on "$DASHBOARD_HOST" sed -i "s|^SiteBaseUrl[[:space:]]*=.*|SiteBaseUrl = $DASHBOARD_SITE_URL|" \
    "$REMOTE_PATH/dist/game/config/Dashboard.ini"
on "$DASHBOARD_HOST" sed -i "s|^AllowedOrigins[[:space:]]*=.*|AllowedOrigins = $DASHBOARD_ALLOWED_ORIGINS|" \
    "$REMOTE_PATH/dist/game/config/Dashboard.ini"
DASHBOARD_INI="$REMOTE_PATH/dist/game/config/Dashboard.ini"
set_ini "$DASHBOARD_HOST" "$DASHBOARD_INI" MonitorTargets \
    "game_server=$GAME_CHANNEL_ADDRESS:$GAME_MONITOR_PORT,login_server=$LOGIN_CHANNEL_ADDRESS:$LOGIN_MONITOR_PORT"
set_ini "$DASHBOARD_HOST" "$DASHBOARD_INI" StatusChannelAddress "$LOGIN_CHANNEL_ADDRESS:$LOGIN_STATUS_PORT"
# SMTP is set by environment only: the server logs an error for these keys.
on "$DASHBOARD_HOST" sed -i "/^Smtp\(Host\|Port\|From\|Username\|Password\|User\)[[:space:]]*=/d" \
    "$REMOTE_PATH/dist/game/config/Dashboard.ini"

if on "$DASHBOARD_HOST" grep -q '^SessionSecret' "$REMOTE_PATH/dist/game/config/Dashboard.ini" 2>/dev/null; then
    echo "    NOTE: remote Dashboard.ini still contains a SessionSecret key. It is ignored;"
    echo "    remove it, and rotate the value if it was ever committed to git."
fi

if [[ -n "$DB_IS_SQLITE" ]] && ! on "$DASHBOARD_HOST" test -f "$REMOTE_PATH/salvation.db"; then
    echo
    echo "    WARNING: no salvation.db at $REMOTE_PATH."
    echo "    dashboard_api will refuse to start — it must open the SAME database as the"
    echo "    login and game servers. Deploy those first (./deploy.sh)."
    echo
fi

say "==> Installing systemd unit"
# WorkingDirectory is $REMOTE_PATH: the config and database paths are relative
# to it. Never put a secret in the unit, `systemctl cat` shows it. No `append:`
# log: root would open a path in a folder that is SERVICE_USER's.
deploy_install_unit "$DASHBOARD_HOST" l2-dashboard.service <<EOF
[Unit]
Description=L2 Rust Web Dashboard API
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
$(deploy_unit_sandbox)
WorkingDirectory=$REMOTE_PATH
EnvironmentFile=$DASHBOARD_ENV_FILE
ExecStart=$REMOTE_PATH/dashboard_api
Restart=on-failure
RestartSec=5
KillSignal=SIGTERM
TimeoutStopSec=30
StandardOutput=journal
StandardError=journal

[Install]
WantedBy=multi-user.target
EOF

say "==> Restarting l2-dashboard"
on "$DASHBOARD_HOST" sudo systemctl stop l2-dashboard.service
deploy_grant_service "$DASHBOARD_HOST" metrics.db metrics.db-wal metrics.db-shm
if [[ "$DASHBOARD_MACHINE" != "$GAME_MACHINE" ]]; then
    # deploy.sh does this one where the game server runs.
    deploy_grant_service "$DASHBOARD_HOST" dist/game/log
fi
on "$DASHBOARD_HOST" sudo systemctl start l2-dashboard.service

# The service can exit after systemctl reports success, so ask the endpoint.
say "==> Health check"
health_ok=""
for _ in 1 2 3 4 5; do
    sleep 1
    if on "$DASHBOARD_HOST" curl -fsS --max-time 3 "http://127.0.0.1:$DASHBOARD_PORT/api/v1/health" >/dev/null 2>&1; then
        health_ok=1
        break
    fi
done

if [[ -n "$health_ok" ]]; then
    echo "    OK — /api/v1/health responded on port $DASHBOARD_PORT"
else
    say "    FAILED — no response from http://127.0.0.1:$DASHBOARD_PORT/api/v1/health" >&2
    say "    Recent log:" >&2
    on "$DASHBOARD_HOST" sudo journalctl -u l2-dashboard --no-pager --lines=20 >&2 || true
    on "$DASHBOARD_HOST" sudo systemctl --no-pager --lines=10 status l2-dashboard.service >&2 || true
    exit 1
fi

# After the health check: the tunnel only ever points at an API that answers.
if [[ -n "$CLOUDFLARE_TUNNEL_TOKEN" ]]; then
    cf_installed="$(on "$DASHBOARD_HOST" sh -c 'cloudflared --version 2>/dev/null || true' | awk '{ print $3; exit }')"
    if [[ "$cf_installed" != "$CLOUDFLARED_VERSION" ]]; then
        say "==> Installing cloudflared $CLOUDFLARED_VERSION (installed: ${cf_installed:-none})"
        case "$TARGET_TRIPLE" in
            x86_64-*) cf_arch=amd64 cf_sha256="$CLOUDFLARED_SHA256_AMD64" ;;
            aarch64-*) cf_arch=arm64 cf_sha256="$CLOUDFLARED_SHA256_ARM64" ;;
            *)
                say "error: no cloudflared package known for $TARGET_TRIPLE" >&2
                exit 1
                ;;
        esac
        # shellcheck disable=SC2016
        on "$DASHBOARD_HOST" sh -c '
            set -eu
            dir=$(mktemp -d)
            trap "rm -rf \"$dir\"" EXIT
            curl -fsSL -o "$dir/cloudflared.deb" "$1"
            echo "$2  $dir/cloudflared.deb" | sha256sum -c -
            sudo dpkg -i "$dir/cloudflared.deb"' _ \
            "https://github.com/cloudflare/cloudflared/releases/download/$CLOUDFLARED_VERSION/cloudflared-linux-$cf_arch.deb" \
            "$cf_sha256"
    fi

    # Reinstalled so the running tunnel always has the current token.
    say "==> Installing cloudflared service"
    on "$DASHBOARD_HOST" sudo cloudflared service uninstall >/dev/null 2>&1 || true
    # The token goes over stdin, not the command line. cloudflared writes it into
    # its unit, readable by every user, hence the chmod.
    # shellcheck disable=SC2016
    on "$DASHBOARD_HOST" sudo sh -c '
        set -eu
        IFS= read -r token
        cloudflared service install "$token"
        chmod 600 /etc/systemd/system/cloudflared.service' <<<"$CLOUDFLARE_TUNNEL_TOKEN"
    on "$DASHBOARD_HOST" sudo systemctl enable --now cloudflared

    sleep 3
    if on "$DASHBOARD_HOST" systemctl is-active --quiet cloudflared; then
        echo "    cloudflared is running"
    else
        say "    WARNING: cloudflared is not active. Recent log:" >&2
        on "$DASHBOARD_HOST" sudo journalctl -u cloudflared --no-pager --lines=15 >&2 || true
    fi

    # Only a warning: the hostname route is set up outside this script and DNS
    # may lag.
    say "==> Checking $DASHBOARD_PUBLIC_URL from here"
    if curl -fsS --max-time 15 "$DASHBOARD_PUBLIC_URL/api/v1/health" >/dev/null 2>&1; then
        echo "    OK — reachable through Cloudflare"
    else
        code="$(curl -s -o /dev/null -w '%{http_code}' --max-time 15 "$DASHBOARD_PUBLIC_URL/api/v1/health" || echo 000)"
        say "    Not reachable yet (HTTP $code)."
        case "$code" in
            521) echo "    521 = Cloudflare cannot reach the origin. Check the tunnel's Public Hostname" ;;
            530) echo "    530 = tunnel not connected, or hostname not routed to this tunnel" ;;
            000) echo "    No response — DNS may not have propagated yet" ;;
        esac
        echo "    Confirm in the dashboard: Zero Trust -> Networks -> Tunnels -> Public Hostname"
        echo "      api.battlecrab.com -> HTTP -> localhost:$DASHBOARD_PORT"
    fi
else
    echo
    echo "    NOTE: CLOUDFLARE_TUNNEL_TOKEN is not set, so no tunnel was configured."
    echo "    Cloudflare connects to origins on port 443, never $DASHBOARD_PORT, so"
    echo "    https://api.battlecrab.com will return 521 until either a tunnel or a"
    echo "    reverse proxy fronts this service. See the header of this script."
    echo
fi

say "==> Status"
on "$DASHBOARD_HOST" sudo systemctl --no-pager --lines=5 status l2-dashboard.service || true

say "==> Done. Logs: $REMOTE_PATH/dist/game/log/dashboard_api.json (startup and panics: journalctl -u l2-dashboard)"
echo "    Listening on $DASHBOARD_BIND_ADDRESS:$DASHBOARD_PORT"
if [[ -n "$CLOUDFLARE_TUNNEL_TOKEN" ]]; then
    echo "    Exposed publicly by cloudflared at $DASHBOARD_PUBLIC_URL"
else
    echo "    NOT exposed publicly — no tunnel or reverse proxy is configured."
fi
