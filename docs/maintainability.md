# Maintainability: rules, tools, baseline

How the server is kept readable as it grows: the dependency order between
modules, the two rules that govern refactors, the tools that check them, and
where the numbers stood when this work started.

## Layering

The intended order, lowest first:

`commons`/`models` crates → in `crates/gameserver/src`: `config`, `geo`,
`data`, `model`, `network`, `db` → `game_loop` → `scripts` → `main.rs`/boot.

**A lower layer must not name a higher one.** `data` may use `model`;
`model` may not use `game_loop`; `game_loop` may not call into `scripts`.
When lower code needs something a higher layer provides, the higher layer
passes it down (a parameter, a callback, an event), or the shared piece moves
down to the layer that owns it.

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
the `Dupes & shear` job, beside the build; clippy runs in the pre-commit hook.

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
  `crate::game_loop` / `crate::scripts` in the lower layers.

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
ran in parallel. The game server is one crate, so this shows how much of a
rebuild it is; splitting it is what would change that.

### Function-size ratchets: clippy

`clippy::too_many_lines` and `clippy::cognitive_complexity` are `warn` in the
root `Cargo.toml`, and the hook runs clippy with `-D warnings`, so they are hard
limits. Their thresholds are in the root `clippy.toml`, set to the biggest
function in the workspace on 2026-12-25 (951 lines and complexity 222, both
`db/commands/mod.rs`). No function may grow past them. When you split one of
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
