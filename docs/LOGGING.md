# Logging, audit and metrics

Three different questions, three different mechanisms. Most logging pain comes
from answering all three with one pipeline, so this document starts with the
split and only then gets to configuration.

| Question | Mechanism | Droppable? | Kept |
|---|---|---|---|
| *What happened to this player?* | Diagnostic log — `commons::logging` | **Yes, on purpose** | 14 days |
| *What did this account do, months ago?* | Audit records — `commons::audit` | **Never** | 180 days |
| *How is the server doing right now?* | Metrics — `commons::metrics`, charted on the dashboard | n/a | 7 days (dashboard store) |

## Why diagnostics are allowed to drop

The game thread must never pay a `write(2)` for a log line. Every file layer
writes through `tracing_appender::non_blocking`: the line is formatted on the
calling thread, then handed to a bounded channel drained by a dedicated writer
thread. When that channel fills — which is exactly when the server is busiest —
the line is **dropped** rather than parking the caller.

That is the intended trade. A load spike should cost log fidelity, not tick
budget. The alternative is a server that stutters precisely when it is under
pressure.

Because silent loss is invisible by construction, a reporter thread publishes
the running drop count as a `WARN`. A saturated log and a quiet one must not
look the same.

**Formatting is not moved off-thread by any of this.** The lever for genuinely
hot paths is compile-time: build with `--features tracing/release_max_level_info`
and every `debug!`/`trace!` in the packet path disappears at compile time
instead of being filtered at runtime.

## Why audit records are not allowed to drop

Chat, item movements, enchants, GM commands and login activity are *records*,
not diagnostics. They are low-volume, high-value, and read months later to
answer "this player says his +12 weapon vanished". Routing them through a lossy
sink would discard exactly the evidence a busy server is most likely to be asked
for.

So the audit sink inverts every diagnostic trade: a full queue makes the caller
**wait** rather than dropping, and the writer thread is joined on shutdown.
Audit volume is a rounding error next to diagnostics, so in practice the queue
never fills; if it ever does, the `audit_blocked` counter shows it on the
dashboard's monitoring page.

### Why files rather than the game database

`salvation.db` is opened by the login server, the game server and the
dashboard at once. SQLite allows one writer per *file*, and the connection
string sets `busy_timeout=5000` — so an audit insert contending with a
player-persistence flush does not fail fast, it parks the caller for up to five
seconds. Retention would be worse: pruning rows needs `VACUUM` to return space,
and `VACUUM` takes an exclusive lock on the whole database.

Separate NDJSON files make retention a file deletion instead.

### Records are denormalised on purpose

Each record carries `char_name` / `account` inline rather than an id to join on.
An audit record must read as it did *then*: a later rename, or a deleted
character, must not rewrite history.

## Where the files are

Relative to the datapack root (`dist/game`, `dist/login`):

```
log/
  game_server.json              → symlink to today's dated file
  game_server.2026-08-05.json   the diagnostic log, JSON lines
  game_server_error.log         → symlink; WARN+ only, plain text, never dropped
  audit/
    accounting.ndjson           → symlink to today's dated file
    chat.ndjson
    item.ndjson
    enchant.ndjson
    olympiad.ndjson
    gmaudit.ndjson
    audit.ndjson                (illegal actions)
```

Rotation dates the real filenames, so **tail the symlink, not a dated name** —
that is what the symlinks are for.

The error file is plain text deliberately: when something is broken you want to
read it, not parse it.

## Reading them

The console still prints human-readable, coloured output, so running the server
in a terminal is unchanged. The files are additional.

```bash
# readable one-line view of the diagnostic log
jq -r '"\(.timestamp[11:23]) \(.level) \(.target) — \(.message)"' dist/game/log/game_server.json

# only problems
jq -r 'select(.level=="WARN" or .level=="ERROR") | "\(.level) \(.message)"' dist/game/log/game_server.json

# live, with --unbuffered or jq sits on output in 4 KB chunks
tail -f dist/game/log/game_server.json | jq -r --unbuffered '"\(.level) \(.message)"'

# everything one object did, across the whole session
jq -r 'select(.oid == 268476977)' dist/game/log/game_server.json

# an account's login history
jq -r 'select(.account=="someone") | "\(.ts) \(.event)"' dist/game/log/audit/accounting.ndjson

# every GM command against a player
jq -r 'select(.target=="SomePlayer") | "\(.ts) \(.gm) \(.command)"' dist/game/log/audit/gmaudit.ndjson
```

On the deployed server, the systemd units log to the journal — startup output,
panics, and anything written before the subscriber exists:

```bash
journalctl -u l2-gameserver -f
```

The services' user owns the log folders there. The user who deploys can read
them, through the group.

## What each service has

| | diagnostics | panic hook | audit records | metrics | spans |
|---|---|---|---|---|---|
| game server | ✓ | ✓ | 6 categories | ✓ | ✓ per packet |
| login server | ✓ | ✓ | accounting (every auth attempt) + gmaudit (bans) | ✓ | — |
| dashboard API | ✓ | ✓ | accounting + gmaudit (account lifecycle) | — | — |
| migration | plain `fmt()` | — | — | — | — |

The gaps are deliberate, not oversights:

- **Metrics on the dashboard.** It is a request/response service whose load is
  visible from the outside; the game server is the one with a tick budget to
  protect. Add counters there when there is a question they answer. (The login
  server got wire-traffic counters — see below — as part of the per-server
  monitoring work; docs/MONITORING.md.)
- **Spans outside the game server.** The game server's span exists because a
  packet is a unit of work with no other identity. HTTP requests already have
  one, and axum carries it.
- **Migration** still uses a bare `tracing_subscriber::fmt()`. A one-shot
  CLI has no rotation or retention problem to solve; giving it a
  datapack-relative log directory would be worse than leaving it printing
  to stdout.

**The dashboard writes to its own audit directory** (`log/audit-dashboard`),
not the game server's. Both resolve against `dist/game`, so sharing one
directory would put two processes on the same NDJSON files — interleaved
appends, and two independent retention sweeps deleting each other's rotated
files. Any future service that audits needs the same treatment.

## What a client is allowed to write

Some log lines have their severity and their *rate* chosen by whoever is on the
other end of the socket. "The client sent an opcode / ex-opcode / `bypass -h`
command no handler claims" is the whole family, and it needs two rules that the
rest of the diagnostic log does not.

**Severity is `warn!`, never `error!`.** Every opcode this chronicle defines has
a dispatch arm, so the fallback arm is only ever reached by something that is
not a well-behaved client — the log excerpt this policy came from had
opcode `0xff`, which does not exist in the protocol, arriving alongside a
connection-flood warning from the same window. `error!` routes to
`game_server_error.log`, next to the failures an operator is paged for, and
anything a port scanner can put in that file trains operators to stop reading
it.

**Volume is bounded per connection, not per request.** Formatting is *not*
moved off the game thread (see the top of this document), so one line per packet
is a socket choosing how much of the tick budget goes to `format!`. The bound
lives in `game_loop::client::probes`: one line per **distinct** unknown input
per connection, up to `PROBE_LOG_CAP` distinct inputs, then one closing line and
silence.

Distinct-per-connection rather than a flat rate limit on purpose — the distinct
part is what keeps the signal usable in development. An unported NPC bypass
still announces itself exactly once per session, which is how these gaps get
found; what it can no longer do is announce itself sixty times a second. The
state rides on `Session` next to the flood protectors and for the same reason:
a cap that resets when a client bounces to character select is not a cap.

**A client-supplied string in a log line is escaped and truncated.** The bypass
command is echoed because the name is the whole point of the line, and it
reaches a plain-text sink — so control characters are escaped (a newline would
otherwise forge a line) and the echo is capped well below dialog length.

**The line must say what arrived, not just that something did.** An opcode is a
number, and on its own it cannot tell a port scanner apart from a real packet
the server mis-framed — the `0xff` excerpt above was unreadable for exactly that
reason. The opcode lines therefore carry the body that followed, hex-encoded and
capped at `MAX_PAYLOAD_PREVIEW` bytes, with the packet's full length alongside
so a truncated preview still says how much was cut. Hex rather than raw bytes
for the same reason the bypass echo is escaped: it reaches a plain-text sink and
must not be able to forge a line. The preview is deliberately **not** part of
the dedupe key — one opcode stays one line however many different bodies it
arrives with, or the per-connection cap becomes spendable on a single opcode.

**A request the server understood and refused is the same family.** An item
the sender does not own, a teleport list that does not exist, a malformed
argument: Java logs each as a warning, and each is a line the client can
repeat at will. They go through `dispatch::report_refused(world, client_id,
kind, detail)`, which writes one line per *kind* per connection (`ensoul`,
`trade`, `teleport`, …). The detail is not part of the key, for the reason the
payload preview is not.

The same reasoning applies to any future line whose trigger is remote: ask who
chooses the severity and who chooses the rate. If the answer to either is "the
client", it belongs in `probes`.

**A logged line break never starts a line.** The rules above are for the call
sites; this one is not. Every layer writes through `OneLine` in
`commons::logging`, which escapes what is left of control characters, Unicode
line separators and text-direction marks in the finished line: `\n` and
`\u{85}` in plain text, `\u0085` in JSON, where a parser reads the same text
back. The console keeps the colours the formatter adds, not those in a logged
value. The audit sink does the same for its records. So a call site needs no
guard against forged lines, only against length and rate. The price: a message
with a line break of our own shows it as `\n` too.

## Correlation spans

Packet handling runs inside a `packet` span carrying `client_id`, `oid` and
`opcode`, so every log line emitted while handling a packet inherits them. That
turns "what happened to this player" into one `jq` query instead of
reconstructing it from interleaved lines.

The span fields are `i32`s only, deliberately. This is the game thread and the
span is built per packet — a `char_name` field would mean a `String` clone per
packet. Names live on the audit records, which carry them already; `oid` is the
join key between the two.

## Configuration

### `config/Logging.ini` — the sink

Verbosity, rotation, retention, buffer depth and the audit sink. `RUST_LOG` overrides `Level` entirely, which is the intended way to
debug a running server without editing the datapack:

```bash
RUST_LOG=debug cargo run -p gameserver
RUST_LOG=info,gameserver::game_loop::net=debug cargo run -p gameserver
```

`FileFormat = plain` swaps the JSON diagnostic file for human-readable text if
you would rather `less` it than query it. You lose machine querying and log
shipper compatibility.

### `config/General.ini` — which categories record

Ported from the Java server, with the same key names. `False` as there, except
`GMAudit`, which ships `True`. These are operator decisions about disk and
retention, not features:

| Key | Effect |
|---|---|
| `LogChat` | chat records |
| `LogItems` | item ownership and count changes |
| `LogItemsSmallLog` | narrow to adena and equippable items |
| `LogItemsIdsOnly` + `LogItemsIdsList` | narrow to specific item ids |
| `LogItemEnchants` | item enchant attempts and outcomes |
| `LogSkillEnchants` | skill enchant attempts and outcomes |
| `GMAudit` | every GM command, its target and its arguments |

The small-log and id-list keys are **overrides**, not filters: with either set,
those items are recorded even when `LogItems` is off. That is Java's shape, and
the whole predicate lives in `GeneralConfig::should_log_item` so the call sites
cannot drift apart.

### How item records are collected

Gains have one choke point (`add_inventory_item_tracked`). Losses have ~43, and
every one of them holds a `&mut Inventory` borrow that a `World`-aware call
cannot coexist with. So the removal methods *note* what left on the inventory
itself, and `items::drain_item_audit` turns those notes into records once per
tick, where the config gate, the item names and the owning player are all
reachable — plus once more on disconnect, since after the session is torn down
the per-tick drain would never see them.

The noted amount is what **actually** left, not what was requested: asking to
remove more than the player holds removes only what is there, and a negative
count means "all of it". A record claiming 500 adena moved when only 100 existed
would be worse than no record.

Accounting and olympiad records are always written when the sink is on. Who
logged in, and who won a match, are not debugging aids — Java has no config
switch for them either.

### What each category holds

| Category | Records |
|---|---|
| `accounting` | game server: `logged_in` (character select), `logout`, `restart`, `disconnect`, `offline_mode`, `kicked_by_login`, `char_create`, `char_delete`, `char_restore`, `wrong_protocol` — all through `net::record_accounting`; login server: `login_attempt` |
| `chat` | every `Say2` line after the filters, and friend messages (`chat_type: "PRIV_MSG"`) |
| `item` | gains (`add`, `transfer`, `enchant_fail`, `pet_death`) and losses (`consume`), signed counts |
| `enchant` | `kind: "item"` (`LogItemEnchants`) and `kind: "skill"` (`LogSkillEnchants`), one record per attempt |
| `olympiad` | each match's verdict; at the period's end one `noble` record per ranked noble and one `hero` record per crown |
| `gmaudit` | every admin command that ran; a GM's own item gains and losses (Java's `ItemManager`); every ban, below |
| `audit` | illegal-action punishments (`moderation::punishment`) |

**An admin command** is recorded as typed, with the GM's name, id, account and
access level, and the target's name and id. No command takes a password. One
that ever does must not be recorded whole.

**Bans** are recorded whether `GMAudit` is on or not, placed or lifted, by a GM
or by the server itself. Java records only the GM ones, and only with `GMAudit`
on. Each has `event`, `source` (which server or the dashboard) and, except for
the game server's own `ip_ban`, who did it in `by`:

| `event` | Written by | Fields |
|---|---|---|
| `punishment_add`, `punishment_remove`, `punishment_expire` | game server, `moderation::punishment` | `punishment` (BAN, CHAT_BAN, PARTY_BAN, JAIL), `affect` (ACCOUNT, CHARACTER, IP, HWID), `target`, `target_oid`, `expires_at`, `reason` |
| `access_level` | game server (`//login_ban`, `//login_unban`, `//changelvl`, an illegal action's `KICKBAN`); login server, when a game server asks | `affect`, `target`, `level`: negative is banned |
| `account_temp_ban` | login server, for a game server | `target`, `ip`, `expires_at` |
| `ip_ban` | login server (wrong passwords, temp bans); game server (no login in time) | `ip`, `expires_at`, `reason` |

`expires_at` is epoch milliseconds, `null` for a permanent ban. An account ban
from the game leaves a record on both servers: the game server's says which GM,
the login server's says that it arrived. A timed IP ban ends without a record.

```bash
# every ban and unban
jq -r 'select(.event) | "\(.ts) \(.event) \(.target // .ip) \(.by) \(.reason // "")"' \
  dist/game/log/audit/gmaudit.ndjson dist/login/log/audit/gmaudit.ndjson
```

The dashboard also reads two `characters` columns the game server keeps:
`online` (1 from character select, 2 for an offline shop, 0 on leaving and at
boot) and `onlinetime` (seconds played, written with every save).

## Metrics

Counters and gauges in a name-keyed registry (`commons::metrics`). They are
**not** written to the log: `commons::monitor` samples the registry every 5 s
into an in-memory ring, and the dashboard polls it and charts the history
(`docs/MONITORING.md`). The log used to carry a once-a-minute `metrics`
snapshot event (`MetricsIntervalSeconds`); that was removed once the charts
covered it, so a stale `MetricsIntervalSeconds` key in an old `Logging.ini` is
ignored.

```rust
metrics::counter("packets_handled").incr();
metrics::gauge("players_online").set(n);
```

Looking a metric up by name takes the registry lock, so hot paths hold the
handle in a `OnceLock` rather than re-fetching per event — after the first call
it is a relaxed atomic add and nothing else.

The full list of series is in `docs/MONITORING.md`. Among them:
`packets_handled`, `players_online`, `packets_dropped` (outbound drop policy,
THREADING_MODEL §4 rule 3), `tick_busy_micros` (the game tick's busy time —
headroom against the 100 000 µs budget), and `audit_written` /
`audit_blocked` (records written, and times a caller waited on a full audit
queue).

## Deployment

`deploy.sh` writes systemd units with `StandardOutput=journal`. The servers own
their own rotating files, so the unit only catches stdout/stderr. **Do not add a
file redirect there** — that is what produced the unbounded log this replaced.

Rotation is handled in-process rather than by logrotate on purpose: with
`StandardOutput=append:` systemd holds the fd, so logrotate needs `copytruncate`,
which races with in-flight writes and silently loses lines.

## Gaps

- Other containers than a player's own inventory (warehouses, mail, the
  commission house, pet inventories) do not write `item` records; the
  player-side half of each move does.
