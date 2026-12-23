//! Quest and quest-adjacent tests, split by the dist's own quest-number
//! blocks; the helpers every block needs live here.

mod alliance_master;
mod class_quests;
mod engine;
mod fishing;
mod high_level;
mod hunting;
mod round6_c;
mod round6_d;
mod round7_a;
mod round7_b;
mod round8;
mod round9;
mod shops;
mod story;
mod trials;
mod tutorial;

use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::commerce::shop;
use crate::game_loop::{npc, quests};
