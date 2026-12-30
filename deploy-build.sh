#!/usr/bin/env bash
# Builds everything the deploy scripts ship, and needs none of the deploy
# secrets to do it.
#
# On a workstation the deploy scripts source this file and call the function
# they need. CI runs it on its own, in a job without secrets: compilers, build
# scripts and npm packages are other people's code. The deploy jobs then unpack
# the archive and run the deploy scripts with DEPLOY_PREBUILT=1.
#
#   ./deploy-build.sh ARCHIVE    build all, and pack it into ARCHIVE (tar)
#
# Read from the environment, all of it public:
#   TARGET_TRIPLE        Rust target of the hosts (default x86_64-unknown-linux-gnu)
#   API_BASE_URL         baked into the site (default https://api.battlecrab.com/api/v1)
#   TURNSTILE_SITE_KEY   baked into the site; unset gives Cloudflare's test key

# shellcheck shell=bash
# shellcheck source=deploy-output.sh
source "$(dirname "${BASH_SOURCE[0]}")/deploy-output.sh"

# Whether the files were built by an earlier job. Any argument is a file that
# must be there then.
deploy_is_prebuilt() {
    [[ -n "${DEPLOY_PREBUILT:-}" ]] || return 1
    local f
    for f in "$@"; do
        if [[ ! -f "$f" ]]; then
            say "error: DEPLOY_PREBUILT is set, but $f is missing." >&2
            say "       Unpack the archive of deploy-build.sh here first." >&2
            exit 1
        fi
    done
}

deploy_require_zigbuild() {
    if ! command -v cargo-zigbuild >/dev/null 2>&1; then
        say "error: cargo-zigbuild not found. Install with: cargo install cargo-zigbuild && brew install zig" >&2
        exit 1
    fi
    if ! rustup target list --installed | grep -qx "$1"; then
        say "error: rustup target $1 not installed. Run: rustup target add $1" >&2
        exit 1
    fi
}

# `build_binaries TRIPLE PACKAGE...`: release binaries in target/TRIPLE/release.
build_binaries() {
    local triple="$1" package packages=()
    shift
    deploy_require_zigbuild "$triple"
    for package in "$@"; do
        packages+=(-p "$package")
    done
    say "==> Building $* for $triple (release)"
    cargo zigbuild --release --locked --target "$triple" "${packages[@]}"
}

# `build_site API_BASE_URL TURNSTILE_SITE_KEY`: the SPA in web/dashboard/dist.
build_site() {
    local api_base_url="$1" site_key="$2" dist=web/dashboard/dist
    if ! command -v bun >/dev/null 2>&1; then
        say "error: bun not found. Install from https://bun.sh" >&2
        exit 1
    fi
    say "==> Building the site (API base: $api_base_url)"
    (
        cd web/dashboard
        bun install --frozen-lockfile
        API_BASE_URL="$api_base_url" TURNSTILE_SITE_KEY="$site_key" bun run build
    )
    check_site "$api_base_url" "$site_key" "$dist"
}

# The substitution failing is silent and nasty: the bundle looks fine but every
# request goes to the site's own origin instead of the API. Same for the
# captcha: a missed substitution ships the test key, and the production API
# rejects every register/reset as captcha_failed.
check_site() {
    local api_base_url="$1" site_key="$2" dist="$3"
    if [[ ! -f "$dist/index.html" ]]; then
        say "error: $dist/index.html missing after build" >&2
        exit 1
    fi
    if ! grep -qrF "$api_base_url" "$dist"/*.js; then
        say "error: the built site does not contain $api_base_url, and would call its" >&2
        say "       own origin instead of the API." >&2
        exit 1
    fi
    # For both servers of the site: see web/dashboard/security-headers.ts.
    if ! grep -q "Content-Security-Policy: .*sha256-" "$dist/_headers" 2>/dev/null; then
        say "error: $dist/_headers is missing or has no Content-Security-Policy." >&2
        exit 1
    fi
    if [[ -n "$site_key" ]] && ! grep -qrF "$site_key" "$dist"/*.js; then
        say "error: the built site does not contain the Turnstile site key, and would" >&2
        say "       ship Cloudflare's always-passing TEST key. In CI, TURNSTILE_SITE_KEY has" >&2
        say "       to be a variable of the repository: the build job does not see those" >&2
        say "       of the 'production' environment." >&2
        exit 1
    fi
}

deploy_build_main() {
    local archive="${1:?usage: deploy-build.sh ARCHIVE}"
    local triple="${TARGET_TRIPLE:-x86_64-unknown-linux-gnu}"
    # The site first: dashboard_api embeds it.
    build_site "${API_BASE_URL:-https://api.battlecrab.com/api/v1}" "${TURNSTILE_SITE_KEY:-}"
    build_binaries "$triple" loginserver gameserver migration dashboard_api
    tar -cf "$archive" web/dashboard/dist \
        "target/$triple/release/"{loginserver,gameserver,l2r-migrate,dashboard_api}
    say "==> Packed $archive"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    set -euo pipefail
    cd "$(dirname "${BASH_SOURCE[0]}")"
    deploy_build_main "$@"
fi
