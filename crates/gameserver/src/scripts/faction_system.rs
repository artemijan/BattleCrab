//! Faction System (`custom/FactionSystem/FactionSystem.java`): the Faction
//! Manager (500), where a player picks Good or Evil. The rest of the system
//! (sides on login, guards, chat, respawn, PvP) is in
//! `game_loop::character::faction` and at each Java call site.
//!
//! Off on this dist (`EnableFactionSystem = False`): the manager is spawned
//! at `ManagerSpawnLocation` only with it on.
//!
//! # Java quirks kept
//!
//! - The choice is not gated on the system being on, nor on the player having
//!   no side yet: a `//spawn 500` manager takes choices with it off, and a
//!   player may switch sides (staying counted on the old one, see
//!   `game_loop::character::faction`).
//! - The arrival line goes to the side's players before the newcomer joins
//!   them, so they don't hear it themselves.
//! - The balance refusal counts the chooser's own side as it stands, the
//!   chooser not in it.

use crate::game_loop::character::faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::{FACTION_EVIL, FACTION_GOOD, Player};

/// Java `FactionSystem.MANAGER`.
const MANAGER: i32 = 500;

/// Java `ChatType.NPC_GENERAL`.
const NPC_GENERAL: i32 = 22;

pub struct FactionSystem;

impl FactionSystem {
    /// `selectGoodFaction` / `selectEvilFaction`.
    fn choose(&self, ctx: &mut QuestCtx, side: i32) -> Option<String> {
        let cfg = ctx.world.cfg.faction.clone();
        let (good, evil) = faction::counts(ctx.world);
        let limit = cfg.balance_player_exceed_limit.max(0) as usize;
        let (team, other, color, base, full) = if side == FACTION_GOOD {
            (
                cfg.good_team_name,
                cfg.evil_team_name,
                cfg.good_name_color,
                cfg.good_base_location,
                good >= evil + limit,
            )
        } else {
            (
                cfg.evil_team_name,
                cfg.good_team_name,
                cfg.evil_name_color,
                cfg.evil_base_location,
                evil >= good + limit,
            )
        };
        let name = ctx
            .world
            .objects
            .get_component::<Player>(&ctx.player)
            .map(|p| p.name.clone())?;
        if cfg.balance_online_players && full {
            return Some(
                ctx.get_htm("onlinelimit.html")
                    .replace("%name%", &name)
                    .replace("%more%", &team)
                    .replace("%less%", &other),
            );
        }
        if cfg.auto_nobless {
            crate::game_loop::admin::hero::set_noble(ctx.world, ctx.player, true);
        }
        if let Some(p) = ctx.world.objects.get_component_mut::<Player>(&ctx.player) {
            p.faction = side;
            p.name_color = color;
            p.title_color = color;
            p.title = team.clone();
        }
        crate::game_loop::helpers::send_message_to_player(
            ctx.world,
            ctx.player,
            &format!("You are now fighting for the {team} faction."),
        );
        crate::game_loop::combat::death::teleport_player(
            ctx.world, ctx.player, base.0, base.1, base.2,
        );
        // `broadcastMessageToFaction`.
        let line = format!("{team} faction grows stronger with the arrival of {name}.");
        let members: Vec<i32> = if side == FACTION_GOOD {
            ctx.world.faction_good_players.iter().copied().collect()
        } else {
            ctx.world.faction_evil_players.iter().copied().collect()
        };
        for member in members {
            crate::game_loop::helpers::send_message_to_player(ctx.world, member, &line);
        }
        faction::add_to_world(ctx.world, ctx.player);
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
    fn start_npcs(&self) -> &[i32] {
        &[MANAGER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MANAGER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[MANAGER]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[MANAGER]
    }

    fn on_load(&self, ctx: &mut QuestCtx) {
        if ctx.world.cfg.faction.enabled {
            let loc = ctx.world.cfg.faction.manager_location;
            ctx.add_spawn(MANAGER, loc, false, 0, 0);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.start_quest_timer_for("SPEAK", 10_000, ctx.npc, 0, true);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event != "SPEAK" || ctx.npc == 0 {
            return;
        }
        let cfg = &ctx.world.cfg.faction;
        let texts = [
            format!("{} or {}?", cfg.good_team_name, cfg.evil_team_name),
            "Select your faction!".to_string(),
            "The choice is yours!".to_string(),
        ];
        let text = &texts[ctx.world.roll(texts.len() as i32) as usize];
        let pkt =
            crate::network::server_packets::npc_say_text_typed(ctx.npc, MANAGER, NPC_GENERAL, text);
        for player in crate::game_loop::helpers::visible_players_in_range(ctx.world, ctx.npc, 1500)
        {
            crate::game_loop::helpers::send_to_player(ctx.world, player, pkt.clone());
        }
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let cfg = ctx.world.cfg.faction.clone();
        let name = ctx
            .world
            .objects
            .get_component::<Player>(&ctx.player)
            .map(|p| p.name.clone())?;
        Some(
            ctx.get_htm("manager.html")
                .replace("%name%", &name)
                .replace("%good%", &cfg.good_team_name)
                .replace("%evil%", &cfg.evil_team_name),
        )
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "selectGoodFaction" => self.choose(ctx, FACTION_GOOD),
            "selectEvilFaction" => self.choose(ctx, FACTION_EVIL),
            _ => None,
        }
    }
}
