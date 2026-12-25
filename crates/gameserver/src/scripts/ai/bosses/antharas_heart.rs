//! The Heart of Warding (13001) and the Teleportation Cubic (31859) — the
//! player-facing half of Antharas (`ai/bosses/Antharas`), wired to
//! `game_loop::npc::bosses::antharas`'s entry ladder. The dist htmls already point their
//! buttons at `Quest Antharas enter` / `Quest Antharas teleportOut`, so this
//! script's **name is load-bearing**.
//!
//! The cubic has no first-talk: it speaks through `html/default/31859.htm`
//! (the ordinary default-chat path), whose button carries the named bypass.
//!
//! The script's NPC hooks are Antharas's too: his `onSpellFinished` and the
//! Dragon Bombers' `onAggroRangeEnter` / `onAttack` / `onMoveFinished`.

use crate::game_loop::npc::bosses::antharas::{ANTHARAS, BOMBER};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const HEART: i32 = 13001;
const CUBE: i32 = 31859;

pub struct AntharasHeart;

impl QuestScript for AntharasHeart {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Antharas"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Antharas"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HEART, CUBE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HEART, CUBE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[HEART]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[ANTHARAS]
    }
    fn aggro_enter_npcs(&self) -> &[i32] {
        &[BOMBER]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[BOMBER]
    }
    fn move_finished_npcs(&self) -> &[i32] {
        &[BOMBER]
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        crate::game_loop::npc::bosses::antharas::on_spell_finished(ctx.world, ctx.npc, skill_id);
    }

    /// A player walked into a bomber's aggro range: it goes off on them.
    fn on_aggro_range_enter(&self, ctx: &mut QuestCtx) {
        crate::game_loop::npc::bosses::antharas::bomber_explode(ctx.world, ctx.npc, ctx.player);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        crate::game_loop::npc::bosses::antharas::on_bomber_attacked(ctx.world, ctx.npc, ctx.player);
    }

    /// A bomber reached its point on the rim: it goes off on nobody.
    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        crate::game_loop::npc::bosses::antharas::bomber_explode(ctx.world, ctx.npc, 0);
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        // The Heart's window comes from `on_first_talk`; the cubic talks
        // through `html/default/31859.htm`. Direct `Quest Antharas` talks
        // just re-show the Heart's window.
        (ctx.npc_id == HEART).then(|| "13001.html".to_string())
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.npc_id == HEART).then(|| "13001.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            // `13001.html`: `Script Antharas ENTER`.
            "ENTER" => {
                let player = ctx.player;
                let heart = ctx.npc;
                crate::game_loop::npc::bosses::antharas::heart_enter(ctx.world, player, heart)
                    .map(str::to_string)
            }
            // `html/default/31859.htm`: `Script Antharas EXIT`.
            "EXIT" => {
                let player = ctx.player;
                crate::game_loop::npc::bosses::antharas::teleport_out(ctx.world, player);
                None
            }
            _ => None,
        }
    }
}
