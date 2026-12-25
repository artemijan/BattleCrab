//! Talking to other players and choosing who may talk back — the chat
//! channels and their `.` voiced commands ([`chat`], which owns the per-player
//! block list), the friend roster ([`friends`]) and mentoring ([`mentoring`]).

pub(crate) mod chat;
pub(in crate::game_loop) mod contacts;
pub(in crate::game_loop) mod couple_action;
pub(in crate::game_loop) mod friends;
pub(crate) mod mentoring;
