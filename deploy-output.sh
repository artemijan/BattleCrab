# What a deploy prints. Sourced by the other deploy scripts, never run.
#
# On a workstation everything goes to the terminal. In GitHub Actions the log of
# a public repository can be read by anyone, and much of the output is about the
# server: host and user names, paths, addresses, the services' own logs. There:
#
#   say TEXT    is printed, with the values of deploy.env replaced by their names
#   the rest    goes to a file: `echo`, and all output of ssh, rsync, wrangler, …
#
# So a line is private unless it is written with `say`. Use it for the steps
# ("==> ...") and for errors. deploy.sh and deploy-dashboard.sh keep the file on
# the server (deploy_keep_log in deploy-lib.sh); deploy-web.sh prints its errors.

# shellcheck shell=bash

# Set by deploy_output_start.
DEPLOY_LOG=""
# The last step announced, for the message of a deploy that stops.
DEPLOY_STEP="reading the settings"

# `deploy_output_start FILE`: from here on, and only in GitHub Actions, just
# `say` is public and the rest goes to FILE.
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

# `deploy_redact TEXT` prints TEXT without what describes the server. Paths come
# first: one may contain the user's name. Values of one or two characters stay,
# they would match inside other words.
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
