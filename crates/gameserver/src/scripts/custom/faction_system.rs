//! The page and the side choice do not test `EnableFactionSystem`: a
//! hand-spawned manager works with the system off, and the stored side is read
//! only once it is on.

use crate::game_loop::character::good_evil;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::number::ToNumber;

pub struct FactionSystem;

const MANAGER: i32 = 500;
const SPEAK_RADIUS: f64 = 1500.0;
const SPEAK_MS: u64 = 10_000;

pub(crate) fn spawn_at_boot(world: &mut crate::game_loop::world::World) {
    if !good_evil::enabled(world) {
        return;
    }
    let (x, y, z, heading) = world.cfg.custom_misc.faction_manager_location;
    if let Some(oid) = crate::game_loop::npc::spawn::spawn_npc_at(world, MANAGER, x, y, z, heading)
    {
        crate::game_loop::npc::introduce_npc(world, oid);
    }
}

fn page(ctx: &QuestCtx, file: &str, names: &[(&str, &str)]) -> String {
    names.iter().fold(
        ctx.get_htm(file).replace("%name%", &ctx.player_name()),
        |html, (key, value)| html.replace(key, value),
    )
}

impl FactionSystem {
    fn select(ctx: &mut QuestCtx, good: bool) -> Option<String> {
        if let Some((more, less)) = good_evil::balance_refuses(ctx.world, good) {
            return Some(page(
                ctx,
                "onlinelimit.html",
                &[("%more%", &more), ("%less%", &less)],
            ));
        }
        good_evil::choose(ctx.world, ctx.player, good);
        None
    }
}

impl QuestScript for FactionSystem {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FactionSystem"
    }
    fn html_dir(&self) -> &'static str {
        "custom/FactionSystem"
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[MANAGER]
    }
    fn start_npcs(&self) -> &[i32] {
        &[MANAGER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MANAGER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[MANAGER]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let cfg = &ctx.world.cfg.custom_misc;
        let (good, evil) = (
            cfg.faction_good_team_name.clone(),
            cfg.faction_evil_team_name.clone(),
        );
        Some(page(
            ctx,
            "manager.html",
            &[("%good%", &good), ("%evil%", &evil)],
        ))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "selectGoodFaction" => Self::select(ctx, true),
            "selectEvilFaction" => Self::select(ctx, false),
            "SPEAK" => {
                use crate::game_loop::npc::say;
                let cfg = &ctx.world.cfg.custom_misc;
                let texts = [
                    format!(
                        "{} or {}?",
                        cfg.faction_good_team_name, cfg.faction_evil_team_name
                    ),
                    "Select your faction!".to_string(),
                    "The choice is yours!".to_string(),
                ];
                let text = &texts[ctx.world.draw(texts.len().to_i32()).to_usize()];
                if let Some(display_id) = say::display_id(ctx.world, ctx.npc) {
                    let pkt = network::server_packets::npc_say_text(ctx.npc, display_id, text);
                    say::send_within(ctx.world, ctx.npc, &pkt, SPEAK_RADIUS);
                }
                None
            }
            _ => None,
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.start_quest_timer_full("SPEAK", SPEAK_MS, npc, 0, true);
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        let _ = self.on_event(ctx, name);
    }
}
