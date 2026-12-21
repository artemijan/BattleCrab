# `tools` — census and parity tests over the datapack

Everything in this crate reads data at rest: the server's datapack under
`dist/game/data`. Nothing here talks to a running server. Questions about the
datapack are answered with the server's own code, which the tests link.

```sh
cargo nextest run -p tools        # plain `cargo test` can hang in this workspace
```

The crate's work is in the census and parity binaries under `tests/`; the
library is empty. `scripts/` holds a few Python helpers for looking things up
in a datapack.

The `spawn-pockets` tool, which found spawns buried under the floor by
geodata, left with the Interlude geodata on 2026-12-21.
