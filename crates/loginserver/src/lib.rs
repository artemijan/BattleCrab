//! Login server library — exposed for integration tests; the binary in
//! `main.rs` is a thin wrapper.
//!
//! Depends on `commons` and `entities` only; it shares no code with the game
//! server crates and talks to them over the game-server link ([`gs_link`]).

pub mod backup;
pub mod clients;
pub mod config;
pub mod context;
pub mod controller;
pub mod dao;
pub mod enums;
pub mod failed_logins;
pub mod gs_link;
pub mod gs_table;
pub mod metrics;
pub mod net_flood;
pub mod network;
pub mod send;
pub mod session;
pub mod status_channel;
