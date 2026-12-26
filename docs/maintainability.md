# Maintainability: rules, tools, baseline

How the server is kept readable as it grows: the dependency order between
modules, the two rules that govern refactors, the tools that check them, and
where the numbers stood when this work started.

## Layering

The intended order, lowest first. Since round M5 the low layers are their own
workspace crates, so Cargo enforces the order between them:

```
commons, entities          shared with the login server and the dashboard
  └─ data                  datapack loaders (crate root), config, model, enums, store
       ├─ geo              geodata, LOS, pathfinding
       ├─ db               the DB thread
       └─ network          packets, connections, loginlink
            └─ gameserver  game_loop (the engine) → scripts → main.rs/boot
```

| Crate | May depend on |
|---|---|
| `data` | `commons`, `entities`, external crates |
| `geo` | `data` |
| `db` | `data`, `entities` |
| `network` | `data`, `db` (today it uses `data`, `entities` and `commons`, not `db`) |
| `gameserver` | all of the above |

**A lower layer must not name a higher one, and there are no cycles.**
Between crates this is a compile error (Cargo refuses a dependency cycle).
Inside a crate it is a rule: in `data`, the loaders may use `model`.

Inside `gameserver` there are exactly three parts (since round M6):

```
crates/gameserver/src/
├── game_loop/   the engine: world, scheduler, session, channel and every system
├── scripts/     quests, AI, instances, events (Java data/scripts): uses game_loop
└── main.rs      boot: wires the services, calls scripts::install
```

**The engine never calls scripts.** No file under `game_loop/` (outside its
tests) names `crate::scripts` in any form: path, grouped import, `super::`
path or doc link. Scripts reach the engine through its API; the engine
reaches scripts only through what `scripts::install` puts into the `World` at
boot: the quest registry and the `fn` pointers of `game_loop/script_hooks.rs`.
When the engine needs new script behaviour, add a hook there (and fill it in
`scripts/hooks.rs`) instead of importing the script. The tests may call
`scripts::install` (the fixture `game_loop::tests::new_world` does, so tests run
with scripts like the server). Reviewers check this rule; there is no
automated check (the user's choice, round M6).

When lower code needs something a higher layer provides, the higher layer
passes it down (a parameter, a callback, an event, a hook), or the shared
piece moves down to the layer that owns it.

Test fixtures that other crates' tests need (`data::dist`, the
`*_for_test` inserters, `OutboundTx::from(sender)`) sit behind a
`test-support` feature on `data` and `network`, because `cfg(test)` only
reaches a crate's own unit tests; `gameserver` and `network` turn it on from
`[dev-dependencies]`, so a normal or release build never sees it.

## Two binding rules

- **No convenience re-exports.** When a symbol moves, rewrite every caller to
  import it from the module that owns it, even if that is 50 files. Never leave
  a `pub use` shim behind.
- **Dedup only true copies.** Remove code that exists as identical copies: keep
  one in the module that owns it and point callers at it. Do not add macros or
  abstractions over a repeated *pattern*: same shape with different data stays
  as written.

## Tools

All of these run on a laptop. CI runs `cargo dupes check` and `cargo shear` in
the `Dupes & shear` job, and `cargo fmt --check` and clippy (`-D warnings`) in
the `Fmt & clippy` job, all beside the build; the pre-commit hook runs the same
checks except `cargo shear`. CI pins the toolchain for clippy: raise
`RUSTUP_TOOLCHAIN` in `.github/workflows/deploy.yml` when you update yours.

### Duplicate code: `cargo dupes`

Install: `cargo install cargo-dupes --locked`. Config is `dupes.toml`
(thresholds: zero duplicates allowed), accepted same-shape groups are in
`.dupes-ignore.toml`.

| Command | What it shows |
|---|---|
| `cargo dupes stats` | Totals only: groups, duplicated lines, percentages. |
| `cargo dupes report` | Every duplicate group with its fingerprint and locations. |
| `cargo dupes check` | Exits non-zero if anything is over the thresholds. The pre-commit hook and CI run this. |
| `cargo dupes -s report` | Sub-function mode: duplicate `if` branches, match arms and loop bodies inside otherwise different functions. The place to hunt for copies that whole-function matching misses. |
| `cargo dupes ignore <fp> --reason "..."` | Accept a group. |
| `cargo dupes cleanup` | Drop ignore entries whose code is gone. |

An entry in `.dupes-ignore.toml` needs a real reason: "same shape, different
data" with what differs. A copy is never ignored, it is removed. To see the
duplication the ignore list hides, move the file aside for one run.

### Unused dependencies: `cargo shear`

Install: `cargo install cargo-shear --locked`. `cargo shear` lists
dependencies nothing uses, and ones used only by tests that belong in
`[dev-dependencies]`. `cargo shear --fix` edits the manifests.

### Module structure and cycles: `cargo modules`

Install: `cargo install cargo-modules --locked`.

- `cargo modules structure -p gameserver --lib` prints the module tree with
  every item and its visibility.
- Module-level `use` edges between top-level layers (what imports what, with
  counts):

  ```sh
  cargo modules dependencies -p gameserver --lib --no-externs --no-sysroot \
      --no-fns --no-types --no-traits --no-owns 2>/dev/null \
    | grep -o '"gameserver::[a-z_]*[^"]*" -> "gameserver::[a-z_]*' \
    | sed -E 's/"gameserver::([a-z_]+)[^"]*" -> "gameserver::([a-z_]+)/\1 -> \2/' \
    | awk '$1 != $3' | sort | uniq -c
  ```

  A line such as `3 model -> game_loop` is a layering violation. This sees
  only `use` declarations: a call through a full path
  (`crate::game_loop::foo()`) does not show up, so also grep for
  `crate::scripts` in `game_loop`. Between crates (`data`, `geo`, `db`,
  `network`, `gameserver`) Cargo already refuses an upward edge.

- `--acyclic` (fail on any cycle) does not work here in cargo-modules 0.28:
  it checks the item graph before the `--no-*` filters apply, so it fails on
  the first `impl` whose method names `Self`
  (`AttributeSystemConfig` ↔ `AttributeSystemConfig::default`). Also avoid
  `--layout none`, which prints an empty graph in 0.28.

Not in CI: cargo-modules loads the crate through rust-analyzer, which needs the
toolchain and the dependencies' build scripts and proc macros built (about 8 s
on a warm machine, much longer cold). Use it locally when moving modules.

### Build time: `cargo build --timings`

`cargo build --timings -p gameserver` (or `cargo check --timings`) writes
`target/cargo-timings/cargo-timing.html`: per-crate compile time and how much
ran in parallel. The game server is five crates (`data` → `geo`, `db`,
`network` → `gameserver`): an edit in `gameserver` (a quest, a handler)
rebuilds only `gameserver`; an edit in `data` rebuilds everything above it.

### Function-size ratchets: clippy

`clippy::too_many_lines` and `clippy::cognitive_complexity` are `warn` in the
root `Cargo.toml`, and the hook runs clippy with `-D warnings`, so they are hard
limits. Their thresholds are in the root `clippy.toml`, set to the biggest
function in the workspace (the file names the current holders). No function
may grow past them. When you split one of
the biggest functions, lower the threshold to the new maximum, in the same
commit. To find the maximum, set both thresholds to 1 for one run of
`cargo clippy --workspace --all-targets --message-format short` and sort the
`(N/1)` values.

## Baseline 2026-12-25

| Measure | Value |
|---|---|
| `gameserver` size | 697,565 lines, 239,383 of them tests in `game_loop/tests` |
| `scripts/` | 752 files, one flat directory |
| Edit one quest file → `cargo check -p gameserver` | 29 s |
| Edit one quest file → test build | 173 s wall |
| Duplication, ignore list on | 0 % |
| Duplication, ignore list off | 5.0 % exact + 2.5 % near, of 309,877 lines (869 ignore entries) |
| True identical copies | ~770 lines |
| `model`/`data`/`network`/`db` files that call into `game_loop` | 13 |
| `game_loop` files that call into `scripts` | 27 |
| clippy `too_many_lines` at the default (100) | 323 functions |
| clippy `cognitive_complexity` at the default (25) | 87 functions |
| Largest function (lines / cognitive complexity) | 951 / 222, `db/commands/mod.rs` |

## Rounds

### Round M1 (2026-12-25)

| Area | Result |
|---|---|
| Tooling | CI job "Dupes & shear" runs `cargo dupes check` and `cargo shear`, and blocks a deploy on failure; clippy ratchets `too_many_lines` 951 and `cognitive_complexity` 222 in `clippy.toml`; `num-bigint-dig` moved to loginserver dev-dependencies |
| True copies | 31 quest families and 3 non-script groups collapsed: new `scripts/quest_kinds/` (faction_daily, embryo_avengers, residence_dungeon, exalted, istina, balthus_awakening, kills, talk); one copy kept for 7 more; `semicolon_list` and `instance_id_set` in `data/skill_data/build`; net −299 lines; 20 stale ignore entries removed, 2 added |
| Lower layers → `game_loop` | 0 (was 36 sites in 13 files). Moved down: `Faction` → `enums`, NPC base stats → `model/npc_stats`, armor-set sums → `model/armor_sets`, `game_time` → `model`, equipment gates → `model/equip_conditions`, `total_load`, `is_under_siege`, `Castle::tax_percent`, henna slot restore, `DUAL_CLASS_SKILLS`. Moved up: the movement tick → `game_loop/space/movement`, `player_view`, `read_htm_for*` → `game_loop/helpers/html` |
| `game_loop` → `scripts` | 0 (was 96 sites in 27 files). `game_loop/script_hooks.rs` (`ScriptHooks`, plain `fn` pointers), filled by `scripts/hooks.rs`, installed in `World::new`; grand-boss ids and lair zones moved into `npc/bosses/grand_boss.rs`; `AdminGraciaSeeds` moved into `scripts/energy_seeds.rs` |
| Tests | 6772 passed; only import paths changed |

Left for M2:
- `world.rs` (9 fields typed with script structs, the hooks/registry install), `scheduler.rs` and `session.rs` still name `game_loop`/`scripts`: they are top-level files below `game_loop` in the layering.
- Re-exports in `game_loop/mod.rs` (`abnormal`, the boss modules) and the `pub(crate) use sub::*` globs in `helpers/mod.rs`.
- Review `.dupes-ignore.toml` (852 entries). (Done in M2. The ~190 entries `cargo dupes cleanup` dropped were really stale; `cleanup` is safe to use.)

### Round M2 (2026-12-25)

| Area | Result |
|---|---|
| `world.rs` → `scripts` | 0 in code. The nine script state types moved to `game_loop/npc/bosses/fight_state.rs` (`TraskenFight`, `LindviorFight`, `HeliosFight`, `RamonaFight`, `KelbimFight`, `NecropolisRaid`, `BelethChamber`), `game_loop/npc/harnak_rooms.rs` and `game_loop/events/saving_santa.rs`. `World::new` starts with an empty registry and `ScriptHooks::NONE`; `scripts::install(&mut World)` sets the real ones, called from the boot (`GameThreadChannels::install_scripts`), `bench_api::dist_world` and the test fixture `game_loop::tests::new_world` |
| Biggest functions | `db::commands::run` (951 / 222) → `handle` + one `handle` per table family; `tasks::apply_due_tasks` (929) → 15 `run_*_task`; `client::dispatch` (854, 512) → 25 `dispatch_*`; `db_events::handle_db_event`, `character_store::delete_char`, the skill-data loader test split too. `scripts::build_registry` (869, an ordered list) left whole |
| Clippy ratchets | `too-many-lines-threshold` 951 → 869; `cognitive-complexity-threshold` 222 → 99 |
| Ignore list | 852 → 655 entries: 189 stale removed, 10 groups of real copies removed (buff level, known skill level, `item_is_equipped`, `in_store_mode`, `is_teleporting`, `player_or_npc_name`, `play_voice`, `rnd::get_bound`, `note_inbound_frame` into `commons`, ...); 14 shared reason texts. Write-up: `docs/dupes-ignore-review.md` |
| Tests | 6772 passed; only import paths and two renamed methods changed |

Left for M3:
- Re-exports: `game_loop/mod.rs` (`abnormal`, the boss modules) and the `pub(crate) use sub::*` globs in `helpers/mod.rs` (callers import the owning submodule).
- Two copies left across M2 slices: `combat/spawn_protection.rs` `in_peace` = `mail::in_peace_zone` (home: `space/zones.rs`); `scripts/helios.rs` and `scripts/ramona.rs` `on_damage_received`.
- A decision for the user: `#[expect(clippy::too_many_lines)]` on `scripts::build_registry` would let the line ratchet drop to 793.
- Still naming `game_loop` from below: `world.rs` (game_loop state types), `scheduler.rs`, `session.rs` — the phase 3 World decision.

### Round M3 (2026-12-25)

| Area | Result |
|---|---|
| Shortcut re-exports | `game_loop/mod.rs` no longer re-exports `skills::abnormal` or the 12 boss modules; 697 paths in 183 files now name the owner (`game_loop::skills::abnormal`, `game_loop::npc::bosses::<boss>`). Kept on purpose: `helpers/mod.rs` re-exporting its own submodules, and `pub use net::register_metrics` for `main` |
| Copies | `in_peace_zone` has one home, `space::zones::in_peace_zone` (the `mail` and `spawn_protection` copies are gone). Helios/Ramona `on_damage_received` kept: each ports its own Java override |
| Docs | `game_loop` doc comments no longer link into `crate::scripts` |
| Tests | 6772 passed; import paths only |

Phases 0–2 of the plan are done. What remains from the investigation:
- `world.rs`, `scheduler.rs` and `session.rs` hold `game_loop` types: this is the `World` split, decided with phase 3 (crate split).
- The clippy line ratchet (869) is held by `scripts::build_registry`, an ordered list; an `#[expect(clippy::too_many_lines)]` there would let it drop to 793 (user decision).
- Phase 4: group `scripts/` (752 flat files) like the Java tree, `foo.rs` + `foo/` instead of `mod.rs`, `pub` only as crate API after the split.

### Round M4 (2026-12-25): phase 3 preparation

Phase 3 target (crate names chosen by the user, no prefix): `data` (enums, config, data, model, store), `geo`, `db`, `network` (+ loginlink), with `gameserver` keeping events, scheduler, session, world, game_loop, scripts and the boot. The existing `models` crate becomes `entities`. M4 made the low modules name nothing above them, inside the one crate, so M5 is file moves and path rewrites.

| Area | Result |
|---|---|
| Moved down | `scheduler::{Millis, ms_to_ticks}` → `model/ticks.rs`; the region math from `world.rs` (and geo's `TILE_*` bounds) → `model/region.rs`; `geo::path::{PathConfig, parse_buffer_sizes}` → `config::geoengine`; `db/character.rs` → `model/char_data.rs`; the row types model holds (`SkillBuffRow`, `PetRow`, `SummonRow`, ...) → `model/rows.rs`; `session::SessionKey` → `loginlink` |
| Moved up (they take `World`) | `model::fort::is_under_siege`, `armor_sets::{set_stat_sums, max_set_enchant}`, `compose_base_stats` (→ `game_loop/stats/base_stats.rs`), door and static-object spawning, `PlayerData::spawn_into` (→ `game_loop::client::lobby::spawn_into`), `geo/distance.rs` (→ `game_loop/space/distance.rs`), the castle/fortress/hall info packets (→ `game_loop/siege/residence_info.rs`, `clans/hall_function.rs`), the clan roster packets (→ `game_loop/clans/roster.rs`) |
| Signature | `Npc::{template, attackable_ai, friendly_ai, is_guard, ...}` take `&GameData` instead of `&World` (they only read `world.data`) |
| Event channel | still one channel (order and wake-up unchanged); geo/db/network/loginlink each hold a sender of their own event type, built over it by `events::{net,login,db,path}_event_tx` (one indirect call per service event) |
| Tests | 6772 passed; paths only |

Left for M5: create the crates, widen `pub(crate)` where an item crosses a crate line, rename `models` → `entities`. A stray doc fragment ("The armor-conditioned passive buffs currently in effect...") sits on top of `compose_base_stats`; its function moved away long ago.

### Round M5 (2026-12-25): crates created

| Area | Result |
|---|---|
| Crates | `data` (root = the datapack loaders, plus `config`, `model`, `enums`, `store`), `geo`, `db`, `network` (+ `loginlink`); `gameserver` keeps events, scheduler, session, world, game_loop, scripts and the boot. `models` renamed `entities`. 445 files moved with `git mv`, ~11,200 paths rewritten, `lib.rs` re-exports nothing |
| Graph | `commons`, `entities` → `data` → `geo`, `db` (+`entities`), `network` (+`entities`, for the IP-ban check; not `db`) → `gameserver`. `fake_client` now depends on `data` + `network` only |
| Visibility | ~53 items widened `pub(crate)` → `pub`, all compiler-driven (mostly in `data`) |
| Test fixtures | test-only helpers in `data`/`network` are `cfg(any(test, feature = "test-support"))`; the feature is enabled only from `[dev-dependencies]`, so the release graph has none (checked with `cargo tree -e normal,build,features`) |
| Integration tests | `cipher_vectors`, `loginlink_packets`, `user_info_packet` → `crates/network/tests`; `config_boot_warnings` → `crates/data/tests` |
| Dev profile | `[profile.dev.package.{data,geo,db,network}] opt-level = 2`, as the datapack parse had in the old crate |
| Build (incremental, real edit) | quest edit `cargo check -p gameserver` 3.6 s → 1.9 s; packet edit `cargo check --workspace` 3.8 s → 2.1 s; `cargo build -p gameserver` after a quest edit 6.5 s → 4.0 s. The gameserver lib (41 s of a 78 s cold build) is still the biggest unit on the critical path: M6 splits it |
| Tests | 6772 passed |

Left: `cargo doc` broken intra-doc links in moved code (older than this round); the stray `compose_base_stats` doc fragment; M6 (`game_loop` / `scripts` split).

### Round M6 (2026-12-25): one engine module

The crate split of `game_loop` and `scripts` was dropped (user decision): a quest edit already rebuilds tests in ~8 s, and the split would have made ~3,650 `game_loop` items `pub` (losing dead-code warnings and the internal/API signal) because every test world installs the scripts.

| Area | Result |
|---|---|
| Engine | `world.rs`, `scheduler.rs`, `session.rs` and `events.rs` moved under `game_loop/` (`events.rs` is now `game_loop/channel.rs`, since `game_loop/events/` holds the in-game events). `gameserver` = `game_loop` (engine) + `scripts` + `main.rs`; no module cycle outside the engine |
| Rule | "The engine never calls scripts" written in Layering; checked in review, no automated check (user decision) |
| Test fix | `octavis_tests::the_common_arena_and_q10351` failed one real hour in four (in-game night changes combat and the roll sequence); its clock is pinned to in-game noon. It failed on main too |
| Tests | 6772 passed, run during in-game night |

Phase 3 is done. Note: `npc/area.rs` and `skills/effects/mod.rs` read night from `commons::util::now_millis()` directly, not `world.now_millis()`, so tests cannot pin them; any other test that depends on night would show up during the night hour.

### Round M7 (2026-12-25): phase 4, files where a reader looks for them

| Area | Result |
|---|---|
| `scripts/` | 736 files grouped like the Java tree (`ai/{areas,bosses,others}/…`, `instances/`, `quests/` (flat, 525 files), `custom/`, `events/`, `vehicles/`, `village_master/`); a Java class folder becomes the file (`ai/bosses/Anais/` → `scripts/ai/bosses/anais.rs`). 16 Rust-only shared files and `quest_kinds/` stay at the top. 58 folder modules, each with a `//!` naming its Java folder. `build_registry` order unchanged (diffed). Renamed: `freya_jinia`/`freya_sirra` → `ai/bosses/freya/{jinia,sirra}`, `limit_barrier` → `ai/others/see_through_silent_move` |
| Module files | all 79 `mod.rs` → `foo.rs` next to `foo/`; `clippy::mod_module_files` is on, so `mod.rs` cannot come back |
| Docs | `cargo doc --workspace --no-deps` is warning-free (113 fixed); every crate root has a header saying what it owns and may depend on; outdated module headers rewritten; the stray `compose_base_stats` fragment removed. The generated system-message module and two hand-kept `sm_ids` are `#[doc(hidden)]` (names over the 255-byte doc file-name limit) |
| Tests | 6772 passed |

Note: tracing targets follow module paths (`gameserver::scripts::anais` is now `gameserver::scripts::ai::bosses::anais`); only matters to a log filter that names a script module.

### Round M8 (2026-12-25): long files split along their sections

| Area | Result |
|---|---|
| combat / skills | `combat/{intent,target,damage}`, `death/rewards`, `skills/{instant,conditions,effects}`, `effects/triggers` → ~28 topic files (e.g. `intent/{door,ai_target,chase,interact}`, `instant/{magic,physical,heal,dispel}`) |
| engine | `client/{dispatch,lobby}`, `npc` (→ `npc/{spawn,death}`), `bosses/frintezza`, `social/chat`, `space/position`, `commerce/private_store` (→ `sell`, `buy`), `admin`, `admin/{editchar,skills}` → ~30 topic files |
| data | `skill_data` (→ `registry`, `finalize`, `conditions`), `model/inventory` (→ `contents`, `paperdoll`) |
| Rules kept | code moved verbatim (checked line by line), callers import from the owner, no new re-exports; `skill_data`'s three old `pub(crate) use` re-exports became private imports |
| Repo fix | `.gitignore` had a bare `target/`, which hid the new `game_loop/combat/target/` folder from git; now `/target/` |
| Tests | 6772 passed |

Still over 1,500 lines, on purpose: the migration baseline and the `sm_ids` table (data); `model/skill/effects.rs` (one enum); `skill_tree.rs`, `npc_data.rs`, `zone_data.rs`, `server_packets/npc.rs`, `enter_world.rs`, `space/instances.rs` (under 1,500 lines of code without their tests); `game_loop/skills/effects.rs` (1,538 code lines, of which `apply_instant_effects` is one 1,081-line function). Long functions are next: `apply_instant_effects` (1,081), `admin::dispatch` (831), `handle_say2` (790), `scripts::build_registry` (an ordered list).

### Round M9 (2026-12-25): long functions split

| Area | Result |
|---|---|
| skills / combat | `apply_instant_effects` 793 → 256 (ten effect-family functions in `skills/effects/instant_families.rs`; the top `match` still lists every variant), `apply_continuous_effects` 493 → 132, the two tick handlers 396/353 → 207/196, `conditions::eval` 424 → 298, `calculate_rewards` 347 → 229, `npc_receive_damage` 325 → 262 |
| engine | `admin::dispatch` 668 → 204 (five section matches along its own section comments), `handle_say2` 639 → 166 (one function per channel), Frintezza intro 511 → 246, multisell choose 502 → 274, enter world 374 → 199, `set_active_class` 325 → 181, two test fixtures |
| data / db | skill stat builder 557 → 234, `store_player_tx` 416 → 136 (same transaction, same statement order), `Player::from_char` 412 → 226, npc parse 377 → 283, skill XML parser 372 → ~20 (a `SkillParser` struct with one method per XML event), abnormal client ids 327 → a `const` table, `build_skill` 310 → 252, `recalculate_stats` 304 → 222, fake client decode 323 → 269 |
| Ratchet | `too-many-lines-threshold` 869 → **300**. Three lists keep `#[expect(clippy::too_many_lines)]` with a reason: `scripts::build_registry`, `CharacterConfig::load_from` (kept as one literal: a split with `..Default::default()` would let a forgotten field compile), the migration baseline's `create_characters`. Cognitive complexity stays 99 (`long_time_event.rs`) |
| Rules kept | early returns became returned values, the order of packets, rolls, DB writes and scheduler pushes unchanged, nothing cloned for the borrow checker |
| Tests | 6772 passed |

Watch: `conditions::eval` is at 298, so a new condition arm needs its own function. The instant-effect family matches end in `unreachable!`: a variant routed to the wrong family panics, so route new variants in both places.

### Round M10 (2026-12-25): crash safety, backups, summon index, CI lint

| Area | Result |
|---|---|
| Panics | `game_loop/panic_guard.rs`: each timer, NPC think, service event, tick step and shutdown save is contained on its own (only packets were). 100 in a minute stop the server, saved, for a restart. Counter `panics_contained`. See `docs/THREADING_MODEL.md` §4 rule 5 |
| Backups | `commons::db::backup` (`VACUUM INTO`, checked) replaces the file copies, which missed writes still in the WAL. Login server: daily and at shutdown (`BackupDatabase = True`, kept 30 days); `deploy.sh` and by hand: `l2r-migrate backup`. See `docs/DATABASE.md` |
| Monster AI | `World::summon_regions`, a region index of summons only: `npc_ai_tick_400p_mixed` 13.7 ms → 6.4 ms. Make an NPC a summon only through `World::set_summon_owner`; debug and test builds check the index every tick |
| CI | `Fmt & clippy` job (`-D warnings`, pinned toolchain); a deploy waits for it |
| Tests | 6779 passed, 7 of them new |

### Round M11 (2026-12-25): saves, alerts, frozen loop

| Area | Result |
|---|---|
| Saves | A character save that meets a full or locked database is retried until it works (`store_player`); the commands behind it wait. A save the database rejects outright is still dropped, but counted. Series `db_writes_failed`, `player_save_retries`, `db_queue_depth`. Other writes are counted, not retried |
| Alerts | `dashboard_api::alerts`: down, restarted, panic, lost write, save retry, failed backup, slow ticks, to the webhook in `DASHBOARD_ALERT_WEBHOOK`. See `docs/MONITORING.md` §11 |
| Frozen loop | `game_loop/watchdog.rs`: 60 s without a beat ends the process for a restart. In the process and not systemd's `WatchdogSec`, so it can name the step that hangs and flush the database first |
| Tests | 6789 passed, 10 of them new. Checked by hand: a server with an injected endless sleep exited with status 1 after 60 s, naming the step |

### Round M12 (2026-12-25): test suite

| Area | Result |
|---|---|
| Time | 55 s → 32 s on the 16-core Mac. Every process that read a datapack snapshot walked the 14,000 datapack files to check it was current; now the first test of a nextest run does it for all (`data::snapshot::shared_in_run`, by `NEXTEST_RUN_ID`) |
| Databases | `migration::testing::{migrated_db, migrated_in_memory}` replace the copies in the test crates. The migrations run without disk syncs: the 113 database tests 7–9 s → 4.5 s |
| Helpers | Identical helpers have one owner and are imported from there. Same text with another `PLAYER` or `GM` constant (`count`, `knows`, `gm_and_player`, …) is not a copy and stays. No test was removed |

`cargo dupes` skips test code, so nothing stops new copies there: look for an existing helper first.

### Round M13 (2026-12-26): the AI loop, a mass-PvP benchmark

| Area | Result |
|---|---|
| Monster AI | `npc_ai_tick_400p_mixed` 5.7 → 5.0 ms (medians of five alternating runs; single runs vary by about 8%). `EntityStore::object` finds an object once for several reads; `think::mind_of` turns away an NPC with nothing to think about before any write; an index with few columns answers "nobody near" without nine probes |
| Same behaviour | Old and new AI ran 900 ticks in one seeded world with 150 players: the same 106,467 packets, NPC positions, hate lists and random rolls |
| Benchmark | `benches/mass_pvp.rs`: whole ticks under a fight of 100, 300 and 500 players. The tick's steps moved to `game_loop::run_tick_steps`, which the live loop and the benchmark share. Numbers in `docs/THREADING_MODEL.md` §6 |
| Bench fix | Benches read the NPC facts stored at spawn, as production does, not the template on every read (`FACTS_FROM_TEMPLATE`) |
| Tried, no gain | Thin link-time optimization |

### Round M14 (2026-12-26): the send path

| Area | Result |
|---|---|
| Socket writes | After a write a connection gathers packets for 10 ms (`connection::OUT_GATHER`): 500 players in one fight cost 4.1 → 1.1 cores, and the game thread's `send` calls 19 → 3.5 ms a tick. Up to 10 ms more delay in a crowd, none for a lone packet |
| Benchmark | `benches/send.rs`: the real accept loop and connection tasks over loopback, clients in a child process. Encryption is 15 ns a packet, not worth touching |
