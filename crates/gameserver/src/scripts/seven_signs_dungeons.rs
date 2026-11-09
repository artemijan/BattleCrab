//! `ai/areas/SevenSignsDungeons/SevenSignsDungeons`: the daily Seven Signs
//! dungeons (catacombs).
//!
//! - The six Gatekeeper Ziggurats (31075-31080) are spawned at load: three
//!   at the entrances, three inside.
//! - Every day at 21:55 every online player gets the Catacombs HUD button
//!   and "In 5 minutes monsters will appear…", then 16 s later "Use teleport
//!   to go to a Seven Signs dungeon".
//! - At 22:00 the dungeons open for two hours: the
//!   `NecropolisOfThePatriots`, `CatacombOfTheForbiddenPath` and
//!   `CatacombOfTheWitch` spawns come out, the entrance Ziggurats let players
//!   in, and every player who could teleport is offered a 60-second
//!   confirmation to go to the Catacomb of the Witch. A player logging in
//!   while they are open gets the button and the offer too.
//! - At midnight the spawns go, the button is hidden and the next day's
//!   21:55 is set.
//! - The entrance Ziggurats also teleport to Giran and Aden at any time; the
//!   inner ones let players out.
//!
//! Accepting the offer casts the Teleport skill as the teleport list does.
//! It is refused ("you cannot teleport right now") in combat, while casting,
//! or where a teleport is refused anyway.
//!
//! The Ziggurats' events look up the NPC the bypass came from, as Java
//! does, so each works only from a Ziggurat that has the teleport.
//!
//! Times are UTC here (the server's zone in Java).
//!
//! Java quirks kept:
//! - The 21:55 schedule keeps the milliseconds of the time it was set.
//! - A `S1_3` answer is this offer's only while no admin confirmation is
//!   pending; otherwise the offer is dropped and the answer goes to the
//!   admin command. (The other competing dialogs in Java, engage and the
//!   offline exit, are either unported or use another message here.)
//!
//! Not kept: the `TimelineManager` registration, which feeds Java's timeline
//! web page; the port has none.

use std::collections::HashSet;

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets as sp;
use crate::world::World;

/// Ziggurat → its spawn point.
const ZIGGURAT_SPAWNS: [(i32, (i32, i32, i32)); 6] = [
    (31075, (104192, 84064, -4376)),
    (31076, (-20208, -250800, -8160)),
    (31077, (-22224, 77376, -5168)),
    (31078, (-21392, 77376, -5168)),
    (31079, (140032, 79680, -5424)),
    (31080, (140784, 79680, -5424)),
];
/// Entrance Ziggurat → where it lets players in.
const ENTER_TELEPORTS: [(i32, (i32, i32, i32)); 3] = [
    (31075, (-20208, -250800, -8160)),
    (31077, (-21666, 77376, -5168)),
    (31079, (140613, 79692, -5424)),
];
/// Inner Ziggurat → where it lets players out.
const EXIT_TELEPORTS: [(i32, (i32, i32, i32)); 3] = [
    (31076, (104192, 84064, -4376)),
    (31078, (-22076, 77375, -5168)),
    (31080, (139938, 79727, -5424)),
];
/// `TeleportListData.getTeleport(25)` / `(321)`.
const GIRAN_TELEPORT_ID: i32 = 25;
const ADEN_TELEPORT_ID: i32 = 321;
/// Next to the Catacomb of the Witch Ziggurat.
const CATACOMBS_TELEPORT: (i32, i32, i32) = (139938, 79727, -5424);
const TELEPORT_OFFER_TIME_MS: i32 = 60_000;
const OFFER_TEXT: &str = "Seven Signs Dungeons are open. Teleport to the Catacombs?";
const SPAWNS: [&str; 3] = [
    "NecropolisOfThePatriots",
    "CatacombOfTheForbiddenPath",
    "CatacombOfTheWitch",
];

const ANNOUNCE_TIME: (i64, i64) = (21, 55);
const SECOND_MESSAGE_DELAY_MS: u64 = 16_000;
const OPEN_DELAY_MS: u64 = 300_000;
const OPEN_FOR_MS: u64 = 7_200_000;
const DAY_MS: i64 = 86_400_000;

/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;
/// `IN_5_MINUTES_MONSTERS_WILL_APPEAR_IN_A_SEVEN_SIGNS_DUNGEON_YOU_HAVE_30_MINUTES_TO_KILL_THEM`.
const FIVE_MINUTES_MESSAGE: i32 = 1_805_180;
/// `USE_TELEPORT_TO_GO_TO_A_SEVEN_SIGNS_DUNGEON`.
const USE_TELEPORT_MESSAGE: i32 = 1_805_181;

/// The script's statics.
#[derive(Default)]
pub struct SevenSignsDungeonsState {
    /// `_active`.
    pub active: bool,
    /// `TELEPORT_OFFERS`: players with an unanswered offer.
    pub offers: HashSet<i32>,
}

fn lookup(table: &[(i32, (i32, i32, i32))], npc_id: Option<i32>) -> Option<(i32, i32, i32)> {
    let npc_id = npc_id?;
    table
        .iter()
        .find(|(id, _)| *id == npc_id)
        .map(|&(_, at)| at)
}

/// `scheduleNext`: today at 21:55 with the milliseconds of `now`, or
/// tomorrow if that has passed.
fn next_announce_at(now: i64) -> i64 {
    let (hour, minute) = ANNOUNCE_TIME;
    let at = now - now.rem_euclid(DAY_MS) + (hour * 60 + minute) * 60_000 + now.rem_euclid(1000);
    if at < now { at + DAY_MS } else { at }
}

fn schedule_next(ctx: &mut QuestCtx) {
    let now = ctx.world.now_millis();
    ctx.add_timer(
        "ANNOUNCE",
        (next_announce_at(now) - now).max(0) as u64,
        0,
        0,
    );
}

fn screen_message(npc_string: i32) -> Vec<u8> {
    sp::ex_show_screen_message_npc_string_effect(npc_string, TOP_CENTER, 10_000, true, &[])
}

/// `hasOtherDialog`: a pending admin confirmation, `.engage`'s, `.offline`'s
/// or `.offlineplay`'s. `ADMIN_SAVE_ZONE` belongs to `//zone_build`, not
/// ported yet (PLAN E13.2d).
fn has_other_dialog(world: &World, client_id: u32) -> bool {
    match world.clients.get(&client_id) {
        Some(crate::session::ClientSession::InGame(s)) => {
            s.has_admin_confirm()
                || world
                    .objects
                    .has_component::<crate::model::components::player::ZoneSavePending>(
                        &s.player_object_id(),
                    )
                || crate::game_loop::character::wedding::state(world, s.player_object_id())
                    .engage_dialog
                || world
                    .objects
                    .get_component::<crate::model::Player>(&s.player_object_id())
                    .is_some_and(|p| p.offline_trade_dialog || p.offline_play_dialog)
        }
        _ => false,
    }
}

/// `offerTeleport`.
fn offer_teleport(world: &mut World, oid: i32) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, oid) else {
        return;
    };
    if crate::game_loop::net::is_in_offline_mode(world, oid)
        || has_other_dialog(world, client_id)
        || crate::game_loop::space::teleport_list::scripted_teleport_refused(world, oid)
    {
        return;
    }
    world.seven_signs_dungeons.offers.insert(oid);
    let dlg = sp::confirm_dlg_with(
        sp::S1_3_MESSAGE_ID,
        &[sp::SmParam::Text(OFFER_TEXT.to_string())],
        TELEPORT_OFFER_TIME_MS,
        0,
    );
    crate::game_loop::helpers::send_to_client(world, client_id, dlg);
}

/// `onPlayerDlgAnswer`. Returns whether the answer was this offer's, so the
/// shared `DlgAnswer` dispatch stops there.
pub(crate) fn handle_offer_answer(
    world: &mut World,
    client_id: u32,
    oid: i32,
    message_id: i32,
    yes: bool,
) -> bool {
    if message_id != sp::S1_3_MESSAGE_ID || !world.seven_signs_dungeons.offers.remove(&oid) {
        return false;
    }
    if !yes || !world.seven_signs_dungeons.active || has_other_dialog(world, client_id) {
        return false;
    }
    if crate::game_loop::space::teleport_list::scripted_teleport_refused(world, oid)
        || crate::game_loop::combat::has_attack_stance(world, oid)
        || world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&oid)
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sp::sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW,
        );
        return true;
    }
    crate::game_loop::space::teleport_list::go(world, client_id, oid, CATACOMBS_TELEPORT);
    true
}

fn enable_dungeons(ctx: &mut QuestCtx) {
    ctx.world.seven_signs_dungeons.active = true;
    for name in SPAWNS {
        crate::game_loop::npc::spawn_scripts::spawn_template_named(ctx.world, name);
    }
    let players: Vec<i32> = ctx.world.in_game_player_oids().collect();
    for oid in players {
        offer_teleport(ctx.world, oid);
    }
    ctx.add_timer("DISABLE", OPEN_FOR_MS, 0, 0);
}

fn disable_dungeons(ctx: &mut QuestCtx) {
    ctx.world.seven_signs_dungeons.active = false;
    ctx.world.seven_signs_dungeons.offers.clear();
    ctx.world.broadcast_to_all_online(&sp::ex_popup_event_hud(
        sp::POPUP_EVENT_HUD_CATACOMBS,
        false,
    ));
    for name in SPAWNS {
        crate::game_loop::npc::spawn_scripts::despawn_template_named(ctx.world, name);
    }
    schedule_next(ctx);
}

fn teleport_to_list(ctx: &mut QuestCtx, teleport_id: i32) {
    let Some((x, y, z)) = ctx
        .world
        .data
        .teleport_list
        .get(teleport_id)
        .map(|t| t.location())
    else {
        return;
    };
    let player = ctx.player;
    crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
}

pub struct SevenSignsDungeons;

impl QuestScript for SevenSignsDungeons {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SevenSignsDungeons"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/SevenSignsDungeons"
    }
    fn start_npcs(&self) -> &[i32] {
        &[31075, 31076, 31077, 31078, 31079, 31080]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[31075, 31076, 31077, 31078, 31079, 31080]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[31075, 31076, 31077, 31078, 31079, 31080]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        for (npc_id, (x, y, z)) in ZIGGURAT_SPAWNS {
            ctx.add_spawn(npc_id, (x, y, z, 0), false, 0, 0);
        }
        schedule_next(ctx);
        // Dungeons open 5 minutes after the 21:55 announcement and stay
        // open for 2 hours.
        crate::game_loop::upkeep::timeline::register_daily_event(
            ctx.world,
            "Seven Signs Dungeons (Catacombs)",
            crate::game_loop::upkeep::timeline::CATEGORY_EVENT,
            22,
            0,
            120,
        );
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            // `announce`.
            "ANNOUNCE" => {
                let world = &*ctx.world;
                world.broadcast_to_all_online(&sp::ex_popup_event_hud(
                    sp::POPUP_EVENT_HUD_CATACOMBS,
                    true,
                ));
                world.broadcast_to_all_online(&screen_message(FIVE_MINUTES_MESSAGE));
                ctx.add_timer("USE_TELEPORT_MESSAGE", SECOND_MESSAGE_DELAY_MS, 0, 0);
                ctx.add_timer("ENABLE", OPEN_DELAY_MS, 0, 0);
            }
            "USE_TELEPORT_MESSAGE" => {
                ctx.world
                    .broadcast_to_all_online(&screen_message(USE_TELEPORT_MESSAGE));
            }
            "ENABLE" => enable_dungeons(ctx),
            "DISABLE" => disable_dungeons(ctx),
            _ => {}
        }
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let npc_id = crate::game_loop::npc::npc_id_of(ctx.world, ctx.npc);
        let player = ctx.player;
        match event {
            "unavailable.html" => return Some(ctx.get_htm(event)),
            "ENTER" => {
                if let Some((x, y, z)) = lookup(&ENTER_TELEPORTS, npc_id)
                    && ctx.world.seven_signs_dungeons.active
                {
                    crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
                }
            }
            "EXIT" => {
                if let Some((x, y, z)) = lookup(&EXIT_TELEPORTS, npc_id) {
                    crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
                }
            }
            "GIRAN" if lookup(&ENTER_TELEPORTS, npc_id).is_some() => {
                teleport_to_list(ctx, GIRAN_TELEPORT_ID);
            }
            "ADEN" if lookup(&ENTER_TELEPORTS, npc_id).is_some() => {
                teleport_to_list(ctx, ADEN_TELEPORT_ID);
            }
            _ => {}
        }
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = match ctx.npc_id {
            31075 | 31077 | 31079 if ctx.world.seven_signs_dungeons.active => "active.html",
            31075 | 31077 | 31079 => "disabled.html",
            _ => "exit.html",
        };
        Some(ctx.get_htm(page))
    }
    fn on_login(&self, ctx: &mut QuestCtx) {
        if !ctx.world.seven_signs_dungeons.active || ctx.player == 0 {
            return;
        }
        let player = ctx.player;
        crate::game_loop::helpers::send_to_player(
            ctx.world,
            player,
            sp::ex_popup_event_hud(sp::POPUP_EVENT_HUD_CATACOMBS, true),
        );
        offer_teleport(ctx.world, player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-04 00:00 UTC.
    const MIDNIGHT: i64 = 1_793_750_400_000;

    #[test]
    fn the_announcement_is_the_next_21_55() {
        let at = MIDNIGHT + (21 * 60 + 55) * 60_000;
        assert_eq!(next_announce_at(MIDNIGHT + 5), at + 5);
        assert_eq!(next_announce_at(at + 1000), at + DAY_MS);
    }
}
