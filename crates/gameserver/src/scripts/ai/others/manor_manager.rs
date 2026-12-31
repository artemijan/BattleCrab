//! `ManorManager` — port of `ai/others/ManorManager`. The castles' Manor
//! Managers: their greeting and help pages. The manor menu itself (seed shop,
//! crop sale, harvester shop) is the `manor_menu_select` bypass in
//! [`crate::game_loop::manor`].

use crate::game_loop::manor::MANOR_MANAGERS;
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct ManorManager;

impl QuestScript for ManorManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ManorManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/ManorManager"
    }
    fn start_npcs(&self) -> &[i32] {
        &MANOR_MANAGERS
    }
    fn talk_npcs(&self) -> &[i32] {
        &MANOR_MANAGERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &MANOR_MANAGERS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, _ctx: &mut QuestCtx, event: &str) -> Option<String> {
        matches!(
            event,
            "manager-help-01.htm" | "manager-help-02.htm" | "manager-help-03.htm"
        )
        .then(|| event.to_string())
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.world.cfg.general.allow_manor {
            let root = &ctx.world.data.root;
            return crate::game_loop::helpers::read_htm_for(
                ctx.world,
                ctx.player,
                format!("{root}data/html/npcdefault.htm"),
            );
        }
        let castle_id = ctx.npc_param_int(ctx.npc, "manor_id", -1);
        let (is_gm, clan_id) = ctx
            .world
            .objects
            .get_component::<data::model::Player>(&ctx.player)
            .map_or((false, 0), |p| (p.is_gm(&ctx.world.data), p.clan_id));
        // `player.getClan().getCastleId()`: the castle the clan holds.
        let lord = !is_gm
            && ctx.is_clan_leader()
            && clan_id != 0
            && crate::game_loop::manor::castle_owner_clan_id(ctx.world, castle_id) == Some(clan_id);
        Some(
            if lord {
                "manager-lord.htm"
            } else {
                "manager.htm"
            }
            .to_string(),
        )
    }
}
