//! `ai/bosses/Zaken`: the open-world Zaken on Devil's Isle, a plain grand
//! boss with a respawn timer and nothing else.
//!
//! # Java quirks kept
//!
//! - **He always spawns at his fixed point, at full health**: unlike the
//!   other simple bosses, a boot with status ALIVE does not read the stored
//!   location or HP.
//! - The class comment's TODOs (skills, day/night spawn, announcements) are
//!   not implemented in Java either.

use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ZAKEN: i32 = 29022;
const ZAKEN_LOC: (i32, i32, i32, i32) = (42675, 207567, -3752, 7835);

fn spawn_boss(ctx: &mut QuestCtx) {
    let Some(zaken) = ctx.add_spawn(ZAKEN, ZAKEN_LOC, false, 0, 0) else {
        return;
    };
    grand_boss::set_status(ctx.world, ZAKEN, grand_boss::ALIVE);
    grand_boss::add_boss(ctx.world, ZAKEN, zaken);
    grand_boss::roar(ctx.world, zaken, "BS01_A");
}

/// `ai/bosses/Zaken/Zaken`.
pub struct Zaken;

impl QuestScript for Zaken {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Zaken"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Zaken"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ZAKEN]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_grand_bosses_loaded(&self, ctx: &mut QuestCtx) {
        let Some(row) = ctx.world.grand_bosses.get(&ZAKEN).cloned() else {
            return;
        };
        if row.status == grand_boss::DEAD {
            let temp = row.respawn_time - ctx.world.now_millis();
            if temp > 0 {
                ctx.start_quest_timer_for("zaken_unlock", temp as u64, 0, 0, false);
            } else {
                spawn_boss(ctx);
            }
        } else {
            spawn_boss(ctx);
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "zaken_unlock" {
            spawn_boss(ctx);
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        self.on_event(ctx, event);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        grand_boss::roar(ctx.world, ctx.npc, "BS02_D");
        grand_boss::set_status(ctx.world, ZAKEN, grand_boss::DEAD);
        let window = ctx.world.cfg.grand_boss.zaken;
        let delay = grand_boss::respawn_delay_ms(ctx.world, window);
        ctx.start_quest_timer_for("zaken_unlock", delay.max(0) as u64, 0, 0, false);
        let at = ctx.world.now_millis() + delay;
        grand_boss::set_respawn_time(ctx.world, ZAKEN, at);
    }
}
