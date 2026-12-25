//! Port of `org.l2jmobius.gameserver` — the L2J Mobius Salvation game server.
//!
//! Two parts: [`game_loop`], the engine (world, scheduler, sessions, the event
//! channel and every game system), and [`scripts`], the quests, AI, instances
//! and events of Java's `data/scripts`. Scripts use the engine; the engine
//! never names `scripts` and reaches it only through what `scripts::install`
//! puts into the world at boot (docs/maintainability.md).
//!
//! Architecture: one game thread owns [`game_loop::world::World`]; network, DB,
//! and other services run on their own threads and talk to it through
//! channels. See `docs/THREADING_MODEL.md` for the model and its trade-offs,
//! and `docs/PROJECT_LAYOUT.md` for where things live.
//!
//! May depend on every lower crate: `commons`, `data`, `geo`, `db`, `network`.

pub mod game_loop;
pub mod scripts;
