#!/usr/bin/env bash
# Builds the SPA and deploys it to Cloudflare as an assets-only Worker.
# CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID come from deploy.env or the
# environment. With DEPLOY_PREBUILT=1 the site is not built.
#
# Wrangler gets the API token, so it and every package under it are pinned in
# web/deploy. To raise it:
# `cd web/deploy && bun add --exact --ignore-scripts wrangler@VERSION`.
#
#   ./deploy-web.sh              build and deploy
#   DRY_RUN=1 ./deploy-web.sh    build and prepare, stop before uploading

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# shellcheck source=deploy-build.sh
source "$SCRIPT_DIR/deploy-build.sh"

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

ENV_FILE="${1:-$SCRIPT_DIR/deploy.env}"
if [[ -f "$ENV_FILE" ]]; then
    # shellcheck disable=SC1090
    source "$ENV_FILE"
fi

# Token: the "Edit Cloudflare Workers" template, scoped to this account and
# battlecrab.com only.
CLOUDFLARE_API_TOKEN="${CLOUDFLARE_API_TOKEN:-}"

CLOUDFLARE_ACCOUNT_ID="${CLOUDFLARE_ACCOUNT_ID:-}"

# Must match the Worker's name in the Cloudflare dashboard.
CF_WORKER_NAME="${CF_WORKER_NAME:-battlecrab}"

# At least 2025-04-01, or navigation requests are not served from the assets.
CF_COMPATIBILITY_DATE="${CF_COMPATIBILITY_DATE:-2025-04-01}"

# Must be absolute, and that API must list this site in AllowedOrigins.
API_BASE_URL="${API_BASE_URL:-https://api.battlecrab.com/api/v1}"

# Must be the widget whose secret the API has. Empty gives Cloudflare's test key,
# which works only while the API's captcha is off.
TURNSTILE_SITE_KEY="${TURNSTILE_SITE_KEY:-}"

wrangler() {
    (cd "$SCRIPT_DIR/web/deploy" && bun x --no-install wrangler "$@")
}
DIST="web/dashboard/dist"

say "==> Cloudflare Worker: $CF_WORKER_NAME"
say "==> API base baked into the bundle: $API_BASE_URL"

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

if deploy_is_prebuilt "$DIST/index.html"; then
    check_site "$API_BASE_URL" "$TURNSTILE_SITE_KEY" "$DIST"
else
    build_site "$API_BASE_URL" "$TURNSTILE_SITE_KEY"
fi
if [[ -z "$TURNSTILE_SITE_KEY" ]]; then
    say "    WARNING: TURNSTILE_SITE_KEY is unset — the bundle carries Cloudflare's TEST"
    say "    site key. If the API has its captcha enabled, register/reset will fail."
fi

# No _redirects file: it is evaluated before the assets and could shadow them.

say "==> Prepared $DIST ($(find "$DIST" -type f | wc -l | tr -d ' ') files)"

# A config file because not_found_handling has no CLI flag.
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

# Exported only here, so no build or install step above sees them.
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
