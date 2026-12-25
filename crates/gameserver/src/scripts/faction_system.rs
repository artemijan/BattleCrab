//! The faction manager (`custom/FactionSystem/FactionSystem.java`, npc 500
//! "Faction Manager"): the Good-vs-Evil custom's side picker. With
//! `EnableFactionSystem` (**False on this dist**) the script's constructor
//! spawns the manager at `ManagerSpawnLocation` ([`spawn_at_boot`]); she calls
//! out every 10 s and a player picks a side from her page.
//!
//! As in Java, the page and the choice themselves do not test the switch: a
//! manager a GM spawns by hand works with the system off, and the side it sets
//! is stored, but nothing reads it until the system is on.

use crate::game_loop::character::good_evil;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct FactionSystem;

/// Java `FactionSystem.MANAGER`.
const MANAGER: i32 = 500;
/// `broadcastSay(NPC_GENERAL, text, 1500)`.
const SPEAK_RADIUS: f64 = 1500.0;
/// The `"SPEAK"` timer's period, 10 s.
const SPEAK_MS: u64 = 10_000;

/// The script's constructor: `if (FACTION_SYSTEM_ENABLED)
/// addSpawn(MANAGER, FACTION_MANAGER_LOCATION, false, 0)`, once at boot.
pub(crate) fn spawn_at_boot(world: &mut crate::world::World) {
    if !good_evil::enabled(world) {
        return;
    }
    let (x, y, z, heading) = world.cfg.custom_misc.faction_manager_location;
    if let Some(oid) = crate::game_loop::npc::spawn_npc_at(world, MANAGER, x, y, z, heading) {
        crate::game_loop::npc::introduce_npc(world, oid);
    }
}

/// `getHtm(player, page)` with `%name%` and the given team-name pairs replaced,
/// sent as the manager's page (Java's `NpcHtmlMessage(npc.getObjectId())`).
fn page(ctx: &QuestCtx, file: &str, names: &[(&str, &str)]) -> String {
    let player_name = ctx
        .world
        .objects
        .get_component::<crate::model::Player>(&ctx.player)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    names.iter().fold(
        ctx.get_htm(file).replace("%name%", &player_name),
        |html, (key, value)| html.replace(key, value),
    )
}

impl FactionSystem {
    /// `selectGoodFaction` / `selectEvilFaction`.
    fn select(&self, ctx: &mut QuestCtx, good: bool) -> Option<String> {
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

    /// `manager.html`, with `%name%`, `%good%` and `%evil%`.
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
            "selectGoodFaction" => self.select(ctx, true),
            "selectEvilFaction" => self.select(ctx, false),
            "SPEAK" => {
                // `getRandomEntry(TEXTS)`.
                let cfg = &ctx.world.cfg.custom_misc;
                let texts = [
                    format!(
                        "{} or {}?",
                        cfg.faction_good_team_name, cfg.faction_evil_team_name
                    ),
                    "Select your faction!".to_string(),
                    "The choice is yours!".to_string(),
                ];
                let text = &texts[ctx.world.draw(texts.len() as i32) as usize];
                use crate::game_loop::npc::say;
                if let Some(display_id) = say::display_id(ctx.world, ctx.npc) {
                    let pkt =
                        crate::network::server_packets::npc_say_text(ctx.npc, display_id, text);
                    say::send_within(ctx.world, ctx.npc, &pkt, SPEAK_RADIUS);
                }
                None
            }
            _ => None,
        }
    }

    /// `startQuestTimer("SPEAK", 10000, npc, null, true)`.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.start_quest_timer_full("SPEAK", SPEAK_MS, npc, 0, true);
    }

    /// The timer is Java's `notifyEvent`, so it lands in `onEvent`.
    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        let _ = self.on_event(ctx, name);
    }
}
