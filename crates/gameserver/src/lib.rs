//! Port of `org.l2jmobius.gameserver` — the L2J Mobius Salvation game server.
//!
//! Architecture: one game thread owns [`world::World`]; network, DB, and other
//! services run on their own threads and talk to it through channels. See
//! `docs/THREADING_MODEL.md` for the model and its trade-offs, and
//! `docs/PROJECT_LAYOUT.md` for where things live.

pub mod events;
pub mod game_loop;
pub mod scheduler;
pub mod scripts;
pub mod session;
pub mod world;
