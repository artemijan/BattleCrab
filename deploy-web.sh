#!/usr/bin/env bash
# Builds the dashboard SPA and deploys it to Cloudflare Workers with wrangler.
#
# Deploys as an "assets-only" Worker (no server code): wrangler uploads dist/
# and Cloudflare serves it. In the dashboard this is Workers & Pages ->
# battlecrab.
#
# This is the FRONTEND half of the deployment. The API is deployed separately by
# deploy-dashboard.sh, to the game server box. They are independent: the SPA is
# static and served by Cloudflare, and it calls the API cross-origin at
# $API_BASE_URL.
#
# This script is committed and holds no secrets: the Cloudflare API token and
# account ID come from deploy.env (gitignored — see deploy.env.example) or the
# environment.
#
# Requires Bun (https://bun.sh). Wrangler gets the API token, so its version and
# every package under it are pinned in web/deploy (package.json, bun.lock). To
# raise it: `cd web/deploy && bun add --exact --ignore-scripts wrangler@VERSION`.
#
# With DEPLOY_PREBUILT=1 the site is not built: web/dashboard/dist is there
# already, from deploy-build.sh.
#
#   ./deploy-web.sh              build and deploy
#   DRY_RUN=1 ./deploy-web.sh    build and prepare, stop before uploading

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# shellcheck source=deploy-build.sh
source "$SCRIPT_DIR/deploy-build.sh"

# In CI only `say` is public (deploy-output.sh). A failed run then prints the
# lines of the rest that name an error.
DEPLOY_TMP="$(mktemp -d)"
deploy_web_on_exit() {
    local status=$? errors
    if [[ -n "$DEPLOY_LOG" && "$status" != 0 ]]; then
        errors="$(grep -i 'error' "$DEPLOY_LOG" | tail -n 20 || true)"
        say "error: the deploy stopped with status $status at this step: $DEPLOY_STEP"
        deploy_redact "$errors" >&3
    fi
    rm -rf "$DEPLOY_TMP"
}
trap deploy_web_on_exit EXIT
deploy_output_start "$DEPLOY_TMP/output.log"

# Shares deploy.env with deploy-dashboard.sh — that is where TURNSTILE_SITE_KEY
# lives, and the two halves MUST agree: this script bakes the site key into the
# SPA, deploy-dashboard.sh gives the API the matching secret. Building the site
# without it ships Cloudflare's always-passing TEST key, whose tokens the real
# secret then rejects — every register/reset 403s as captcha_failed.
ENV_FILE="${1:-$SCRIPT_DIR/deploy.env}"
if [[ -f "$ENV_FILE" ]]; then
    # shellcheck disable=SC1090
    source "$ENV_FILE"
fi

# --- Cloudflare credentials ---------------------------------------------------
# Create a token at https://dash.cloudflare.com/profile/api-tokens ->
# "Create Custom Token", then pick the **Edit Cloudflare Workers** template.
# That is what Cloudflare's own CI guide specifies for `wrangler deploy`.
#
# It grants (account-scoped unless noted):
#   Workers Scripts           Edit    upload the Worker + its static assets
#   Workers KV Storage        Edit    wrangler stages the asset manifest
#   Workers R2 Storage        Edit    included by the template; unused here
#   Workers Tail              Read    `wrangler tail` live logs
#   Account Settings          Read    resolve the account
#   User -> Memberships       Read    identify the calling user
#   Zone -> Workers Routes    Edit    needed only for a custom domain/route
#
# Scope it to this one account (and, for the zone part, just battlecrab.com).
# If you never attach a custom domain from the CLI, the zone permission can be
# dropped — the domain can be attached once in the dashboard instead.
#
# Set both in deploy.env (or export them in your shell before running).
CLOUDFLARE_API_TOKEN="${CLOUDFLARE_API_TOKEN:-}"

# Account ID is on the right-hand side of any Cloudflare dashboard page.
CLOUDFLARE_ACCOUNT_ID="${CLOUDFLARE_ACCOUNT_ID:-}"

# The Worker name — must match the service in the dashboard.
CF_WORKER_NAME="${CF_WORKER_NAME:-battlecrab}"

# Pins Workers runtime behaviour. Must be >= 2025-04-01 for navigation requests
# to be served from static assets without invoking a Worker script.
CF_COMPATIBILITY_DATE="${CF_COMPATIBILITY_DATE:-2025-04-01}"

# --- Build settings -----------------------------------------------------------
# Baked into the bundle at build time. Must be absolute: the API lives on a
# different origin from the site, so a relative path would resolve to the
# Cloudflare host and 404.
#
# Whatever host this points at must list this site's origin in the API's
# AllowedOrigins, or the browser will block every call.
API_BASE_URL="${API_BASE_URL:-https://api.battlecrab.com/api/v1}"

# Turnstile *site* key (public), baked into the bundle like API_BASE_URL. Must
# be the widget whose SECRET the API was deployed with (deploy-dashboard.sh).
# Left empty, the build falls back to Cloudflare's always-passing TEST key —
# fine only while the API has the captcha disabled too.
TURNSTILE_SITE_KEY="${TURNSTILE_SITE_KEY:-}"

wrangler() {
    (cd "$SCRIPT_DIR/web/deploy" && bun x --no-install wrangler "$@")
}
DIST="web/dashboard/dist"

say "==> Cloudflare Worker: $CF_WORKER_NAME"
say "==> API base baked into the bundle: $API_BASE_URL"

# --- Preconditions ------------------------------------------------------------
if ! command -v bun >/dev/null 2>&1; then
    say "error: bun not found. Install from https://bun.sh" >&2
    exit 1
fi

if [[ -z "$CLOUDFLARE_API_TOKEN" ]]; then
    say "error: CLOUDFLARE_API_TOKEN is not set. Put it in $ENV_FILE (or export it)," >&2
    say "       created from the 'Edit Cloudflare Workers' template." >&2
    exit 1
fi
if [[ -z "$CLOUDFLARE_ACCOUNT_ID" ]]; then
    say "error: CLOUDFLARE_ACCOUNT_ID is not set. Put it in $ENV_FILE (find it on any" >&2
    say "       Cloudflare dashboard page)." >&2
    exit 1
fi

# --- Build --------------------------------------------------------------------
if deploy_is_prebuilt "$DIST/index.html"; then
    check_site "$API_BASE_URL" "$TURNSTILE_SITE_KEY" "$DIST"
else
    build_site "$API_BASE_URL" "$TURNSTILE_SITE_KEY"
fi
if [[ -z "$TURNSTILE_SITE_KEY" ]]; then
    say "    WARNING: TURNSTILE_SITE_KEY is unset — the bundle carries Cloudflare's TEST"
    say "    site key. If the API has its captcha enabled, register/reset will fail."
fi

# --- Routing and headers ------------------------------------------------------
# NOTE: no _redirects file. SPA routing is handled by
# assets.not_found_handling=single-page-application in the wrangler config
# below, which is the documented mechanism for Workers Static Assets. A
# catch-all `/* /index.html 200` rewrite here would be redundant and risks
# shadowing real asset paths, since redirects are evaluated before assets.

# The security headers and cache times are in $DIST/_headers, which the site's
# build writes (web/dashboard/security-headers.ts) and Cloudflare reads.

say "==> Prepared $DIST ($(find "$DIST" -type f | wc -l | tr -d ' ') files)"

# --- Wrangler config ----------------------------------------------------------
# Generated into a temp dir rather than committed, so this gitignored script
# stays the single source of deployment truth and no stray wrangler.jsonc shows
# up in `git status`. `assets.directory` is absolute because the config no
# longer sits next to dist/.
#
# not_found_handling=single-page-application is what makes client-side routes
# (/account, /reset-password?token=...) serve index.html instead of 404ing.
# There is no CLI flag for it — it only exists in the config file.
WRANGLER_CONFIG="$DEPLOY_TMP/wrangler.json"

cat >"$WRANGLER_CONFIG" <<EOF
{
  "name": "$CF_WORKER_NAME",
  "compatibility_date": "$CF_COMPATIBILITY_DATE",
  "assets": {
    "directory": "$SCRIPT_DIR/$DIST",
    "not_found_handling": "single-page-application"
  }
}
EOF

say "==> Installing the pinned wrangler"
(cd web/deploy && bun install --frozen-lockfile --ignore-scripts)

if [[ -n "${DRY_RUN:-}" ]]; then
    say "==> DRY_RUN — building and validating without uploading"
    wrangler deploy --config "$WRANGLER_CONFIG" --dry-run
    say "==> DRY_RUN complete; nothing was uploaded."
    exit 0
fi

# --- Deploy -------------------------------------------------------------------
# Exported only here: no build or install step above needs them.
export CLOUDFLARE_API_TOKEN CLOUDFLARE_ACCOUNT_ID
say "==> Deploying to Cloudflare Workers"
wrangler deploy --config "$WRANGLER_CONFIG"

echo
say "==> Done."
echo "    Service: https://dash.cloudflare.com/$CLOUDFLARE_ACCOUNT_ID/workers/services/view/$CF_WORKER_NAME/production"
echo
echo "    If the custom domain is not attached yet, add it once under"
echo "    Workers & Pages -> $CF_WORKER_NAME -> Settings -> Domains & Routes."
echo "    The API only accepts browser origins under battlecrab.com, so the"
echo "    *.workers.dev URL will be blocked by CORS until the real domain is live."
