# Conventions

Where code goes and the rules it follows. Read this before changing the game
server.

- [The crates](#the-crates)
- [Inside the game server](#inside-the-game-server)
- [Where does my code go?](#where-does-my-code-go)
- [Rules](#rules)
- [Following the Java server](#following-the-java-server)
- [Database code](#database-code)
- [Tests](#tests)
- [Checks before you commit](#checks-before-you-commit)

## The crates

| Crate | What it is |
|---|---|
| `commons` | Shared by all servers: network core, L2 crypto, `.ini` reader, database handle, logging, metrics |
| `loginserver` | The login server |
| `data` | Game server data and types: datapack loaders, config, domain model, the ECS store |
| `geo` | Geodata: line of sight, movement checks, pathfinding |
| `db` | The game server's database thread |
| `network` | Game server packets, connections, the link to the login server |
| `gameserver` | The world, the tick loop, every handler and system, the scripts |
| `entities` | SeaORM entities for every table, and shared queries |
| `migration` | The database schema, and the `l2r-migrate` program |
| `tools` | Tests that check the datapack and what the server covers |
| `fake_client` | A scripted game client for testing |
| `dashboard_api`, `web/dashboard` | The website's API and the website |

`dist/` is what the servers read at run time: datapack, configs, geodata.

**A lower layer never names a higher one:**

```
commons, entities
  └─ data
       ├─ geo
       ├─ db
       └─ network
            └─ gameserver
```

Between crates Cargo enforces this. When lower code needs something from above,
pass it down (a parameter, a callback, a hook) or move the shared piece down.

## Inside the game server

```
crates/data/src/
├── config/            one module per .ini file: parsing only
├── model/             domain types: Player, Npc, Clan, Skill, Item…
├── store.rs           the ECS; `Entity` never leaves this file
└── *_data.rs          one loader per datapack file, read-only after boot

crates/network/src/
├── client_packets/    inbound: opcode → struct
├── server_packets/    outbound: one module per packet family
└── loginlink/         the link to the login server

crates/gameserver/src/
├── main.rs            boot order, channels, shutdown
├── game_loop/         the engine: tick loop, handlers, systems
│   ├── world.rs         World, the single owner of all game state
│   ├── scheduler.rs     one-shot timers
│   └── script_hooks.rs  the only way from the engine to scripts
└── scripts/           quests, NPC AI, instances, events
```

**The engine never calls scripts.** Nothing under `game_loop/` (outside its
tests) names `crate::scripts`. If the engine needs something from a script, add
a hook to `game_loop/script_hooks.rs` and fill it in `scripts/hooks.rs`.

**`model/` or `game_loop/`?** A model type knows its own data and computes from
it. It cannot send a packet, use the database or reach another object. Anything
that joins two objects or talks to a client is a `game_loop` function that takes
`&mut World`.

## Where does my code go?

| I am adding… | It goes in |
|---|---|
| A config key | `crates/data/src/config/<file>.rs`. Use it in the same change: a key that is read but does nothing is a bug. |
| A datapack loader | `crates/data/src/<name>_data.rs` |
| A domain type | `crates/data/src/model/<thing>.rs` |
| Behaviour | `game_loop/<subsystem>.rs` |
| An outbound packet | `crates/network/src/server_packets/<family>.rs` |
| An inbound packet | parsed in `crates/network/src/client_packets/`, handled in `game_loop/` |
| A GM command | `game_loop/admin/<area>.rs`; who may use it comes from `AdminCommands.xml` |
| A quest | `scripts/quests/q00013_parcel_delivery.rs`, registered in `scripts::build_registry` |
| An NPC script | `scripts/ai/areas/<area>/<npc>.rs`, registered the same way |
| A table or column | a migration in `crates/migration`, the entity, and the code in `db` that reads and writes it |
| A query used by several programs | `crates/entities/src/repo/` |

## Rules

**The game thread never blocks.** No files, sockets, database calls or
pathfinding on it, and no shared locks. Send a message and handle the reply
later. See [THREADING_MODEL.md](THREADING_MODEL.md) §4.

**Timers keep ids, not objects.** When a timer fires and the object is gone, it
does nothing.

**`dist/` is right.** When the server and the datapack disagree, the bug is in
the server. Do not edit data to match the code. Settings meant to be tuned, such
as the rates, are the exception. The website keeps its own copy of the rates in
`web/dashboard/src/lib/rates.ts`: change both together.

**No convenience re-exports.** When something moves, change every caller to
import it from its new home. Do not leave a `pub use` behind.

**No duplicates.** Identical code gets one owner. The same shape with different
data becomes rows in a table, a parameter or a shared helper, as long as that
reads at least as well. `cargo dupes check` finds both, for whole functions and
closures. A few lines pasted into functions that otherwise differ are counted by
`crates/copied_code`: two copies from 40 tokens on, five from 30 tokens on. Its
limits only go down.

**All of `clippy::pedantic` is on,** from `[workspace.lints.clippy]` in the root
`Cargo.toml`, so the IDE, the pre-commit hook and CI all check it. Where code is right as it is, put an
`#[expect(clippy::…, reason = "…")]` on that one place.

**Comments are for what the code cannot say.** The names explain the rest; when
a function needs a comment to say what it does, give it a better name. Worth a
sentence or two:

- a rule of the game or the protocol that looks like a mistake;
- an order that must hold, a race, a way to duplicate an item;
- a unit, what -1 or 0 means, what the parts of a tuple are;
- a public function that is complicated: what its caller must know.

Leave out what Java's class or method is called, what the code used to do,
labels over constants, file headers that repeat the file name, and who wrote it
when: git knows. `TODO(<tag>)`, `# Errors`, `# Panics` and `# Safety` stay.

**Functions stay under 300 lines.** Clippy enforces it. The limits in
`clippy.toml` only go down.

**Module files are `foo.rs` next to `foo/`,** never `foo/mod.rs`.

**An NPC becomes a summon only through `World::set_summon_owner`,** which keeps
the index of summons right.

## Following the Java server

Behaviour comes from the L2J Mobius Salvation server, so its code settles
questions about how something should work.

- **Names match.** A Java class name usually gives the Rust module:
  `SkillTreeData` → `data::skill_tree`. Script folders match too.
- **Java hides effects in overrides.** Check the whole `Player`/`Creature`
  chain: `Player.setTarget(null)` also broadcasts `TargetUnselected`, and
  nothing at the call shows it.
- **Skipping something? Mark it** with a `TODO(<tag>)` where it belongs. A test
  lists these marks and fails when the list changes.
- **Fixing a Java bug? Say so** in the commit message, and prove the right
  behaviour with a test.

How Java's building blocks look here:

| Java | Here |
|---|---|
| Inheritance (`Creature` → `Player`) | Components on an ECS entity, and plain functions |
| `instanceof` | Whether the entity has the component |
| References between objects | Object ids, looked up in `World` |
| `synchronized`, thread pools | One game thread, and a timer queue |
| `getInstance()` singletons | Fields of `World` |
| Scripts compiled at run time | Scripts compiled into the server |

## Database code

- **Nothing outside the `db` crate does I/O.** Game code sends a `DbCommand` and
  handles the `DbEvent` that comes back.
- **An item that changes owner must not be stored with both.** A crash can cut
  the queue of commands anywhere:
  - From player to player: call `world.unsaved_moves.link(a, b)`. The next save
    of either writes both in one transaction.
  - Between a player and something stored at once (clan warehouse, mail, auction
    house): send the side that **loses** the item first. The player's side is
    `net::store_player_now`.
  - For a character who may be offline: hand the items over with
    `game_loop::items::delivery`. Do not send `StoreOfflineItems` yourself: a
    character's save replaces all its rows, so rows written while it is being
    read or entering the world would be lost.
- **Entities are generated,** not written by hand:
  see [DATABASE.md](DATABASE.md#regenerating-entities).
- **Table and column names stay as they are** (`charId`, `accessLevel`). The
  schema is shared with Mobius.
- **`entities/src/repo/` is for queries that several programs use,** or that
  hold a rule worth a name. Plain lookups use SeaORM directly.

## Tests

```sh
cargo install cargo-nextest --locked     # once
cargo nextest run                        # everything
cargo nextest run -p gameserver stealth  # by name
cd web/dashboard && bun run test         # the website
```

**Use nextest, not `cargo test`:** some tests change global state and need a
process each.

- Unit tests live in their module, game behaviour in
  `game_loop/tests/<subsystem>_tests.rs`, end-to-end tests in a crate's
  `tests/`.
- **Check that the test catches the bug:** undo the fix and see it fail.
- **No flaky tests.** Fix the cause instead of running it again. Test worlds use
  a fixed random seed.
- **Test logic, not the datapack.** `dist/game` is configuration: changing a
  value there must not break a test. Make up the skill, item or NPC the rule
  needs. A script that needs its real world may use the shipped spawns.
- **One rule, one test.** Cases of a rule are rows of a table, each with a label
  that the assert prints.
- **Use the shared helpers** in `game_loop/testutils/`; `cargo dupes`
  checks the tests too. A test file sees them through `use super::*`, and may not
  have a helper of its own with the same name (`test_helpers.rs` checks that).

  | Module | What it holds |
  |---|---|
  | `access` | `world.player(id)`, `vitals`, `position`, `bag`, `comp::<T>`, and `_mut` |
  | `world`, `datapack` | Worlds to test in; a throwaway datapack |
  | `bases` | The plainest value of a big struct: `..test_grand_boss(ID)` |
  | `players`, `npcs`, `clans` | Getting them in, and what is true of them |
  | `skills`, `carried` | Made-up skills and items; learning, landing, giving |
  | `packets`, `sent` | What a client sends (`send`, `gm`, `bypass`) and was sent |
  | `time` | `advance_ticks`, `advance_world`, `advance_moving`: they differ |
  | `quests`, `story` | Quest state; one player at one spot (import by name) |
- A request that gets no reply is often the flood protector: look at
  `flood::action_for_opcode` first.
- Parsed game data is cached in `target/dist-snapshots/`. It refreshes itself
  when the data or its loaders change.

Benchmarks:

```sh
cargo bench -p gameserver --features bench-api --bench tick
cargo bench -p gameserver --features bench-api --bench mass_pvp
cargo bench -p gameserver --bench send
```

## Checks before you commit

Turn on the pre-commit hook once per clone:

```sh
git config core.hooksPath .githooks
```

It checks what you staged. CI runs all of these:

| Command | Checks |
|---|---|
| `cargo fmt --check` | Formatting |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Lints and function size |
| `cargo-zigbuild clippy --workspace --all-targets --all-features --target x86_64-unknown-linux-gnu -- -D warnings` | The same for Linux-only code, which CI lints and a Mac does not see. Run it before a push. |
| `cargo dupes check` | Duplicate code. There is no list of exceptions: a duplicate is merged. |
| `cargo dupes --min-lines 4 --min-nodes 30 check` | The same for functions of four lines, which `dupes.toml` skips. |
| `cargo nextest run -p copied_code` | Copied statements. The limits in `crates/copied_code/tests/limits.rs` only go down. |
| `cargo shear` | Unused dependencies |
| `cargo nextest run` | Tests |

For the website, run `bun run typecheck` and `bun run lint` in `web/dashboard`.

CI pins the Rust version. When you update yours, raise `RUSTUP_TOOLCHAIN` in
`.github/workflows/deploy.yml`.

**A push to `main` goes live** once CI passes. Changes to docs, tests or
`.github` alone do not deploy.
