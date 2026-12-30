#!/usr/bin/env bash
# What a deploy in CI lets the public see (deploy-output.sh). Deploys nothing and
# connects to nothing.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

failed=0
fail() {
    echo "FAILED: $1" >&2
    failed=1
}

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# A deploy in small: the values of deploy.env, a step, output of a program, and
# an error that names the host.
run() {
    env "$@" bash -c '
        set -euo pipefail
        source ./deploy-output.sh
        deploy_output_start "$0"
        REMOTE_HOST=game.example.net REMOTE_USER=operator REMOTE_PATH=/home/operator/app
        LOGIN_HOST=$REMOTE_HOST SERVICE_USER=l2
        say "==> Starting l2-gameserver on $REMOTE_USER@$LOGIN_HOST:$REMOTE_PATH"
        echo "detail: player Bob from 198.51.100.7"
        sh -c "echo journal line; echo journal error >&2"
        say "error: no answer from 198.51.100.7, mail admin@example.org" >&2
        say "step was: $DEPLOY_STEP"' "$tmp/output.log" 2>&1
}

public="$(run GITHUB_ACTIONS=true)"
expected='==> Starting l2-gameserver on <REMOTE_USER>@<REMOTE_HOST>:<REMOTE_PATH>
error: no answer from <address>, mail <address>
step was: Starting l2-gameserver on <REMOTE_USER>@<REMOTE_HOST>:<REMOTE_PATH>'
[[ "$public" == "$expected" ]] || fail "the public output is:
$public"
for private in "player Bob" "journal line" "journal error" "game.example.net"; do
    grep -qF "$private" "$tmp/output.log" || fail "the full output lacks: $private"
done

terminal="$(run GITHUB_ACTIONS=)"
for text in "operator@game.example.net:/home/operator/app" "player Bob" "journal error"; do
    [[ "$terminal" == *"$text"* ]] || fail "a workstation does not show: $text"
done

# Each script that has the secrets starts the private output.
for start in 'deploy-lib.sh' 'deploy-web.sh'; do
    grep -q '^ *deploy_output_start ' "$start" || fail "$start does not call deploy_output_start"
done

# Settings that are no credentials may be variables in GitHub. Credentials may
# not: it prints the values of variables with every step.
for name in REMOTE_HOST LOGIN_HOST GAME_HOST DASHBOARD_HOST LOGIN_PRIVATE_ADDRESS \
    GAME_PRIVATE_ADDRESS REMOTE_USER REMOTE_PATH SSH_KNOWN_HOSTS SERVICE_USER SSH_PORT \
    DASHBOARD_SMTP_HOST DASHBOARD_SMTP_USERNAME CLOUDFLARE_ACCOUNT_ID; do
    grep -qF "$name: \${{ vars.$name || secrets.$name }}" .github/workflows/deploy.yml ||
        fail "deploy.yml ignores the variable $name"
done
if grep -nE 'vars\.[A-Z_]*(PASSWORD|SECRET|TOKEN|WEBHOOK|SSH_KEY)' .github/workflows/deploy.yml; then
    fail "deploy.yml takes a credential from a variable"
fi

[[ "$failed" == 0 ]] && echo "deploy output: ok"
exit "$failed"
