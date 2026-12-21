//! Lekon (32557), `ai/areas/KeucereusAllianceBase/Lekon`: sells a level 5
//! clan's leader the Airship Summon License for 10 Energy Star Stones.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::clan_airships::{LICENSE, STARSTONE};
use crate::network::server_packets::sm_ids;

const LEKON: i32 = 32557;
const MIN_CLAN_LV: i32 = 5;
const STONE_COUNT: i64 = 10;

pub struct Lekon;

impl QuestScript for Lekon {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Lekon"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/KeucereusAllianceBase/Lekon"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEKON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEKON]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[LEKON]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "32557-01.html" => Some(event.to_string()),
            "licence" => {
                let clan = ctx
                    .world
                    .objects
                    .get_component::<crate::model::Player>(&ctx.player)
                    .and_then(|p| ctx.world.clans.get(&p.clan_id))
                    .map(|c| (c.id, c.level));
                let Some((clan_id, _)) =
                    clan.filter(|&(_, level)| ctx.is_clan_leader() && level >= MIN_CLAN_LV)
                else {
                    return Some("32557-02.html".to_string());
                };
                if ctx.quest_items_count(LICENSE) > 0 {
                    Some("32557-04.html".to_string())
                } else if ctx.world.air_ship_licenses.contains_key(&clan_id) {
                    ctx.send_sm(sm_ids::THE_AIRSHIP_SUMMON_LICENSE_HAS_ALREADY_BEEN_ACQUIRED);
                    None
                } else if ctx.quest_items_count(STARSTONE) >= STONE_COUNT {
                    ctx.take_items(STARSTONE, STONE_COUNT);
                    ctx.give_items(LICENSE, 1);
                    None
                } else {
                    Some("32557-03.html".to_string())
                }
            }
            _ => None,
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }
}
