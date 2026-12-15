//! FameManager — port of `ai/others/FameManager`. Rapidus and Scipio take
//! fame for a PK count or for clan reputation, from a second-class player
//! of level 40 or more.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::sm_ids;

const FAME_MANAGERS: [i32; 2] = [
    36479, // Rapidus
    36480, // Scipio
];

const MIN_LEVEL: i32 = 40;
const DECREASE_COST: i32 = 5000;
const REPUTATION_COST: i32 = 1000;
const MIN_CLAN_LEVEL: i32 = 5;
const CLASS_LEVEL: i32 = 2;

/// `(fame, pk_kills, clan_id, class_id)`.
fn player_state(ctx: &QuestCtx) -> (i32, i32, i32, i32) {
    ctx.world
        .objects
        .get_component::<crate::model::Player>(&ctx.player)
        .map_or((0, 0, 0, 0), |p| {
            (p.fame, p.pk_kills, p.clan_id, p.class_id)
        })
}

/// `getLevel() >= MIN_LEVEL && getPlayerClass().level() >= CLASS_LEVEL`.
fn qualifies(ctx: &QuestCtx) -> bool {
    let class_id = player_state(ctx).3;
    ctx.player_level() >= MIN_LEVEL
        && crate::game_loop::helpers::class_level(ctx.world, class_id) >= CLASS_LEVEL
}

fn spend_fame(ctx: &mut QuestCtx, cost: i32, pk_kills: i32) {
    if let Some(p) = ctx
        .world
        .objects
        .get_component_mut::<crate::model::Player>(&ctx.player)
    {
        p.fame -= cost;
        p.pk_kills -= pk_kills;
    }
    crate::game_loop::character::player_info::broadcast_user_info(ctx.world, ctx.player);
}

pub struct FameManager;

impl QuestScript for FameManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FameManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/FameManager"
    }
    fn start_npcs(&self) -> &[i32] {
        &FAME_MANAGERS
    }
    fn talk_npcs(&self) -> &[i32] {
        &FAME_MANAGERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &FAME_MANAGERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let npc_id = ctx.npc_id;
        let (fame, pk_kills, clan_id, _) = player_state(ctx);
        let page = match event {
            "36479.html" | "36479-02.html" | "36479-07.html" | "36480.html" | "36480-02.html"
            | "36480-07.html" => return Some(event.to_string()),
            "decreasePk" if pk_kills <= 0 => "-05",
            "decreasePk" if fame >= DECREASE_COST && qualifies(ctx) => {
                spend_fame(ctx, DECREASE_COST, 1);
                "-06"
            }
            "decreasePk" => "-01",
            "clanRep" => {
                let clan_level = ctx.world.clans.get(&clan_id).map(|c| c.level);
                if clan_level.is_none_or(|l| l < MIN_CLAN_LEVEL) {
                    "-03"
                } else if fame >= REPUTATION_COST && qualifies(ctx) {
                    spend_fame(ctx, REPUTATION_COST, 0);
                    crate::game_loop::clans::add_clan_reputation(ctx.world, clan_id, 50);
                    ctx.send_sm(sm_ids::YOU_HAVE_ACQUIRED_50_CLAN_REPUTATION);
                    "-04"
                } else {
                    "-01"
                }
            }
            _ => return None,
        };
        Some(format!("{npc_id}{page}.html"))
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if player_state(ctx).0 > 0 && qualifies(ctx) {
            ""
        } else {
            "-01"
        };
        Some(format!("{}{page}.html", ctx.npc_id))
    }
}
