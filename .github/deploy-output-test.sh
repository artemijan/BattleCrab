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

[[ -n "$(find "$tmp/output.log" -perm 0600)" ]] || fail "other users can read the full output"

# `redacts TEXT EXPECTED NAME=VALUE...`: how TEXT is printed with these settings.
redacts() {
    local text="$1" expected="$2" printed
    shift 2
    printed="$(env "$@" bash -c 'source ./deploy-output.sh; deploy_redact "$0"' "$text")"
    [[ "$printed" == "$expected" ]] || fail "\"$text\" is printed as \"$printed\""
}
redacts "no answer on port 2222" "no answer on port <SSH_PORT>" SSH_PORT=2222
redacts "cannot open postgres://db.example.net/l2" "cannot open <DB_URL>" \
    DB_URL=postgres://db.example.net/l2
redacts "no answer from 2001:db8::7" "no answer from <address>" DB_URL=
redacts "published https://site.operator.workers.dev/" "published https://<address>/" DB_URL=
# One or two characters would match inside other words, three do not stay.
redacts "port 22 of 2200, user abc" "port 22 of 2200, user <SERVICE_USER>" \
    SSH_PORT=22 SERVICE_USER=abc

terminal="$(run GITHUB_ACTIONS=)"
for text in "operator@game.example.net:/home/operator/app" "player Bob" "journal error"; do
    [[ "$terminal" == *"$text"* ]] || fail "a workstation does not show: $text"
done

# Each script that has the secrets starts the private output.
for start in 'deploy-lib.sh' 'deploy-web.sh'; do
    grep -q '^ *deploy_output_start ' "$start" || fail "$start does not call deploy_output_start"
done

# Settings that are no credentials may be variables in GitHub: every one that
# deploy_redact hides and deploy.yml reads. Credentials may not: GitHub prints
# the values of variables with every step.
names="$(sed 's/\\$//' deploy-output.sh | sed -n '/for name in /,/; do$/p' |
    tr -s ' ;' '\n\n' | grep -E '^[A-Z_]+$')"
[[ "$names" == *REMOTE_HOST*SERVICE_USER* ]] || fail "deploy_redact's list of names was not found"
for name in $names; do
    only_secret="$(grep -F "secrets.$name }}" .github/workflows/deploy.yml |
        grep -vF "vars.$name || secrets.$name }}" || true)"
    [[ -z "$only_secret" ]] || fail "deploy.yml ignores the variable $name"
done
if grep -nE 'vars\.[A-Z_]*(PASSWORD|SECRET|TOKEN|WEBHOOK|SSH_KEY)' .github/workflows/deploy.yml; then
    fail "deploy.yml takes a credential from a variable"
fi

[[ "$failed" == 0 ]] && echo "deploy output: ok"
exit "$failed"
