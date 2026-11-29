//! Delevel Manager (`custom/DelevelManager/DelevelManager.java`): a custom
//! NPC that takes a level off for a fee, `RequiredItemCount` ×
//! `RequiredItemId` (2 Gold Einhasad), down to `MimimumDelevel` (20).
//!
//! Gated on `Custom/DelevelManager.ini`'s `Enabled` (False on this dist), and
//! reachable only if spawned: the template (1002000 "Jeadin") ships in
//! `stats/npcs/custom/` but no spawn file places it.
//!
//! # Java quirks kept
//!
//! - A player at the minimum level, not only under it, is turned away.
//! - The exp taken is the whole way down to the previous level's threshold,
//!   so the player lands at 0% of that level, and hears "Your XP has
//!   decreased" and "Your SP has decreased by 0".
//! - With `Player.ini`'s `DelevelMinimum` at or over the player's level
//!   (9 here, Java's default 85), `removeExp` stops at the level's threshold:
//!   the fee is taken and the level stays.
//! - The NPC id is read when the script registers; `NpcId` repointed in the
//!   file keeps the script on 1002000 (see [`DELEVEL_MANAGER`]).

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// `DelevelManagerConfig.DELEVEL_MANAGER_NPCID`'s dist value. The
/// registration list is a compile-time slice, as for the Noblesse Master.
const DELEVEL_MANAGER: i32 = 1002000;

pub struct DelevelManager;

impl QuestScript for DelevelManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DelevelManager"
    }
    fn html_dir(&self) -> &'static str {
        "custom/DelevelManager"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DELEVEL_MANAGER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DELEVEL_MANAGER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[DELEVEL_MANAGER]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("1002000.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let cfg = ctx.world.cfg.custom_npc.clone();
        if !cfg.delevel_manager_enabled || event != "delevel" {
            return None;
        }
        let (level, exp) = ctx
            .world
            .objects
            .get_component::<crate::model::Player>(&ctx.player)
            .map(|p| (p.level, p.exp))?;
        if level <= cfg.delevel_manager_minimum {
            return Some("1002000-2.htm".to_string());
        }
        if ctx.quest_items_count(cfg.delevel_manager_item_id) < cfg.delevel_manager_item_count {
            return Some("1002000-1.htm".to_string());
        }
        ctx.take_items(cfg.delevel_manager_item_id, cfg.delevel_manager_item_count);
        let floor = ctx.world.data.experience.exp_for_level(level - 1);
        crate::game_loop::combat::death::remove_exp_and_sp(ctx.world, ctx.player, exp - floor, 0);
        crate::game_loop::character::player_info::broadcast_user_info(ctx.world, ctx.player);
        Some("1002000.htm".to_string())
    }
}
