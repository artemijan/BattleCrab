//! The character behind the avatar — the state a player accumulates on their
//! own account rather than in the world around them: subclasses, henna dyes,
//! vitality, recommendations, PC-café points and the sitting pose.
//!
//! Combat numbers derived from any of this live in
//! [`crate::game_loop::stats`]; what lives here is the state itself and the
//! packets that let a player change it.

pub(crate) mod beauty_shop;
pub(crate) mod bookmarks;
pub(crate) mod certification;
pub(crate) mod faction;
pub(crate) mod good_evil;
pub(crate) mod henna;
pub mod inventory;
pub(crate) mod luck;
pub(crate) mod monster_book;
pub(crate) mod nickname;
pub(crate) mod pc_cafe;
pub(crate) mod player_info;
pub(in crate::game_loop) mod reco;
pub(crate) mod rename;
pub(crate) mod requests;
pub(crate) mod sit_stand;
pub(crate) mod skill_transfer;
pub(crate) mod subclass;
pub(crate) mod take_break;
pub(crate) mod training_camp;
pub(in crate::game_loop) mod vitality;
