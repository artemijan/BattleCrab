//! `ai/others/Proclaimer`: the nine castle proclaimers (36609–36617). Away
//! from the dark side they whisper the call to arms and, when the nearest
//! castle (`npc.getCastle()`, `findNearestCastle`) has an owner, show that
//! owner's gift page; its button casts Blessing of Light (19036). A player
//! whose clan holds a dark-side castle gets the refusal page instead.
//!
//! Java quirk kept: an unowned castle shows no page at all after the whisper
//! (`onFirstTalk` returns null), so the talk just ends.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::castle::CastleSide;
use crate::world::World;

const PROCLAIMERS: &[i32] = &[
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
const XP_BUFF: i32 = 19036;
/// `NpcStringId.WHEN_THE_WORLD_PLUNGES_INTO_CHAOS_WE_WILL_NEED_YOUR_HELP_WE_HOPE_YOU_JOIN_US_WHEN_THE_TIME_COMES`.
const CALL_TO_ARMS: i32 = 1300172;
/// `ChatType.WHISPER`.
const WHISPER: i32 = 2;

/// `Player.isOnDarkSide()`: the side of the castle the player's clan owns,
/// neutral without a clan or a castle.
fn is_on_dark_side(world: &World, oid: i32) -> bool {
    let castle_id = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .and_then(|p| world.clans.get(&p.clan_id))
        .map_or(0, |c| c.castle_id);
    castle_id != 0
        && world
            .castle(castle_id)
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
        PROCLAIMERS
    }
    fn talk_npcs(&self) -> &[i32] {
        PROCLAIMERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        PROCLAIMERS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if is_on_dark_side(ctx.world, ctx.player) {
            return Some("proclaimer-01.html".to_string());
        }
        let pkt = crate::network::server_packets::npc_say_typed(
            ctx.npc,
            ctx.npc_id,
            WHISPER,
            CALL_TO_ARMS,
        );
        crate::game_loop::helpers::send_to_player(ctx.world, ctx.player, pkt);
        let (x, y, z, _) = ctx.npc_location(ctx.npc)?;
        let castle_id = ctx.world.data.zone_data.nearest_castle_at(x, y, z)?;
        let castle_name = ctx.world.castle(castle_id)?.name.clone();
        let owner = crate::game_loop::siege::owner_clan_id_opt(ctx.world, castle_id)?;
        let clan = ctx.world.clans.get(&owner)?;
        let (leader, clan_name) = (clan.leader_name().to_string(), clan.name.clone());
        let html = ctx
            .get_htm("proclaimer.html")
            .replace("%leaderName%", &leader)
            .replace("%clanName%", &clan_name)
            .replace("%castleName%", &castle_name);
        Some(html)
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "giveBuff" {
            return None;
        }
        if is_on_dark_side(ctx.world, ctx.player) {
            return Some("proclaimer-01.html".to_string());
        }
        let (npc, player) = (ctx.npc, ctx.player);
        ctx.trigger_cast(XP_BUFF, 1, npc, player);
        None
    }
}
