# Flood / abuse protection

The anti-abuse layers this server runs, and the one gap left open.

The website has its own: passwords and sessions in [DASHBOARD.md](DASHBOARD.md)
§5, admin limits in §16.2, bot protection in §17. The servers' internal channels
have no password; the address they listen on protects them
([MONITORING.md](MONITORING.md) §4).

## Players' connections

Login and game traffic goes over TLS 1.3 only (`commons::tls`): X25519, an
Ed25519 server key, AES-128-GCM or ChaCha20. It takes the place of the
original's RSA, Blowfish and XOR, which hid nothing from anyone on the way. A client
without TLS is disconnected, and there is no setting that turns it off.

- **The client knows the server by its key**, not by a certificate authority:
  [RUNNING.md](RUNNING.md#the-tls-key).
- **The handshake has 5 seconds.** Until it is through, the game thread does not
  hear of the connection, but it does count for the limits per address.
- **No early data and no resumed sessions**, so nothing can be replayed.
- **What it does not stop**: a player who changes their own client. What a client
  sends is checked as before.

The link between login and game server still uses the original encryption, and
stays on loopback or a private network (below).

## The game server port

A game server registers with the login server on port 9014. It is then sent
players, and may ban accounts and set their access level, so:

- **The port listens on loopback or a private address only.** The login server
  does not start with anything else in `LoginHostname`.
- **`AcceptNewGameServer` is off.** Only a server in the `gameservers` table with
  the matching key gets in. A new database needs it on for one start:
  [RUNNING.md](RUNNING.md#4-start-the-servers).
- **`dist/game/config/hexid.txt` is that key.** Whoever has it and reaches the
  port can register as the game server.

## The host

The servers run as a user without `sudo`, which can write its own data but not
the programs or the config, in a systemd sandbox. Deploys only connect to a host
whose SSH key is known, and build in a job without secrets
([RUNNING.md](RUNNING.md#deploying)).

## Sizes and names from a client

- **A count is checked against the bytes left** before memory is reserved for it.
- **A packet too long for its 16-bit length is logged and not sent.** The length
  would wrap, and the receiver would read the rest as packets of their own.
- **Account names** are at most 64 characters, without control characters, on
  both servers (`commons::crypt::is_account_name`).
- **The login server** reads packets up to 1 KB from a client; a login takes
  a few hundred bytes at most.
- **Html pages** are only read from the datapack's page folders. A path that
  climbs out of them with `..`, starts somewhere else, holds a backslash or is
  no `.htm`/`.html` counts as missing. The check is in `data::htm_cache`, which
  every page goes through.
- **Text in a log line** cannot start a line of its own
  ([LOGGING.md](LOGGING.md#what-a-client-is-allowed-to-write)).
- **The website** reads bodies up to 16 KB, and logs addresses escaped and cut
  short. Its rate limiters hold 50,000 keys each. A full one refuses new keys,
  and never forgets one that is still counting.

## The layers, from the outside in

| Layer | Where | What it stops | Config |
|---|---|---|---|
| Per-IP accept rules | both listeners of both servers | connection floods from one address | `Security.ini` (game), login `Server.ini` |
| Game servers | login `gs_link/` | anyone else registering as a game server | login `Server.ini` |
| Per-connection packet rate | game `connection.rs` | one socket outrunning the 100 ms tick | `Security.ini` |
| Per-connection packet limit | login `client_connection.rs`, `PacketBudget` | one connection keeping the login server busy (20 at once, then two a second; more closes it) | none |
| Failed-login IP ban | login `controller.rs`, onto the IP ban list | password brute force (5 wrong passwords in 15 min → 15 min) | login `Server.ini` |
| Login deadlines | login `context.rs`, `Timeouts` | connections that never log in, and links that never register as a game server (30 s each) | none |
| Authentication deadline | game `game_loop/net/auth_guard.rs` | sockets that connect and never log in (5 s, then dropped; 5 strikes in 10 min → IP ban) | `Security.ini` |
| Outbound queue limit | game `connection.rs` | a client that stops reading while the server keeps queueing for it (closed at 8 MiB) | none, `MAX_QUEUED_BYTES` |
| IP ban list | `ip_bans` table, checked on connect by login `controller.rs` and game `connection.rs` | known-bad addresses; filled by admins, failed logins, game-server temp bans and the authentication deadline; survives restarts | dashboard Audit page |
| Per-action rate limits | game `client/dispatch.rs` | a logged-in client spamming actions | `FloodProtector.ini` |
| Punishments | game `moderation/punishment.rs` | repeat offenders (kick/ban/jail/chat-ban) | `FloodProtector.ini`, `//punishment` |
| Dualbox caps | game | multi-client abuse of events | `Custom/DualboxCheck.ini` |
| Say filter | game `social/chat/` | listed words in any chat line | `General.ini` + `chatfilter.txt` |
| Bot reporting | game `moderation/bot_report.rs` | players reporting suspected bots | `General.ini`, `BotReportPunishments.xml` |

Every ban, placed or lifted, by a GM or automatic, is in the `gmaudit` audit log
([LOGGING.md](LOGGING.md#what-each-category-holds)).

Wrong passwords count per address, never per account: nobody can lock somebody
else out. A login takes back only the failures on its own account, where Java
clears them all, so an account of one's own does not buy more guesses.

Two of the per-action limits are not in the Java server:

- **Chat** (`FloodProtectorChat*`). Every line on every channel, and friend
  messages, draw on one budget: twelve at once, which is a full macro, then one
  per half second. Java limits only hero voice and world chat, and those limits
  still apply on top. `FloodProtectorGlobalChat*` stays unused while
  `GlobalChat` is `on`, as in Java.
- **Clan entry board** (`FloodProtectorClanSearch*`). Searches, listings and
  applications: ten at once, then one per half second.

A refused request is dropped and the player is told. GMs are exempt.
