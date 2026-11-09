//! The character behind the avatar — the state a player accumulates on their
//! own account rather than in the world around them: subclasses, henna dyes,
//! vitality, recommendations, PC-café points and the sitting pose.
//!
//! Combat numbers derived from any of this live in
//! [`crate::game_loop::stats`]; what lives here is the state itself and the
//! packets that let a player change it.

pub(crate) mod achievement_box;
pub(crate) mod aden_lab;
pub(crate) mod attendance;
pub(crate) mod beauty;
pub(crate) mod captcha;
pub(crate) mod character_style;
pub(crate) mod class_change;
pub(crate) mod class_coupon;
pub(crate) mod class_points;
pub(crate) mod client_settings;
pub(crate) mod collections;
pub(crate) mod combat_power;
pub(crate) mod daily_missions;
pub(crate) mod dual_inventory;
pub(crate) mod elemental_spirits;
pub(crate) mod faction;
pub(crate) mod henna;
pub(crate) mod hunt_pass;
pub mod inventory;
pub(crate) mod mable_game;
pub(crate) mod magic_lamp;
pub(crate) mod mission_level;
pub(crate) mod pc_cafe;
pub(crate) mod pk_penalty;
pub(crate) mod player_info;
pub(crate) mod premium_items;
pub(crate) mod prison;
pub(crate) mod random_craft;
pub(crate) mod rebirth;
pub(in crate::game_loop) mod reco;
pub(crate) mod relics;
pub(crate) mod revenge;
pub(in crate::game_loop) mod sit_stand;
pub(crate) mod sp_extract;
pub(crate) mod status_bonus;
pub(crate) mod subclass;
pub(crate) mod subjugation;
pub(crate) mod training_camp;
pub(crate) mod transmog;
pub(crate) mod user_view_info;
pub(crate) mod vip;
pub(crate) mod vitality;
pub(crate) mod wedding;
