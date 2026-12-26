# Flood / abuse protection

The anti-abuse layers this server runs, and the one gap left open.

The website has its own: passwords and sessions in [DASHBOARD.md](DASHBOARD.md)
§5, admin limits in §16.2, bot protection in §17. The servers' internal channels
have no password; the address they listen on protects them
([MONITORING.md](MONITORING.md) §4).

## The layers, from the outside in

| Layer | Where | What it stops | Config |
|---|---|---|---|
| Per-IP accept rules | both listeners of both servers | connection floods from one address | `Security.ini` (game), login `Server.ini` |
| Per-connection packet rate | game `connection.rs` | one socket outrunning the 100 ms tick | `Security.ini` |
| Failed-login IP ban | login `controller.rs`, onto the IP ban list | password brute force (5 tries → 15 min) | login `Server.ini` |
| Authentication deadline | game `game_loop/net/auth_guard.rs` | sockets that connect and never log in (5 s, then dropped; 5 strikes in 10 min → IP ban) | `Security.ini` |
| IP ban list | `ip_bans` table, checked on connect by login `controller.rs` and game `connection.rs` | known-bad addresses; filled by admins, failed logins, game-server temp bans and the authentication deadline; survives restarts | dashboard Audit page |
| Per-action rate limits | game `client/dispatch.rs` | a logged-in client spamming actions | `FloodProtector.ini` |
| Punishments | game `moderation/punishment.rs` | repeat offenders (kick/ban/jail/chat-ban) | `FloodProtector.ini`, `//punishment` |
| Dualbox caps | game | multi-client abuse of events | `Custom/DualboxCheck.ini` |
| Say filter | game `social/chat/` | listed words in any chat line | `General.ini` + `chatfilter.txt` |
| Bot reporting | game `moderation/bot_report.rs` | players reporting suspected bots | `General.ini`, `BotReportPunishments.xml` |

One known hole remains, inherited from Java and deliberate:

- **No chat rate limiting.** `FloodProtectorGlobalChatInterval = 5` ships in
  `FloodProtector.ini`, but Java never calls `canUseGlobalChat()` — the slot is
  dead in the reference implementation, so it is unconsumed here too. Wiring
  `Say2` to it is an extension, not a port. This is the gap that matters most
  for gold-seller spam: the say filter rewrites *words*, and bot reporting is
  player-driven and slow, so neither of them throttles a spammer.
