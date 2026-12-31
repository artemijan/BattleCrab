use crate::game_loop::clans::hall_auction::{hall_ownership, open_close_hall_doors};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::model::Player;
use data::model::clan::CH_OPEN_DOOR;

const DOOR_MANAGERS: &[i32] = &[
    35385, 35387, 35389, 35391, 35393, 35395, 35397, 35399, 35401, 35402, 35404, 35406, 35440,
    35442, 35444, 35446, 35448, 35450, 35452, 35454, 35456, 35458, 35460, 35462, 35464, 35466,
    35468, 35567, 35569, 35571, 35573, 35575, 35577, 35579, 35581, 35583, 35585, 35587, 36722,
    36724, 36726, 36728, 36730, 36732, 36734, 36736, 36738, 36740,
];

pub struct ClanHallDoorManager;

impl QuestScript for ClanHallDoorManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ClanHallDoorManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/ClanHallDoorManager"
    }
    fn start_npcs(&self) -> &[i32] {
        DOOR_MANAGERS
    }
    fn talk_npcs(&self) -> &[i32] {
        DOOR_MANAGERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        DOOR_MANAGERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let (owner_id, _) = hall_ownership(ctx.world, ctx.npc, ctx.npc_id)?;
        if !ctx.is_owning_clan(owner_id) && owner_id <= 0 {
            return Some("ClanHallDoorManager-02.html".to_string());
        }
        let (clan_name, leader_name) = ctx
            .world
            .clans
            .get(&owner_id)
            .map(|c| (c.name.clone(), c.leader_name().to_string()))?;
        if ctx.is_owning_clan(owner_id) {
            Some(
                ctx.get_htm("ClanHallDoorManager-01.html")
                    .replace("%ownerClanName%", &clan_name),
            )
        } else {
            Some(
                ctx.get_htm("ClanHallDoorManager-03.html")
                    .replace("%ownerName%", &leader_name)
                    .replace("%ownerClanName%", &clan_name),
            )
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let mut parts = event.split_whitespace();
        match parts.next() {
            Some("index") => self.on_first_talk(ctx),
            Some("manageDoors") => {
                let token = parts.next();
                let (owner_id, hall_id) = hall_ownership(ctx.world, ctx.npc, ctx.npc_id)?;
                if ctx.is_owning_clan(owner_id)
                    && let Some(token) = token
                    && has_open_door(ctx)
                {
                    let open = token == "1";
                    open_close_hall_doors(ctx.world, hall_id, open);
                    Some(format!(
                        "ClanHallDoorManager-{}.html",
                        if open { "05" } else { "06" }
                    ))
                } else {
                    Some("ClanHallDoorManager-04.html".to_string())
                }
            }
            _ => None,
        }
    }
}

fn has_open_door(ctx: &QuestCtx) -> bool {
    let Some(p) = ctx.world.objects.get_component::<Player>(&ctx.player) else {
        return false;
    };
    ctx.world
        .clans
        .get(&p.clan_id)
        .is_some_and(|c| c.has_privilege(ctx.player, p.clan_privs, CH_OPEN_DOOR))
}
