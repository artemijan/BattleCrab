#!/usr/bin/env bash
# Builds and deploys dashboard_api to DASHBOARD_HOST (default REMOTE_HOST, the
# same host as deploy.sh), as a systemd service (start-on-boot, graceful SIGTERM
# with a 30s grace period, stdout/stderr in the journal).
#
# This is the BACKEND half only. The site itself is deployed separately by
# deploy-web.sh, to Cloudflare Pages — no frontend files are copied to this
# server. The SPA is still *built* here because a release build embeds it into
# the binary (rust-embed), so api.battlecrab.com keeps serving a working copy as
# a fallback; the canonical site is the Cloudflare one.
#
# Shares deploy.env and deploy-lib.sh with deploy.sh — the same hosts, REMOTE_USER
# / REMOTE_PATH / SSH_* / TARGET_TRIPLE, and the same topology: MonitorTargets
# and StatusChannelAddress are written from where the servers run, loopback
# when they share this machine, their private address when they don't. On a
# machine without the game server, the slice of dist/game the dashboard reads
# (config/, data/stats/items/) is synced too. This script is committed and
# holds no secrets; every credential comes from deploy.env (gitignored — see
# deploy.env.example). See the DASHBOARD_* block below for the extra variables.
#
# Cross-compilation uses cargo-zigbuild (https://github.com/rust-cross/cargo-zigbuild):
#   cargo install cargo-zigbuild && brew install zig
#   rustup target add <target-triple>
# The frontend build needs Bun: https://bun.sh
#
# With DEPLOY_PREBUILT=1 nothing is built: the site and the binary are there
# already, from deploy-build.sh. CI does this, to build without the secrets.
#
# The remote user needs passwordless sudo, as for deploy.sh. The service itself
# runs as SERVICE_USER, who has none (deploy-lib.sh, "Service user").
#
# HOW IT IS EXPOSED: the API listens on plain HTTP, bound to loopback by
# default. Cloudflare Tunnel (cloudflared, configured below when
# CLOUDFLARE_TUNNEL_TOKEN is set) forwards https://api.battlecrab.com to it, so
# there is no inbound port to open and no TLS certificate on the box. Browsers
# still reach the API over HTTPS, which matters: the session cookie is only
# marked Secure when PublicBaseUrl is an https:// URL.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# shellcheck source=deploy-lib.sh
source "$SCRIPT_DIR/deploy-lib.sh"
# shellcheck source=deploy-build.sh
source "$SCRIPT_DIR/deploy-build.sh"
deploy_load_env "${1:-}"

# --- Dashboard settings (all overridable from deploy.env) ---------------------
# These are written into the remote Dashboard.ini on every deploy, so the
# deployed config always matches what the SPA was built against.
DASHBOARD_PORT="${DASHBOARD_PORT:-8080}"
DASHBOARD_PUBLIC_URL="${DASHBOARD_PUBLIC_URL:-https://api.battlecrab.com}"
DASHBOARD_SITE_URL="${DASHBOARD_SITE_URL:-https://battlecrab.com}"
DASHBOARD_ALLOWED_ORIGINS="${DASHBOARD_ALLOWED_ORIGINS:-battlecrab.com}"
# Baked into the SPA bundle at build time; must be an absolute URL because the
# API is on a different origin from the site.
DASHBOARD_API_BASE_URL="${DASHBOARD_API_BASE_URL:-${DASHBOARD_PUBLIC_URL}/api/v1}"

# ---session signing key ------------------------------------------------------
# dashboard_api reads this from the environment ONLY. It is deliberately not a
# key in Dashboard.ini, because that file is committed to the repository — a
# secret there would end up in git history and in every clone. For the same
# reason it is NOT defaulted here: this script is committed too, so the value
# must come from deploy.env.
#
# Every deploy must install the SAME value: changing it invalidates every
# session and every outstanding password-reset link. Rotating it is therefore
# the intended "log everyone out" switch: replace the value in deploy.env and
# redeploy. Generate with:  openssl rand -hex 32
DASHBOARD_SESSION_SECRET="${DASHBOARD_SESSION_SECRET:-}"

# Where the secret lands on the server, read by the systemd unit. Kept outside
# dist/ so no rsync in either deploy script can reach it.
DASHBOARD_ENV_FILE="${DASHBOARD_ENV_FILE:-$REMOTE_PATH/dashboard.env}"

# --- Email (Amazon SES) -------------------------------------------------------
# Powers password-reset and email-verification links. DASHBOARD_SMTP_HOST=off
# deploys without email; the API then logs the links instead of sending them. A
# value that is only missing stops the deploy, and the API itself.
#
# The username/password are SES *SMTP credentials* (SES console -> SMTP
# settings -> Create SMTP credentials), NOT AWS access keys — SES derives the
# SMTP password from a secret access key, and pasting the access key itself is
# the usual reason authentication fails.
#
# They are secrets, so they come from deploy.env and go to the chmod-600 env
# file on the server, never into Dashboard.ini (which is committed).
#
# Endpoint is `email-smtp.`, not `smtp.`. Port 587 uses STARTTLS.
DASHBOARD_SMTP_HOST="${DASHBOARD_SMTP_HOST:-}"
DASHBOARD_SMTP_PORT="${DASHBOARD_SMTP_PORT:-587}"
DASHBOARD_SMTP_FROM="${DASHBOARD_SMTP_FROM:-BattleCrab <no-reply@battlecrab.com>}"
DASHBOARD_SMTP_USERNAME="${DASHBOARD_SMTP_USERNAME:-}"
DASHBOARD_SMTP_PASSWORD="${DASHBOARD_SMTP_PASSWORD:-}"

# --- Turnstile captcha --------------------------------------------------------
# Protects register / forgot-password / throttled logins. Create the widget at
# Cloudflare dashboard -> Turnstile -> Add widget (hostname battlecrab.com,
# mode Managed), then set both values in deploy.env (preferred) or here.
#
# The SECRET goes to the chmod-600 env file, environment-only like the session
# secret. `off` deploys without a captcha; empty stops the deploy, and the API
# itself. The SITE key is public and is baked into the SPA bundle at build time.
DASHBOARD_TURNSTILE_SECRET="${DASHBOARD_TURNSTILE_SECRET:-}"
DASHBOARD_ALERT_WEBHOOK="${DASHBOARD_ALERT_WEBHOOK:-}"
TURNSTILE_SITE_KEY="${TURNSTILE_SITE_KEY:-}"

# --- Cloudflare Tunnel --------------------------------------------------------
# Cloudflare's proxy connects to an origin on 443 (or 80 in Flexible mode) and
# NEVER on 8080 — which is why a plain listener on 8080 shows up as a 521
# "web server is down" no matter how healthy the process is.
#
# A tunnel closes that gap without opening any inbound port: cloudflared dials
# OUT to Cloudflare and forwards api.battlecrab.com to 127.0.0.1:$DASHBOARD_PORT.
# No certificate to install or renew, and nothing on the box is reachable from
# the internet directly.
#
# Create it once in the dashboard:
#   Zero Trust -> Networks -> Tunnels -> Create a tunnel -> Cloudflared
#   Copy the token, then add a Public Hostname:
#       api.battlecrab.com  ->  HTTP  ->  localhost:8080
#
# Adding the public hostname creates the DNS record for you. If a proxied A
# record for api.battlecrab.com already exists, delete it first — the tunnel
# needs its own CNAME and the dashboard will refuse to overwrite a conflict.
#
# The cloudflared package, by version and checksum: it terminates TLS for every
# sign-in. To raise it, take the version and both digests from the release page,
# https://github.com/cloudflare/cloudflared/releases
CLOUDFLARED_VERSION=2026.12.2
CLOUDFLARED_SHA256_AMD64=a260a36f2ca67f64f71c8cdfda0e1c7a5c8bc32c6da0bb186f4a3e4481a11ac9
CLOUDFLARED_SHA256_ARM64=4965447dd47f3a30d3a98cc6b2f17e3bdacf2576d7a987a934b38986397caa33

# Put the token in deploy.env. Leave empty to skip tunnel setup entirely.
CLOUDFLARE_TUNNEL_TOKEN="${CLOUDFLARE_TUNNEL_TOKEN:-}"

# With a tunnel in front, the API should listen on loopback only: cloudflared
# reaches it locally, and nothing else can. Set to 0.0.0.0 only if you
# deliberately want the port exposed on the host's public interface.
DASHBOARD_BIND_ADDRESS="${DASHBOARD_BIND_ADDRESS:-127.0.0.1}"

deploy_resolve_topology
deploy_print_topology
say "==> API $DASHBOARD_PUBLIC_URL (port $DASHBOARD_PORT)  site $DASHBOARD_SITE_URL"

# --- Guard: deploy.sh must not clobber Dashboard.ini --------------------------
# deploy.sh rsyncs all of dist/game/. Dashboard.ini lives there, and while it no
# longer holds any secret, overwriting it would still reset the deployed
# PublicBaseUrl / SiteBaseUrl / AllowedOrigins to the repo defaults.
if [[ -f "$SCRIPT_DIR/deploy.sh" ]] && ! grep -q "config/Dashboard.ini" "$SCRIPT_DIR/deploy.sh"; then
    echo
    echo "    WARNING: deploy.sh syncs dist/game/ without excluding config/Dashboard.ini."
    echo "    Running it will overwrite the remote dashboard config. Add this to"
    echo "    deploy.sh's dist/game rsync, next to the other --exclude lines:"
    echo
    echo "        --exclude='config/Dashboard.ini' \\"
    echo
fi

# --- Local prerequisites ------------------------------------------------------
# Fail before doing any work, rather than after a five-minute build.
if [[ ${#DASHBOARD_SESSION_SECRET} -lt 32 ]]; then
    say "error: DASHBOARD_SESSION_SECRET is ${#DASHBOARD_SESSION_SECRET} chars; dashboard_api requires at least 32 and will refuse to boot." >&2
    say "       Generate one with: openssl rand -hex 32" >&2
    exit 1
fi

# `require_or_off SWITCH NAME...`: every NAME is set, or SWITCH is "off". The API
# refuses to start otherwise (App::check_services).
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

# --- Remote prerequisites -----------------------------------------------------
deploy_require_rsync "$DASHBOARD_HOST"
deploy_service_user "$DASHBOARD_HOST"

# The dashboard shares the database and the log folder with the servers on its
# machine. Until deploy.sh has moved those to SERVICE_USER, it could not use them.
for service in "$LOGIN_MACHINE:$LOGIN_HOST:l2-loginserver" "$GAME_MACHINE:$GAME_HOST:l2-gameserver"; do
    IFS=: read -r machine host unit <<<"$service"
    [[ "$machine" == "$DASHBOARD_MACHINE" ]] || continue
    user="$(deploy_unit_user "$host" "$unit.service")"
    if [[ -n "$user" && "$user" != "$SERVICE_USER" ]]; then
        say "error: $unit still runs as $user, not as $SERVICE_USER. Run ./deploy.sh first." >&2
        exit 1
    fi
done

# --- Resolve target triple ----------------------------------------------------
deploy_resolve_triple "$DASHBOARD_HOST"

# --- Build --------------------------------------------------------------------
# The site is not deployed from here (deploy-web.sh ships it to Cloudflare), but
# a release build embeds web/dashboard/dist into the binary via rust-embed, and
# dist/ is gitignored: without building it first, the binary would embed whatever
# stale bundle was lying around, or none.
BIN_DIR="target/$TARGET_TRIPLE/release"
if deploy_is_prebuilt "$BIN_DIR/dashboard_api" web/dashboard/dist/index.html; then
    check_site "$DASHBOARD_API_BASE_URL" "$TURNSTILE_SITE_KEY" web/dashboard/dist
else
    build_site "$DASHBOARD_API_BASE_URL" "$TURNSTILE_SITE_KEY"
    build_binaries "$TARGET_TRIPLE" dashboard_api
fi

# --- Remote layout ------------------------------------------------------------
say "==> Ensuring remote directories"
on "$DASHBOARD_HOST" mkdir -p "$REMOTE_PATH/dist/game/config" "$REMOTE_PATH/dist/game/log"

# On the game server's machine, deploy.sh has synced dist/game already. Anywhere
# else, sync what the dashboard reads of it: its config (Dashboard.ini excepted,
# which is seeded below and then kept) and the item XML its catalog is built
# from — not the rest of the datapack, which is over a gigabyte.
if [[ "$DASHBOARD_MACHINE" != "$GAME_MACHINE" ]]; then
    say "==> Syncing dist/game/config and the item data (no game server on this machine)"
    on "$DASHBOARD_HOST" mkdir -p "$REMOTE_PATH/dist/game/data/stats/items"
    push "$DASHBOARD_HOST" \
        --exclude='Dashboard.ini' --exclude='ipconfig.xml' \
        dist/game/config/ "$REMOTE_PATH/dist/game/config/"
    push "$DASHBOARD_HOST" --delete \
        dist/game/data/stats/items/ "$REMOTE_PATH/dist/game/data/stats/items/"
fi

# --- Sync binary --------------------------------------------------------------
# rsync's temp-file-then-rename means the running service keeps executing the
# old (now-unlinked) inode until it is restarted below — safe to sync live.
say "==> Syncing dashboard_api"
push "$DASHBOARD_HOST" "$BIN_DIR/dashboard_api" "$REMOTE_PATH/"

# --- Session secret -----------------------------------------------------------
# Written to a chmod-600 env file loaded by the systemd unit — never into
# Dashboard.ini, which is committed and world-readable on the box.
say "==> Writing session secret to $DASHBOARD_ENV_FILE"
# Create and lock down the file *before* writing, so the value is never even
# briefly readable by other users on the host.
on "$DASHBOARD_HOST" touch "$DASHBOARD_ENV_FILE"
on "$DASHBOARD_HOST" chmod 600 "$DASHBOARD_ENV_FILE"
# Single-quoted on the remote side so values cannot be word-split or
# glob-expanded by the remote shell. Written in one shot (> then >>) so the
# file is never left half-populated if the connection drops mid-way.
# The whole env file is built locally and copied in one shot. Two reasons:
#
#   * Values are single-quoted. systemd's EnvironmentFile parser treats an
#     unquoted '#' as starting a comment, so a secret containing one would be
#     silently TRUNCATED — the service then starts, reports email as enabled,
#     and fails SMTP auth with no clue why.
#   * Building it here avoids pushing secrets through a remote shell command
#     line, where they would be visible in `ps` for the life of the call.
#
# ALL SMTP settings live here now, not in Dashboard.ini. The ini keys were
# removed because `sed "s|^SmtpHost.*|...|"` against a remote file that lacked
# the key changed nothing and still exited 0, so the deploy claimed success
# while email stayed disabled.
say "==> Writing $DASHBOARD_ENV_FILE (session secret + SMTP)"

TMP_ENV="$DEPLOY_TMP/dashboard.env"
(umask 077 && : >"$TMP_ENV")

env_line() {
    # A single quote in a value would break the quoting; refuse rather than
    # write a file that silently means something else.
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

# --- Config -------------------------------------------------------------------
# Seed the file only if absent, then force the deployment-specific keys.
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
# Where the servers' channels are, from the topology: written every deploy, so
# moving a server to another machine needs no hand edit here.
DASHBOARD_INI="$REMOTE_PATH/dist/game/config/Dashboard.ini"
set_ini "$DASHBOARD_HOST" "$DASHBOARD_INI" MonitorTargets \
    "game_server=$GAME_CHANNEL_ADDRESS:$GAME_MONITOR_PORT,login_server=$LOGIN_CHANNEL_ADDRESS:$LOGIN_MONITOR_PORT"
set_ini "$DASHBOARD_HOST" "$DASHBOARD_INI" StatusChannelAddress "$LOGIN_CHANNEL_ADDRESS:$LOGIN_STATUS_PORT"
# No Smtp* seds: SMTP is environment-only now (written to $DASHBOARD_ENV_FILE
# above). Strip any stale keys a previously deployed ini still carries, so the
# server stops logging "it is IGNORED" errors about them.
on "$DASHBOARD_HOST" sed -i "/^Smtp\(Host\|Port\|From\|Username\|Password\|User\)[[:space:]]*=/d" \
    "$REMOTE_PATH/dist/game/config/Dashboard.ini"

# Belt and braces: the server ignores a SessionSecret key in the ini, but its
# presence means one may have been committed at some point.
if on "$DASHBOARD_HOST" grep -q '^SessionSecret' "$REMOTE_PATH/dist/game/config/Dashboard.ini" 2>/dev/null; then
    echo "    NOTE: remote Dashboard.ini still contains a SessionSecret key. It is ignored;"
    echo "    remove it, and rotate the value if it was ever committed to git."
fi

# The dashboard opens the same SQLite file as the login/game servers and will
# refuse to start if it is missing, rather than creating an empty one.
if [[ -n "$DB_IS_SQLITE" ]] && ! on "$DASHBOARD_HOST" test -f "$REMOTE_PATH/salvation.db"; then
    echo
    echo "    WARNING: no salvation.db at $REMOTE_PATH."
    echo "    dashboard_api will refuse to start — it must open the SAME database as the"
    echo "    login and game servers. Deploy those first (./deploy.sh)."
    echo
fi

# --- systemd unit -------------------------------------------------------------
say "==> Installing systemd unit"
# WorkingDirectory is $REMOTE_PATH, not dist/game: the config path
# (dist/game/config/Dashboard.ini) and the default database path
# (salvation.db) are both resolved relative to the working directory.
#
# EnvironmentFile supplies DASHBOARD_SESSION_SECRET. Note the unit file itself
# stays free of the secret, so `systemctl cat` and /etc/systemd/system do not
# expose it; systemd reads the file as root, so SERVICE_USER need not.
#
# Output goes to the journal. The service writes its own rotating log files, and
# `append:` has root open a path in a folder that is SERVICE_USER's.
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

# --- Restart ------------------------------------------------------------------
say "==> Restarting l2-dashboard"
on "$DASHBOARD_HOST" sudo systemctl stop l2-dashboard.service
deploy_grant_service "$DASHBOARD_HOST" metrics.db metrics.db-wal metrics.db-shm
if [[ "$DASHBOARD_MACHINE" != "$GAME_MACHINE" ]]; then
    # deploy.sh does this one where the game server runs.
    deploy_grant_service "$DASHBOARD_HOST" dist/game/log
fi
on "$DASHBOARD_HOST" sudo systemctl start l2-dashboard.service

# --- Health check -------------------------------------------------------------
# The service can exit *after* systemctl returns success (bad config, missing
# database, missing secret), so check the endpoint rather than trusting restart.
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

# --- Cloudflare Tunnel --------------------------------------------------------
# Installed after the health check, so the tunnel is only ever pointed at an
# API that is already answering locally.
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

    # Reinstall rather than reuse: the token is the whole configuration, and
    # this is the only way to guarantee the running tunnel matches the token in
    # this script. The uninstall is a no-op on a first deploy.
    say "==> Installing cloudflared service"
    on "$DASHBOARD_HOST" sudo cloudflared service uninstall >/dev/null 2>&1 || true
    # The token goes over stdin, not in the ssh command line. cloudflared then
    # writes it into its unit, which it leaves readable for every user.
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

    # End-to-end check through Cloudflare. Warn rather than fail: the public
    # hostname route is configured in the dashboard, not by this script, and
    # DNS may not have propagated yet.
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
