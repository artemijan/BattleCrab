# Sourced, never run.
#
# GitHub Actions logs of a public repository are readable by anyone and the
# output describes the server. There a line is private unless written with
# `say`, which replaces the values of deploy.env by their names.

# shellcheck shell=bash

DEPLOY_LOG=""
DEPLOY_STEP="reading the settings"

deploy_output_start() {
    [[ -n "${GITHUB_ACTIONS:-}" ]] || return 0
    DEPLOY_LOG="$1"
    (umask 077 && : >"$DEPLOY_LOG")
    exec 3>&1 >>"$DEPLOY_LOG" 2>&1
}

say() {
    if [[ "$*" == "==> "* ]]; then
        DEPLOY_STEP="${*#==> }"
    fi
    if [[ -n "$DEPLOY_LOG" ]]; then
        deploy_redact "$*" >&3
    fi
    printf '%s\n' "$*"
}

# REMOTE_PATH comes first: it may contain the user's name. Values of one or two
# characters stay, they would match inside other words.
deploy_redact() {
    local text="$1" name value
    for name in REMOTE_PATH REMOTE_HOST LOGIN_HOST GAME_HOST DASHBOARD_HOST \
        LOGIN_PRIVATE_ADDRESS GAME_PRIVATE_ADDRESS SSH_PORT DB_URL \
        DASHBOARD_SMTP_HOST DASHBOARD_SMTP_USERNAME CLOUDFLARE_ACCOUNT_ID \
        REMOTE_USER SERVICE_USER; do
        value="${!name:-}"
        if ((${#value} > 2)); then
            text="${text//"$value"/<$name>}"
        fi
    done
    printf '%s\n' "$text" | sed -E \
        -e 's/([0-9A-Fa-f]{1,4}:){3,7}[0-9A-Fa-f]{1,4}|([0-9A-Fa-f]{1,4}:){1,7}(:[0-9A-Fa-f]{1,4}){1,7}|([0-9A-Fa-f]{1,4}:){1,7}:|::[0-9A-Fa-f]{1,4}(:[0-9A-Fa-f]{1,4})*/<address>/g' \
        -e 's/([0-9]{1,3}\.){3}[0-9]{1,3}/<address>/g' \
        -e 's/[[:alnum:]._%+-]+@[[:alnum:]-]+\.[[:alnum:].-]+/<address>/g' \
        -e 's/[[:alnum:].-]+\.workers\.dev/<address>/g'
}
