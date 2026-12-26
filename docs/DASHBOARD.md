# Dashboard

The website at battlecrab.com and the API behind it: registration, sign-in,
game accounts, the character list, and an admin panel. The API is
`crates/dashboard_api` (Rust, axum); the site is `web/dashboard` (React, built
with Bun).

Code comments cite the section numbers here, so they do not change; a missing
number is a section that was removed. To run it see [RUNNING.md](RUNNING.md);
for email and CORS setup see the
[API's README](../crates/dashboard_api/README.md). Metrics, log search, the
client list and IP bans are in [MONITORING.md](MONITORING.md).

---

## 3. Three hard constraints

### 3.1 The password hash is the game's

The game client signs in against `accounts.password`, which is
`Base64(SHA1(password))`. The dashboard must write exactly that, through
`commons::crypt::hash_password`, or the player cannot enter the game.

### 3.2 Never write characters

An online character lives in the game server's memory and is saved from there.
Anything the website wrote to `characters` or `items` would be overwritten by
the next save, or bring old values back. **They are read-only here, for admins
too.**

### 3.3 Keep writes small and rare

SQLite allows one writer at a time, and the game server is usually it. The
dashboard writes single rows, only when a user acts. Metrics go to its own file,
`metrics.db`.

---

## 4. Architecture

```
  browser ──► website (static)  ──►  dashboard_api  ──►  game database
                                          │
                                          └──►  status and monitor channels
                                                of the login and game servers
```

An account made on the website is the same row the login server reads, so it
works in the game at once. The dashboard can be down or restarted without
touching the game.

---

## 5. Accounts and sessions

### 5.2 One password hash, and what it costs

Website and game share one unsalted SHA-1 hash. If the database leaks, passwords
can be cracked quickly. These protections are therefore required:

- rate limits on sign-in, per address and per account;
- a minimum password length;
- HTTPS only, and passwords are never logged;
- one error message for "no such account" and "wrong password".

### 5.3 Sessions are signed cookies

There is no session table. The cookie holds the account and an expiry date, and
is signed with `DASHBOARD_SESSION_SECRET` and the account's current password
hash. So:

- changing the password signs the account out everywhere;
- banning an account ends its sessions at the next request;
- changing the secret signs everyone out, so keep it the same across restarts;
- signing out only clears the cookie in that browser.

The cookie is HTTP-only, `SameSite=Lax`, and `Secure` when `PublicBaseUrl` is
HTTPS. Every changing request must also carry `X-Requested-With` (`csrf.rs`).

### 5.4 Email links are signed tokens

Password reset and email verification links are signed with the same secret and
expire. A reset link also carries a signature over the current password hash, so
it works once: using it changes the hash.
"Forgot password" always gives the same answer, so it does not reveal who has an
account.

### 5.5 What it may write

- **`accounts`:** new rows, `password`, `is_verified`, and `accessLevel` only
  within the limits of §16.2. The login server owns the other columns.
- **`ip_bans`:** from the admin's Audit page.
- **Nothing else** in the game database.

Two people registering the same name is settled by the unique index, not by
checking first.

### 5.6 What must never leave the API

The player API never returns password hashes, `accessLevel`, IP addresses, or
other accounts' characters. Queries list their columns; never `SELECT *`. The
admin API returns more, but never password hashes.

---

## 6. API

Everything is under `/api/v1`, JSON both ways. Errors look like
`{"error": {"code": "...", "message": "..."}}`.

| Method | Path | Sign-in | Purpose |
|---|---|---|---|
| `POST` | `/auth/register` | no | Create a master account |
| `POST` | `/auth/login`, `/auth/logout` | no | Start or end a session |
| `GET` | `/auth/me` | yes | The current account |
| `POST` | `/auth/resend-verification` | yes | Send the verification email again |
| `POST` | `/auth/forgot-password`, `/auth/reset-password` | no | Reset a password |
| `POST` | `/account/password` | yes | Change the password |
| `GET` | `/account/email/verify` | link | Confirm the address |
| `GET`, `POST` | `/account/game-accounts` | yes | List or create game accounts |
| `GET` | `/account/characters` | yes | The account's characters |
| `GET` | `/account/characters/{name}/items` | yes | A character's items |
| `GET` | `/server/status` | no | Online or offline, player count |
| `GET` | `/health` | no | Health check |

Admin routes are in §16.3.

---

## 9. Serving

In production the site is at `https://battlecrab.com` and the API at
`https://api.battlecrab.com`, behind a Cloudflare Tunnel. CORS allows
`battlecrab.com` and its subdomains over HTTPS, matched label by label, so
`evilbattlecrab.com` is refused.

A release build of the API also contains the website and can serve both from one
port. A debug build reads it from `web/dashboard/dist`.

With SQLite the dashboard must run on the same machine as the servers. With
PostgreSQL it need not.

---

## 10. Configuration

Settings are in `dist/game/config/Dashboard.ini`, explained there. Any key can be
overridden with `DIST_GAME_CONFIG_DASHBOARD_<KEY>`.

- **Secrets are never in the file,** because it is committed. The session
  secret, the SMTP settings, the Turnstile secret and the alert webhook come only
  from environment variables; the deploy scripts take them from `deploy.env`.
- **The server refuses to start** if the database file or its tables are missing,
  and names the full path it tried.
- **Quote values with single quotes** in a systemd `EnvironmentFile`. Without
  them a `#` cuts the value short.

---

## 15. Master accounts and game accounts

A person signs in to the website with an **email address** and can own several
game accounts. Both are rows in `accounts`:

| | `login` | `email` | `is_verified` |
|---|---|---|---|
| **Master account** (website) | `NULL` | the address, unique among masters | `0` or `1` |
| **Game account** (game client) | the login name | its master's address | `NULL` |

- **The shared address is the only record of ownership.** It always comes from
  the session, never from the request.
- **A master account cannot enter the game,** because the login server looks
  accounts up by `login`.
- **A game account cannot sign in to the website.** The lookup requires
  `login IS NULL`; without that, a leaked game password would open the owner's
  dashboard.

### 15.5 Verification

An unverified account can sign in, so that someone whose email bounced can ask
for another. It cannot create game accounts until the address is confirmed.

The address cannot be changed: it is the identity, the login and the link to the
game accounts. A token that names two addresses is refused.

### 15.6 Creating game accounts

The master must be verified and under the `MaxGameAccounts` limit (5). The check
and the insert share one transaction, so two requests at once cannot both get
through. A login name that is taken is refused, never updated.

### 15.7 Not possible

- A player cannot reset a game account's password on the website; an admin can.
- Game accounts cannot be renamed or deleted, because their characters would be
  left without an owner.

---

## 16. Admin panel

Open to accounts whose `accessLevel` is at least `AdminAccessLevel` (100). Every
admin request checks this again, so a demotion takes effect at once. The website
hides the pages from everyone else, but the server is what refuses them.

### 16.2 The safety rules

1. **Never upward.** An admin can set an access level to 0 or below (unban, ban),
   never above. Promoting someone takes direct database access. The one
   exception is an admin's own new game account, which gets the admin's own
   level.
2. **Never sideways.** An admin cannot change an account at their own level or
   higher, themselves included.
3. **No resetting a master's password.** That would take over the whole identity.
   The owner uses the email link.

### 16.3 Routes

Under `/api/v1/admin`:

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/accounts` | Search masters by address or game login; sort and page |
| `GET` | `/accounts/{email}` | One master with game accounts and characters |
| `POST` | `/accounts/{email}/verify` | Confirm an address by hand |
| `POST` | `/accounts/{email}/access-level` | Ban or unban on the website |
| `GET`, `POST` | `/game-accounts` | Search all game accounts, or create one for yourself |
| `POST` | `/game-accounts/{login}/access-level` | Ban or unban in the game |
| `POST` | `/game-accounts/{login}/password` | Reset a game password |
| | `/monitor`, `/logs`, `/ip-bans` | See [MONITORING.md](MONITORING.md) |

### 16.5 Audit

Every change is logged with the admin, the target and the action. There is no
audit table: the log is the only record.

---

## 17. Bot protection — Cloudflare Turnstile

Registering, asking for a password reset and guessing passwords are cheap for a bot and costly for
the server, so all three are behind Cloudflare Turnstile.

### 17.1 Where the captcha applies

| Endpoint | Policy |
| --- | --- |
| `POST /auth/register` | Token always required. Verified **before** the 5/hour IP limiter, so a fumbled widget doesn't burn the budget; tokens are single-use at siteverify, so this order is not a limiter bypass. |
| `POST /auth/forgot-password` | Token always required, then a new per-IP limiter (5/hour, `state.forgot_limiter`). Both gates run before the account lookup, so the always-202 non-enumeration contract (§5.4) is untouched. |
| `POST /auth/login` | **Conditional.** The happy path never touches Turnstile. Once the per-IP/per-account limiter rejects, a missing token answers `429 captcha_required` (the SPA's cue to render the widget) and a valid single-use token buys exactly that one attempt past the limiter. With the verifier *disabled*, the limiter stays a hard 429 — a missing env var must never become a bypass. |

Error codes: `captcha_required` (429) and `captcha_failed` (403), mirrored in the SPA's
`ApiErrorCode`. Verification **fails closed**: an unreachable/erroring siteverify maps to
`captcha_failed`, never to a pass.

### 17.2 Server side (`turnstile.rs`)

`TurnstileVerifier` mirrors the `Mailer` contract: built from config, disabled when
`DASHBOARD_TURNSTILE_SECRET` is unset (every check passes, `main` warns at boot), which is what
keeps local dev and the whole test suite offline. Enabled, it POSTs
`secret`/`response`/`remoteip` to `challenges.cloudflare.com/turnstile/v0/siteverify` (reqwest,
rustls — same zigbuild constraint as lettre) with a 5s timeout. Secret-side error codes
(`invalid-input-secret`, …) log at `error!`; user-side ones (`invalid-input-response`,
`timeout-or-duplicate`) at `debug!`.

The *site* key is public and never reaches the server: it is baked into the SPA at build time as
`__TURNSTILE_SITE_KEY__` (same bare-identifier define as `__API_BASE__`), defaulting to
Cloudflare's always-passing test key `1x00000000000000000000AA` — coherent with the disabled
backend in dev. Both deploy scripts pass `TURNSTILE_SITE_KEY` into the build and grep the output
for it, so a silent substitution failure (shipping the test key to production) fails the deploy.

### 17.3 Client identity behind the tunnel (`client_ip`)

Production runs behind a Cloudflare Tunnel (§9), so the TCP peer is always `127.0.0.1`.
`routes::client_ip` therefore trusts `CF-Connecting-IP` **only when the peer is loopback** (only
cloudflared can reach the loopback bind; a directly exposed instance keeps ignoring spoofable
headers), falling back to the TCP peer. Every rate limit and Turnstile's `remoteip` use it.

### 17.4 Frontend

`components/Captcha.tsx` wraps `@marsidev/react-turnstile` (theme-wired, flexible size). Register and forgot-password render it always and gate submit on the token; login renders
it only after `captcha_required` arrives. Every failed mutation resets the widget — tokens are
single-use, so a kept token could only fail again as `timeout-or-duplicate`. Playwright suites
stub the Cloudflare loader (`tests/turnstile-stub.ts`); `tests/captcha.test.ts` drives the three
contracts end to end in a real browser.

### 17.5 Ops

Create the widget once: Cloudflare dashboard → Turnstile → Add widget, hostname `battlecrab.com`,
mode Managed. The secret goes into `deploy.env` as `DASHBOARD_TURNSTILE_SECRET` (lands in the
chmod-600 EnvironmentFile), the site key as `TURNSTILE_SITE_KEY` (both deploy scripts). Deploying
without them keeps working — captcha disabled, loud warnings at deploy and boot.
