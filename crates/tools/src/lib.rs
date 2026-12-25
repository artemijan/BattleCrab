//! Nothing but the crate root: the crate's work is in its census and parity
//! tests under `tests/`, which read the datapack at rest with the server's
//! own code.
//!
//! Those tests link `commons`, `data` and `gameserver` (dev-dependencies); the
//! crate itself depends on nothing.
