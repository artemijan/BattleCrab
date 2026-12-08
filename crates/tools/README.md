# `tools` — offline datapack tools

Everything in this crate operates on data at rest: the server's datapack under
`dist/game/data`. Nothing here talks to a running server.

Two rules shape the crate:

- **Questions about the datapack are answered with the server's own code.**
  `spawn-pockets` links `gameserver` and calls `GeoEngine` directly rather than
  reimplementing height snapping, so a verdict here is a verdict in game.
- **The library never prints and never reads the environment.** Each module
  exposes a plain `fn(&Config) -> Report`; argument parsing and terminal output
  live in the binary's `src/cli/` tree. That is what lets the same logic back a
  GUI later.

## Build and run

```sh
cargo build --release -p tools          # -> target/release/l2r-tools
cargo run -p tools -- <command> ...     # or straight from source
```

Every path default is **relative to the workspace root**, so run the binary from
there (or pass `--game-dir` explicitly; default `dist/game`).

`--help` on any subcommand prints the authoritative flag list; this file
explains *when* to reach for each one and how to read what comes back.

| Command | What it does |
| --- | --- |
| [`spawn-pockets`](#spawn-pockets) | Find spawn rows buried under the floor by geodata layer snapping |

---

## `spawn-pockets`

Finds spawn rows that `getNearestZ` snapped onto a geodata layer *underneath*
the floor players walk on. The mob is invisible, unaggroable and unhittable
there until its AI happens to walk it out. The ten Cruma Tower rows it was
calibrated against were the first of 176 lifted off sub-floor slabs worldwide.

```sh
l2r-tools spawn-pockets --region 20_21     # one geo region tile (Cruma Tower)
l2r-tools spawn-pockets --all-regions      # every region that has spawns
l2r-tools spawn-pockets --bbox 16000,115000,24000,123000   # minx,miny,maxx,maxy
```

Exactly one of `--bbox`, `--region` or `--all-regions` is required — the flood
fill is area-bounded, so sweeping the world means sweeping region by region. A
single region is quick once geodata is loaded; `--all-regions` repeats that for
every tile holding spawns and takes correspondingly longer.

Give a `--bbox` room to breathe. The fill is clipped to the box, so unless a
seed falls inside it nothing gets filled and every row comes back `uncovered` —
no verdict either way, which is *not* a clean bill of health. `--region` avoids
the trap.

**How it decides.** It flood fills the walkable surface from coordinates players
demonstrably stand on: every teleport destination in `data/teleporters`, any
`--seed x,y,z` you add, and — since most dungeons are entered on foot and have
no teleport destination inside them — in-area spawn rows sitting on cells with a
single surface, where there is no ambiguity about what the ground is. Then, per
row, it asks the engine the two questions a player asks: can a walker starting
on the floor *arrive* at the mob's layer, and can the floor *see* it. Two more
obvious detectors do not work — a pocket is not always small (Cruma's slab spans
the whole tower), and reachability alone leaks onto the slab because the step
rule has no vertical limit. Read the module docs in `src/spawn_pockets.rs`
before touching the thresholds.

**Output.** One `BURIED` line per hit, carrying the file and line to edit, the
snapped z, the walkable floor above it, and a `suggest z="…"` you can paste in:

```
BURIED DionMonsterSpawns.xml:303 id=20215 at (20076,119925) z="-12131" -> snapped
  -12160, walkable floor -12080 | suggest z="-12084" | visible 0/24 before, 24/24 after
```

(A real hit from Cruma Tower, before `dba71aa1` lifted 166 such rows — the mob
was visible from none of the 24 vantage points and from all 24 once lifted.)

The closing summary counts what was judged, what was buried, and how many rows
the fill never reached.

**Calibrating.** `--csv` dumps the raw metrics behind every candidate, buried or
not; that is the data the thresholds were fitted to. `--near x,y[,radius]`
(default radius 400) narrows the dump to one mob a player reported, and implies
`--csv`. `--spawns-dir` points the sweep at a different datapack checkout.

## Recipes

**Fix mobs a player reports as unhittable.**

```sh
l2r-tools spawn-pockets --region 20_21 --near 19920,108970   # metrics for one mob
l2r-tools spawn-pockets --region 20_21                       # every burial there
# apply the suggested z= values, then re-run to confirm the report is empty
```

## Tests and layout

```sh
cargo nextest run -p tools        # plain `cargo test` can hang in this workspace
```

The crate's tests are the census and parity binaries under `tests/`.

```
src/lib.rs             the library surface — fn(&Config) -> Report, no printing, no env reads
src/main.rs            the command table; a new tool is a module and one arm here
src/cli/               flags and terminal output, one module per subcommand
src/datapack.rs        spawn rows, teleport seeds, region bboxes
src/spawn_pockets.rs   the burial detector and its calibrated thresholds
```
