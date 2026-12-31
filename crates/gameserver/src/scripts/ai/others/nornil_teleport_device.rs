//! `NornilTeleportDevice` — port of `ai/others/NornilTeleportDevice`. Each
//! device in Nornil's Garden shows the page for its `device_place` and
//! moves the player between the garden's five points.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const DEVICE: i32 = 33790;

const LOCATIONS: [(i32, i32, i32); 5] = [
    (-79667, 54028, -4824),
    (-87483, 54024, -4440),
    (-87839, 49803, -4344),
    (-84995, 50974, -4600),
    (-86945, 42814, -2656),
];

pub struct NornilTeleportDevice;

impl QuestScript for NornilTeleportDevice {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "NornilTeleportDevice"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/NornilTeleportDevice"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DEVICE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DEVICE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[DEVICE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let place = ctx.npc_param_int(ctx.npc, "device_place", 0);
        Some(format!("NornilTeleportDevice-{place}.html"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // `LOCATIONS[locId - 1]`: a number outside 1..=5 throws in Java.
        let (x, y, z) = event
            .strip_prefix("teleport_")
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| LOCATIONS.get(i))
            .copied()?;
        ctx.teleport_to(x, y, z);
        None
    }
}
