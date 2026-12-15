//! ClanTrader — port of `ai/others/ClanTrader`. Mulia and Ilia turn a
//! clan's Blood Alliance, Blood Oaths and Knight's Epaulettes into clan
//! reputation, for the leader or a member with the `MEMBER_FAME` right.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::clan::CL_MEMBER_FAME;
use crate::network::server_packets::sm_ids;

const CLAN_TRADERS: [i32; 2] = [
    32024, // Mulia
    32025, // Ilia
];

const BLOOD_ALLIANCE: (i32, i64) = (9911, 1);
const BLOOD_OATH: (i32, i64) = (9910, 10);
const KNIGHTS_EPAULETTE: (i32, i64) = (9912, 100);

fn clan_id(ctx: &QuestCtx) -> i32 {
    ctx.world
        .objects
        .get_component::<crate::model::Player>(&ctx.player)
        .map_or(0, |p| p.clan_id)
}

/// `giveReputation`: the items for `points` of reputation, or the
/// not-enough page.
fn give_reputation(
    ctx: &mut QuestCtx,
    points: i32,
    (item_id, count): (i32, i64),
) -> Option<String> {
    let clan = clan_id(ctx);
    // `player.getClan()` is null for a clanless player: Java throws.
    ctx.world.clans.get(&clan)?;
    if ctx.quest_items_count(item_id) < count {
        return Some(format!("{}-03.html", ctx.npc_id));
    }
    ctx.take_items(item_id, count);
    crate::game_loop::clans::add_clan_reputation(ctx.world, clan, points);
    ctx.send_sm_int(
        sm_ids::YOUR_CLAN_HAS_ADDED_S1_POINT_S_TO_ITS_CLAN_REPUTATION,
        points,
    );
    Some(format!("{}-04.html", ctx.npc_id))
}

pub struct ClanTrader;

impl QuestScript for ClanTrader {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ClanTrader"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/ClanTrader"
    }
    fn start_npcs(&self) -> &[i32] {
        &CLAN_TRADERS
    }
    fn talk_npcs(&self) -> &[i32] {
        &CLAN_TRADERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &CLAN_TRADERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let feature = &ctx.world.cfg.feature;
        let (ba, bo, ke) = (
            feature.blood_alliance_points,
            feature.blood_oath_points,
            feature.knights_epaulette_points,
        );
        match event {
            "32024.html" | "32024-02.html" | "32025.html" | "32025-02.html" => {
                Some(event.to_string())
            }
            "repinfo" => {
                let level = ctx.world.clans.get(&clan_id(ctx))?.level;
                let page = if level > 4 { "-02" } else { "-05" };
                Some(format!("{}{page}.html", ctx.npc_id))
            }
            "exchange-ba" => give_reputation(ctx, ba, BLOOD_ALLIANCE),
            "exchange-bo" => give_reputation(ctx, bo, BLOOD_OATH),
            "exchange-ke" => give_reputation(ctx, ke, KNIGHTS_EPAULETTE),
            _ => None,
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if clan_id(ctx) <= 0 {
            "-01"
        } else if ctx.is_clan_leader() || ctx.has_clan_privilege(CL_MEMBER_FAME) {
            ""
        } else {
            "-06"
        };
        Some(format!("{}{page}.html", ctx.npc_id))
    }
}
