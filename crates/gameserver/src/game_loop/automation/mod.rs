//! The autopilot family — the loops that keep playing for a player who is
//! not touching the keyboard: auto play (the client's auto-play window), auto
//! use (the auto-use shortcuts) and the `.apon` auto-potion watchdog, and
//! offline play, which keeps the first two going once the client has left.
//!
//! Java splits these across `taskmanager/AutoPlayTaskManager`,
//! `AutoUseTaskManager` and `AutoPotionTaskManager`; they share the settings
//! components on the player and the same "act once per N ticks" shape.

pub(crate) mod auto_shortcuts;
pub(crate) mod offline_play;
pub(crate) mod play;
pub(crate) mod potions;
pub(crate) mod use_items;
