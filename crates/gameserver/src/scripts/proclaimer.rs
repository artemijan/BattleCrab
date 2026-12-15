//! Proclaimer — port of `ai/others/Proclaimer`. The town proclaimers whisper
//! to anyone not on the Dark side, show the castle owner's greeting and give
//! Blessing of Light; a Dark-side player is turned away.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::castle::CastleSide;

const PROCLAIMERS: [i32; 9] = [
    36609, // Gludio
    36610, // Dion
    36611, // Giran
    36612, // Oren
    36613, // Aden
    36614, // Innadril
    36615, // Goddard
    36616, // Rune
    36617, // Schuttgart
];

/// Blessing of Light.
const XP_BUFF: (i32, i32) = (19036, 1);
const CHAT_WHISPER: i32 = 2;
const WHEN_THE_WORLD_PLUNGES_INTO_CHAOS: i32 = 1300172;

/// `player.isOnDarkSide()`: the side of the castle the player's clan owns.
fn is_on_dark_side(ctx: &QuestCtx) -> bool {
    ctx.world
        .objects
        .get_component::<crate::model::Player>(&ctx.player)
        .and_then(|p| ctx.world.clans.get(&p.clan_id))
        .filter(|c| c.castle_id != 0)
        .and_then(|c| ctx.world.castle(c.castle_id))
        .is_some_and(|c| c.side == CastleSide::Dark)
}

pub struct Proclaimer;

impl QuestScript for Proclaimer {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Proclaimer"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/Proclaimer"
    }
    fn start_npcs(&self) -> &[i32] {
        &PROCLAIMERS
    }
    fn talk_npcs(&self) -> &[i32] {
        &PROCLAIMERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &PROCLAIMERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if is_on_dark_side(ctx) {
            return Some("proclaimer-01.html".to_string());
        }
        ctx.npc_say_typed_to_player(CHAT_WHISPER, WHEN_THE_WORLD_PLUNGES_INTO_CHAOS);
        // `npc.getCastle().getOwner()`.
        let (x, y, z) = crate::game_loop::space::position::pos_of(ctx.world, ctx.npc)?;
        let castle_id = ctx.world.data.zone_data.nearest_castle_at(x, y, z)?;
        let owner = crate::game_loop::siege::owner_clan_id_opt(ctx.world, castle_id)?;
        let clan = ctx.world.clans.get(&owner)?;
        let (leader, clan_name) = (clan.leader_name().to_string(), clan.name.clone());
        let castle_name = ctx.world.castle(castle_id)?.name.clone();
        Some(
            ctx.get_htm("proclaimer.html")
                .replace("%leaderName%", &leader)
                .replace("%clanName%", &clan_name)
                .replace("%castleName%", &castle_name),
        )
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "giveBuff" {
            return None;
        }
        if is_on_dark_side(ctx) {
            return Some("proclaimer-01.html".to_string());
        }
        ctx.npc_trigger_cast_on_player(XP_BUFF.0, XP_BUFF.1);
        None
    }
}
