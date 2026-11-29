//! The Underground Labyrinth prison: Java `PrisonManager`, `Prisoner`,
//! `PrisonZone` and `clientpackets/prison`. A PK past `ReputationForZone1`,
//! or with `PKsForZone1`/`PKsForZone2` kills and negative reputation, is
//! sentenced to zone 1 or 2 and sent to the labyrinth. The sentence counts
//! down a minute at a time while the prisoner stands in the prison zone,
//! and ends with a release: reputation reset, out to the zone's release
//! point. A donation, or the guide's L-Coins, buys the release early.
//!
//! The prisoners are held server-wide (`World::prisoners`), online or not,
//! and written to `prisoners` only at shutdown.
//!
//! Java quirks kept:
//! - `PrisonManager.restorePrisoners` is never called and nothing else
//!   writes the table: a prisoner is read from it at their character
//!   select, and the shutdown replaces the table with the prisoners held,
//!   dropping every row not read since the start. With none held, the
//!   table is left alone.
//! - Only a character with negative reputation is looked up at select; one
//!   with none held or stored is sentenced there, its messages going to the
//!   character select.
//! - The sentencing checks the reputation, then the PK count, and can
//!   sentence twice; the later wins. The PK message's count is the zone 1
//!   count as a byte. A kill sentences past the reputation or with more
//!   than `PKsForZone1` kills, where the sentencing reads "at least".
//! - The release sets the zone's reputation points, which `MaxReputation`
//!   caps (to 0 on this dist).
//! - Anyone not a prisoner entering the prison zone is sent to zone 1's
//!   release point; a prisoner entering it is announced to every player on
//!   screen, with a sound.
//! - A prisoner leaving the prison zone is sent back to a fixed point, as
//!   `prison.xml` names no `defaultSpawnLoc`.
//! - The donation and the guide's L-Coin release are open to anyone holding
//!   a prisoner record, released or not: a released one pays again and is
//!   sent to the release point again. A character never sentenced pays the
//!   guide for nothing.
//! - `RequestPrisonUserInfo` echoes the client's values back.
//!
//! Not kept:
//! - Java sends the character-select sentencing messages before the
//!   character is chosen; the port sends them at the same moment, to the
//!   lobby session.

use commons::network::PacketReader;

use crate::db::PrisonerRow;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{self, send_message, send_to_client};
use crate::model::components::player::{PrisonSentenceTask, Prisoner, PrisonerInfo};
use crate::model::components::space::ZoneFlags;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// The sentence's beat: a minute.
const MINUTE_TICKS: u64 = 600;
/// `PrisonZone.onExit`'s fallback, with no `defaultSpawnLoc`.
const LABYRINTH: (i32, i32, i32) = (-77371, -46372, -11499);
/// `teleToLocation(…, 250)`.
const TELEPORT_OFFSET: i32 = 250;

/// `Player.isPrisoner`.
pub(crate) fn is_prisoner(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<PrisonerInfo>(&oid)
        .is_some_and(|p| p.0.sentence_time != 0)
}

/// The refusal the teleports, the quest teleport, the timed hunting zones
/// and the olympiad give a prisoner.
pub(crate) fn refuse_prisoner(world: &World, client_id: u32, oid: i32) -> bool {
    if !is_prisoner(world, oid) {
        return false;
    }
    helpers::send_sm_bare_to_client(
        world,
        client_id,
        sm_ids::YOU_CANNOT_USE_THIS_FUNCTION_IN_THE_UNDERGROUND_LABYRINTH,
    );
    true
}

/// `getEntranceLocById`.
fn entrance(world: &World, zone_id: i32) -> (i32, i32, i32) {
    let cfg = &world.cfg.prison;
    if zone_id == 2 {
        cfg.entrance_zone2
    } else {
        cfg.entrance_zone1
    }
}

/// `getReleaseLoc`.
fn release_loc(world: &World, zone_id: i32) -> (i32, i32, i32) {
    let cfg = &world.cfg.prison;
    if zone_id == 2 {
        cfg.release_zone2
    } else {
        cfg.release_zone1
    }
}

/// `getRepPointsReceived`.
fn rep_points(world: &World, zone_id: i32) -> i32 {
    let cfg = &world.cfg.prison;
    if zone_id == 2 {
        cfg.rep_points_zone2
    } else {
        cfg.rep_points_zone1
    }
}

/// `new Prisoner(charId, zoneId, sentenceTime, …)`: `loadBailHolder`'s
/// donation bail by zone.
fn new_prisoner(world: &World, char_id: i32, zone_id: i32, sentence: i64, spent: i64) -> Prisoner {
    let cfg = &world.cfg.prison;
    let donation = match zone_id {
        1 => cfg.donation_bail_zone1,
        2 => cfg.donation_bail_zone2,
        _ => (57, 2_000_000_000),
    };
    Prisoner {
        char_id,
        zone_id,
        sentence_time: sentence,
        time_spent: spent,
        donation: Some(donation),
    }
}

/// `processPK`'s sentences: `(zone, message)`, in order; a later one
/// replaces an earlier.
fn sentences(world: &World, reputation: i32, pk_kills: i32) -> Vec<(i32, Vec<u8>)> {
    let cfg = &world.cfg.prison;
    let mut out = Vec::new();
    if i64::from(reputation) <= cfg.reputation_zone1 {
        out.push((
            1,
            sp::system_message_with(
                sm_ids::YOUR_REPUTATION_HAS_REACHED_S1_YOU_LL_BE_TELEPORTED_TO_THE_UNDERGROUND_LABYRINTH,
                &[SmParam::Int(cfg.reputation_zone1 as i32)],
            ),
        ));
    }
    let pk_message = || {
        sp::system_message_with(
            sm_ids::YOUR_REPUTATION_HAS_REACHED_S1_OR_YOUR_PK_COUNTER_IS_S2_OR_LESS_SO_YOU_ARE_TELEPORTED_TO_THE_UNDERGROUND_LABYRINTH,
            &[SmParam::Int(reputation), SmParam::Byte(cfg.pk_zone1)],
        )
    };
    if pk_kills >= cfg.pk_zone2 && reputation < 0 {
        out.push((2, pk_message()));
    } else if pk_kills >= cfg.pk_zone1 && reputation < 0 {
        out.push((1, pk_message()));
    }
    out
}

fn sentence_time(world: &World, zone_id: i32) -> i64 {
    if zone_id == 2 {
        world.cfg.prison.sentence_zone2
    } else {
        world.cfg.prison.sentence_zone1
    }
}

/// `processPK(player, true)`: sentenced while online, sent in at once.
fn process_pk_online(world: &mut World, oid: i32) {
    let Some((reputation, pk_kills)) = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| (p.reputation, p.pk_kills))
    else {
        return;
    };
    for (zone_id, message) in sentences(world, reputation, pk_kills) {
        let prisoner = new_prisoner(world, oid, zone_id, sentence_time(world, zone_id), 0);
        world.objects.add_components(&oid, PrisonerInfo(prisoner));
        world.prisoners.insert(oid, prisoner);
        if world.olympiad.is_registered(oid) {
            crate::game_loop::olympiad::unregister(world, oid);
        }
        let (x, y, z) = entrance(world, zone_id);
        let span = TELEPORT_OFFSET * 2 + 1;
        let (x, y) = (
            x - TELEPORT_OFFSET + world.roll(span),
            y - TELEPORT_OFFSET + world.roll(span),
        );
        crate::game_loop::death::teleport_player(world, oid, x, y, z);
        helpers::send_to_player(world, oid, message);
    }
}

/// `PrisonManager.loadPrisoner` at character select: a prisoner held or
/// stored is placed at their zone's entrance; anyone else with negative
/// reputation is sentenced there.
pub(crate) fn load_on_select(
    world: &mut World,
    client_id: u32,
    bundle: &mut crate::model::PlayerData,
    row: Option<PrisonerRow>,
) {
    if !world.cfg.prison.enabled || bundle.player.reputation >= 0 {
        return;
    }
    let oid = bundle.player.object_id;
    let place = |world: &World, bundle: &mut crate::model::PlayerData, zone_id: i32| {
        let (x, y, z) = entrance(world, zone_id);
        bundle.position.x = x;
        bundle.position.y = y;
        bundle.position.z = z;
    };
    if let Some(&prisoner) = world.prisoners.get(&oid) {
        bundle.prisoner = PrisonerInfo(prisoner);
        place(world, bundle, prisoner.zone_id);
        return;
    }
    if let Some(r) = row {
        let prisoner = new_prisoner(world, r.char_id, r.zone_id, r.sentence_time, r.time_spent);
        bundle.prisoner = PrisonerInfo(prisoner);
        place(world, bundle, r.zone_id);
        world.prisoners.insert(oid, prisoner);
        return;
    }
    let (reputation, pk_kills) = (bundle.player.reputation, bundle.player.pk_kills);
    for (zone_id, message) in sentences(world, reputation, pk_kills) {
        let prisoner = new_prisoner(world, oid, zone_id, sentence_time(world, zone_id), 0);
        bundle.prisoner = PrisonerInfo(prisoner);
        world.prisoners.insert(oid, prisoner);
        place(world, bundle, zone_id);
        send_to_client(world, client_id, message);
    }
}

/// `onPlayerKill`'s PK branch, with the prison on: sentenced, or warned.
pub(crate) fn on_pk(world: &mut World, oid: i32) {
    if !world.cfg.prison.enabled {
        return;
    }
    let Some((reputation, pk_kills)) = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| (p.reputation, p.pk_kills))
    else {
        return;
    };
    let cfg = &world.cfg.prison;
    if i64::from(reputation) <= cfg.reputation_zone1 || pk_kills > cfg.pk_zone1 {
        process_pk_online(world, oid);
    } else {
        helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::IF_YOUR_REPUTATION_REACHES_S1_OR_YOUR_PK_COUNTER_IS_S2_OR_LESS_YOU_WILL_BE_TELEPORTED_TO_THE_UNDERGROUND_LABYRINTH,
            &[
                SmParam::Int(cfg.reputation_zone1 as i32),
                SmParam::Byte(cfg.pk_zone1),
            ],
        );
    }
}

/// Write the player's prisoner through to the world's, while held there.
fn sync(world: &mut World, oid: i32) {
    let Some(info) = world
        .objects
        .get_component::<PrisonerInfo>(&oid)
        .map(|p| p.0)
    else {
        return;
    };
    if let Some(held) = world.prisoners.get_mut(&oid) {
        *held = info;
    }
}

/// `PrisonZone.onEnter`/`onExit`, edge-triggered off the geometry.
pub(crate) fn on_zone_change(world: &mut World, oid: i32, was: bool, now: bool) {
    if was == now {
        return;
    }
    if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&oid) {
        f.prison = now;
    }
    let prisoner = is_prisoner(world, oid);
    if now {
        if !prisoner {
            let (x, y, z) = release_loc(world, 1);
            crate::game_loop::death::teleport_player(world, oid, x, y, z);
            return;
        }
        start_timer(world, oid);
        let name = helpers::player_name_or_empty(world, oid);
        world.broadcast_to_all_online(&sp::ex_show_screen_message(
            &format!("{name}, Underground Labyrinth is available."),
            2,
            10_000,
        ));
        world.broadcast_to_all_online(&sp::play_sound("systemmsg_eu.17"));
        return;
    }
    if prisoner {
        world.objects.remove_component::<PrisonSentenceTask>(&oid);
        let (x, y, z) = LABYRINTH;
        crate::game_loop::death::teleport_player(world, oid, x, y, z);
    }
}

/// `startSentenceTimer`.
fn start_timer(world: &mut World, oid: i32) {
    let seq = world.next_request_seq();
    world
        .objects
        .add_components(&oid, PrisonSentenceTask { seq });
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::PrisonSentenceMinute {
            player_oid: oid,
            seq,
        },
    );
}

/// One beat of the sentence: a minute served, the time left, and the
/// release when it is over.
pub(crate) fn handle_minute(world: &mut World, oid: i32, seq: u64) {
    if world
        .objects
        .get_component::<PrisonSentenceTask>(&oid)
        .is_none_or(|t| t.seq != seq)
    {
        return;
    }
    let Some(info) = world
        .objects
        .get_component_mut::<PrisonerInfo>(&oid)
        .map(|p| {
            p.0.time_spent += 60_000;
            p.0
        })
    else {
        return;
    };
    sync(world, oid);
    let Some(client_id) = helpers::client_for_player(world, oid) else {
        return;
    };
    send_message(
        world,
        client_id,
        &format!(
            "Time left in Underground Labyrinth: {} minutes.",
            (info.sentence_time - info.time_spent) / 60_000
        ),
    );
    if info.time_spent >= info.sentence_time {
        send_message(
            world,
            client_id,
            "Your time in Underground Labyrinth is over, next time be careful!",
        );
        process_freedom(world, oid, true);
        world.objects.remove_component::<PrisonSentenceTask>(&oid);
        return;
    }
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::PrisonSentenceMinute {
            player_oid: oid,
            seq,
        },
    );
}

/// `Prisoner.processFreedom`: for the prisoner record's character, if
/// online: the sentence cleared, the reputation set, out to the release
/// point.
pub(crate) fn process_freedom(world: &mut World, oid: i32, from_timer: bool) {
    let Some(info) = world
        .objects
        .get_component::<PrisonerInfo>(&oid)
        .map(|p| p.0)
    else {
        return;
    };
    let char_id = info.char_id;
    if !world
        .objects
        .has_component::<crate::model::Player>(&char_id)
    {
        return;
    }
    let zone_id = info.zone_id;
    if let Some(p) = world.objects.get_component_mut::<PrisonerInfo>(&char_id) {
        p.0.sentence_time = 0;
        p.0.time_spent = 0;
    }
    set_reputation(world, char_id, rep_points(world, zone_id));
    let (x, y, z) = release_loc(world, zone_id);
    let span = TELEPORT_OFFSET * 2 + 1;
    let (x, y) = (
        x - TELEPORT_OFFSET + world.roll(span),
        y - TELEPORT_OFFSET + world.roll(span),
    );
    crate::game_loop::death::teleport_player(world, char_id, x, y, z);
    if let Some(p) = world.objects.get_component_mut::<PrisonerInfo>(&char_id) {
        p.0.zone_id = 0;
    }
    world.prisoners.remove(&char_id);
    if !from_timer {
        world
            .objects
            .remove_component::<PrisonSentenceTask>(&char_id);
    }
}

/// `Player.setReputation`, capped by `MaxReputation`: the new value, the
/// line to the player, the social block and the relation to onlookers, the PK
/// list, and the penalty level the reputation calls for.
pub(crate) fn set_reputation(world: &mut World, oid: i32, value: i32) {
    let value = value.min(world.cfg.pvp.max_reputation);
    let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&oid)
    else {
        return;
    };
    if p.reputation == value {
        return;
    }
    let before = p.reputation;
    p.reputation = value;
    crate::game_loop::combat::pvp::update_pvp_title_and_color(world, oid, false);
    helpers::send_sm_to_player(
        world,
        oid,
        crate::network::server_packets::sm_ids::YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1,
        &[crate::network::server_packets::SmParam::Int(value)],
    );
    crate::game_loop::character::player_info::broadcast_user_info_types(
        world,
        oid,
        &[crate::enums::UserInfoType::Social],
    );
    crate::game_loop::character::pk_penalty::on_reputation_set(world, oid, before);
    crate::game_loop::character::pk_penalty::apply_karma_penalty(world, oid);
}

/// `RequestPrisonUserDonation` (`requestFreedomByDonation`): the zone's
/// donation bail for the release. Nothing for a character never sentenced.
pub(crate) fn handle_donation(world: &mut World, client_id: u32, _body: &[u8]) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some((item_id, count)) = world
        .objects
        .get_component::<PrisonerInfo>(&oid)
        .and_then(|p| p.0.donation)
    else {
        return;
    };
    if !inventory::destroy_item_by_item_id(world, client_id, oid, item_id, count, true) {
        send_to_client(world, client_id, sp::ex_prison_user_donation(false));
        return;
    }
    process_freedom(world, oid, false);
    send_to_client(world, client_id, sp::ex_prison_user_donation(true));
}

/// `RequestPrisonUserInfo`: the client's values, back.
pub(crate) fn handle_user_info(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(prison_type), Some(item_amount), Some(remain)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    if world.player_oid(client_id).is_none() {
        return;
    }
    send_to_client(
        world,
        client_id,
        sp::ex_prison_user_info(prison_type, item_amount, remain),
    );
}

/// `PrisonManager.savePrisoners` at shutdown, with the prison on.
pub(crate) fn store_on_shutdown(world: &World) {
    if !world.cfg.prison.enabled || world.prisoners.is_empty() {
        return;
    }
    let rows = world
        .prisoners
        .iter()
        .map(|(&char_id, p)| PrisonerRow {
            char_id,
            zone_id: p.zone_id,
            sentence_time: p.sentence_time,
            time_spent: p.time_spent,
        })
        .collect();
    let _ = world
        .db
        .send(crate::db::DbCommand::ReplacePrisoners { rows });
}
