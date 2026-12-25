# Test suite optimization: analysis and plan (2026-12-24)

Measured on CI run 51622045392 (round 26, 6519 tests, `ubuntu-latest`) and a
local run of the same suite (16-core mac).

## Where the CI time goes

The Build & test job took 25.9 min against a 40 min limit:

| Step | Time | Notes |
|---|---|---|
| Checkout + rust-cache restore | 2.0 min | |
| `cargo build --workspace` | 3.6 min | builds the binaries; the tests don't use them |
| Compile the test binaries | 8.7 min | the `gameserver` lib test is one huge unit, rebuilt on any change to the crate |
| Run the tests | 10.9 min | 2606 test-seconds over the runner's cores |

The test-seconds by duration band:

| Per-test time on CI | Tests | Test-seconds | Share |
|---|---|---|---|
| < 0.05 s | 4452 | 58 | 2% |
| 0.05–0.5 s | 493 | 121 | 5% |
| 0.5–1 s | 323 | 236 | 9% |
| **1–3 s** | **1196** | **1875** | **72%** |
| 3–10 s | 45 | 202 | 8% |
| > 10 s | 10 | 114 | 4% |

**The 1–3 s band is datapack loading, not test logic.** Those tests take about
0.53 s each locally against 0.015 s for a plain test. Each one runs in its own
process (nextest) and decodes the 60 MB `GameData` snapshot
(`target/dist-snapshots/game_data-*.bin`), or the 35 MB `SkillData` one. Most
then clone it (`dist::game_data_owned()`, 76 call sites in 53 files;
`skills_owned` 103; `items_owned` 157), because `world.data` takes an owned
copy. On CI's slower cores that comes to about 1.6 s a test, and about 1200
tests pay it.

## What is not the problem

- **Redundant tests.** A scan of all 6379 `#[test]` functions found:
  - one pair with identical bodies (in `dashboard_api` cors);
  - 25 tests with no assertion of their own, and most of those assert inside
    a helper (the quest robot, the scenario walkers).
  - The ~900 tests in `roundN_*` files overlap feature tests in places. They
    cost 402 CI-seconds in total; folding them into the feature modules is
    hygiene, not speed.
- **Merging tests into fewer, bigger ones.** This would save one snapshot
  decode per merged test, but it loses per-case failure reports and process
  isolation. Once the decode is cheap (B below) it saves nothing, so it is
  not recommended.

## Plan, by gain

### A. CI pipeline (no test changes): about 25.9 → 12 min wall

**Done 2026-12-24** (approved by the user): no build step, `CARGO_PROFILE_DEV_DEBUG=0`,
`nextest archive` + four `--partition hash:i/4` shard jobs. The PostgreSQL run stays off.

1. **Drop the `cargo build --workspace` step**, or replace it with
   `cargo build --bins` only if a binary must be checked. nextest compiles
   everything the tests need. Saves about 3 min.
2. **Build without debuginfo on CI** (`CARGO_PROFILE_DEV_DEBUG=0`; the test
   profile inherits it). This means smaller objects and a much faster link of
   the big test binary. Expected 20–30% off the 8.7 min compile. A failure
   backtrace keeps function names, but loses line numbers.
3. **Shard the test run.** One job builds and runs `cargo nextest archive`;
   3–4 matrix jobs then run `cargo nextest run --archive-file …
   --partition hash:i/4`. That takes the 10.9 min of tests to about 3 min wall
   for the same runner minutes plus the archive transfer. It also frees enough
   time to re-enable the PostgreSQL run as its own sharded job.

### B. Datapack loading in the tests: test-seconds 2606 → about 900

1. **Stop cloning what tests only read.** Keep `world.data` behind an `Arc`
   and copy a catalogue only when a test calls `insert_for_test` on it
   (`Arc::make_mut`). Most dist-world tests never mutate the shared tables.
2. **Decode only the catalogues a test touches.** Snapshot each `GameData`
   catalogue separately and fill `GameData` lazily, or let fixtures declare
   the catalogues they need. A quest test needs NPCs, items and quests, not
   the 35 MB of skills.
3. **Zero-copy snapshots** (rkyv plus mmap) instead of postcard decode, if 1–2
   aren't enough. This needs the most work: every serialized datapack type
   needs derives.

### C. The long tail (the 10 tests over 10 s)

- `quest_robot_tests::the_robot_walks_part_0..7`: 8 × ~11 s.
- `e2e_create::every_starting_class_creates_and_enters_the_world`: 16 s.
- `e2e_create::full_login_to_character_create`: 10 s.

Check them for wall-clock sleeps and real-time waits; e2e_create had these
before. With sharding (A3), the longest test sets each shard's floor, so it
pays to split the robot into more, smaller parts.

## Order

Do A1, A2 and A3 first (CI-only, low risk, the largest wall-time gain), then
B1 and B2, then C. Leave B3 unless needed.

## Results (2026-12-24, round 35)

C, B1 and B2 done. Local full suite, same machine, warm snapshots:

| | Before (round 34) | After (round 35) |
|---|---|---|
| Wall time | 80.5 s | 51.5 s |
| Test-seconds | 1142 | 814 |
| Tests over 0.4 s | 1271 | 444 |
| Slowest test | 13.4 s (`every_starting_class…`) | 3.4 s |

- C: the quest robot is 32 parts; `e2e_create` runs the 13 classes at once, loads the datapack once, and polls instead of sleeping.
- B1: `GameData` catalogues are `data::catalogue::Catalogue<T>` (an `Arc` in the server, copy on write); fixtures hand out handles, not clones.
- B2: one snapshot file per catalogue, decoded on a test's first read.

Left: B3 (zero-copy snapshots) skipped by the user 2026-12-25; the ~20 ms datapack fingerprint walk per process; the 9 min CI compile.

