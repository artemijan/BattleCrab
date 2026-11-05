//! Fake players — NPCs drawn as players (`Custom/FakePlayers.ini`, off on
//! this dist). Port of `FakePlayerInfo`'s sender side, `FakePlayerChatManager`,
//! the `PvpFlaggingStopTask` script and the `isFakePlayer()` branches the
//! creature code shares.
//!
//! A fake player is an NPC whose template carries `<fakePlayer>`; with
//! `EnableFakePlayers` off no such template loads, so every check here is
//! false without reading the config.

use crate::data::fake_player_data::{FakePlayerHolder, SearchMethod};
use crate::game_loop::helpers;
use crate::model::components::combat::{FakePlayerFlagEvent, FakePlayerFlagTimers};
use crate::model::components::space::{Collision, Position};
use crate::model::components::stats::{CombatStats, Speeds, Vitals};
use crate::model::npc::Npc;
use crate::network::server_packets;
use crate::world::World;
use rand::RngExt;

/// Java `MIN_DELAY`/`MAX_DELAY` — a whisper is answered 5–15 s later.
const MIN_DELAY_MS: i32 = 5000;
const MAX_DELAY_MS: i32 = 15000;

/// `Npc.getTemplate().getFakePlayerInfo()` — `None` for a player, an object
/// that is gone, or an ordinary NPC.
pub(crate) fn holder(world: &World, object_id: i32) -> Option<&FakePlayerHolder> {
    world
        .objects
        .get_component::<Npc>(&object_id)?
        .template(world)?
        .fake_player
        .as_deref()
}

/// `WorldObject.isFakePlayer()`.
pub(crate) fn is_fake_player(world: &World, object_id: i32) -> bool {
    holder(world, object_id).is_some()
}

/// `FakePlayerData.getProperName(name)`. Java's name maps fill only while
/// the fake player templates load, i.e. with `EnableFakePlayers` on; the
/// config gate keeps a datapack loaded with them (the test fixtures) from
/// answering while it is off.
pub(crate) fn proper_name(world: &World, name: &str) -> Option<String> {
    if !world.cfg.fake_players.enabled {
        return None;
    }
    world
        .data
        .npc_data
        .fake_player_proper_name(name)
        .map(str::to_string)
}

/// `FakePlayerData.isTalkable(name)`, answering with the proper name.
pub(crate) fn talkable_name(world: &World, name: &str) -> Option<String> {
    if !world.data.npc_data.is_talkable_fake_player(name) {
        return None;
    }
    proper_name(world, name)
}

/// `new FakePlayerInfo(npc)`.
pub(crate) fn info_packet(world: &World, object_id: i32) -> Option<Vec<u8>> {
    let npc = world.objects.get_component::<Npc>(&object_id)?;
    let t = npc.template(world)?;
    let holder = t.fake_player.as_deref()?;
    let pos = world.objects.get_component::<Position>(&object_id)?;
    let vitals = world.objects.get_component::<Vitals>(&object_id)?;
    let speeds = world.objects.get_component::<Speeds>(&object_id)?;
    let combat = world
        .objects
        .get_component::<CombatStats>(&object_id)
        .copied()
        .unwrap_or_default();
    let collision = world
        .objects
        .get_component::<Collision>(&object_id)
        .map_or((t.collision_radius, t.collision_height), |c| {
            (c.radius, c.height)
        });
    let visuals = crate::game_loop::abnormal::visual_effects(world, object_id);
    // `_additionalAbnormalVisualEffects`: stealth for a hidden NPC, and each
    // team's configured effect on its own.
    let mut additional = Vec::new();
    let stealth = crate::model::skill::abnormal::STEALTH_CLIENT_ID;
    if crate::game_loop::space::visibility::is_hidden(world, object_id)
        && !visuals.contains(&stealth)
    {
        additional.push(stealth);
    }
    let general = &world.cfg.general;
    let team_effect = match npc.team {
        1 => general.blue_team_abnormal_effect,
        2 => general.red_team_abnormal_effect,
        _ => None,
    };
    if let Some(id) = team_effect
        && !visuals.contains(&id)
    {
        additional.push(id);
    }
    let clan = world.clans.get(&holder.clan_id).map(|c| {
        [
            holder.clan_id,
            c.crest_id,
            c.ally_id,
            c.ally_crest_id,
            c.crest_large_id,
        ]
    });
    let title = npc.title_override.as_deref().unwrap_or(&t.title);
    Some(server_packets::fake_player_info(
        &server_packets::FakePlayerInfoState {
            object_id,
            pos: (pos.x, pos.y, pos.z, pos.heading),
            m_atk_spd: combat.m_atk_spd,
            p_atk_spd: combat.p_atk_spd,
            speeds,
            atk_speed_multiplier: combat.client_atk_speed_multiplier(),
            collision,
            race: t.race.unwrap_or(0),
            is_female: t.is_female,
            holder,
            visuals: &visuals,
            additional_visuals: &additional,
            clan,
            name: &t.name,
            title,
            script_value: npc.script_value,
            reputation: npc.reputation,
            in_combat: crate::game_loop::combat::has_attack_stance(world, object_id),
            in_water: in_water(world, pos),
            team: npc.team,
            cur_hp: vitals.cur_hp,
            max_hp: vitals.max_hp,
            cur_mp: vitals.cur_mp,
            max_mp: vitals.max_mp,
            alike_dead: vitals.dead,
            server_id: world.login.server_id.unwrap_or_default(),
        },
    ))
}

/// `npc.isInsideZone(ZoneId.WATER)`, read off the position — NPCs carry no
/// zone flags.
fn in_water(world: &World, pos: &Position) -> bool {
    world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z)
        .any(|z| z.kind == crate::data::zone_data::ZoneKind::Water)
}

/// `Npc.broadcastInfo`'s store sign: a fake player with a sell (1) or buy (3)
/// store type and a message shows it above its head.
pub(crate) fn store_message_packet(world: &World, object_id: i32) -> Option<Vec<u8>> {
    let holder = holder(world, object_id)?;
    if holder.private_store_message.is_empty() {
        return None;
    }
    match holder.private_store_type {
        1 => Some(server_packets::msg_sell(
            object_id,
            &holder.private_store_message,
        )),
        3 => Some(server_packets::msg_buy(
            object_id,
            &holder.private_store_message,
        )),
        _ => None,
    }
}

/// `SpawnTable.getAnySpawn(npcId).getLastSpawn()` for the fake player called
/// `fpc_name` — the live NPC object, if one stands in the world.
fn last_spawn(world: &World, fpc_name: &str) -> Option<i32> {
    let npc_id = world.data.npc_data.fake_player_by_name(fpc_name)?.id;
    world.npcs_with_id(npc_id).first().copied()
}

/// `GeoEngine.canSeeTarget(a, b)` between two objects' positions.
fn can_see(world: &World, a: i32, b: i32) -> bool {
    let pos = |oid| crate::game_loop::space::position::pos_of(world, oid);
    let (Some((x, y, z)), Some((tx, ty, tz))) = (pos(a), pos(b)) else {
        return false;
    };
    world.geo.can_see_target(x, y, z, tx, ty, tz)
}

/// `FakePlayerChatManager.manageChat` — answer `message` from `fpc_name`
/// after 5–15 s.
pub(crate) fn manage_chat(world: &mut World, player_oid: i32, fpc_name: &str, message: &str) {
    let delay = world
        .rng
        .borrow_mut()
        .random_range(MIN_DELAY_MS..=MAX_DELAY_MS);
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(delay),
        crate::scheduler::ScheduledTask::FakePlayerChat {
            player_oid,
            fpc_name: fpc_name.to_string(),
            message: message.to_string(),
        },
    );
}

/// `FakePlayerChatManager.manageResponce`.
pub(crate) fn on_chat_task(world: &mut World, player_oid: i32, fpc_name: &str, message: &str) {
    if world
        .objects
        .get_component::<crate::model::Player>(&player_oid)
        .is_none()
    {
        return;
    }
    let text = message.to_lowercase();

    // The tricky question.
    if text.contains("can you see me")
        && let Some(npc_oid) = last_spawn(world, fpc_name)
    {
        let answer = {
            let mut rng = world.rng.borrow_mut();
            let mut pick = |a: &'static str, b: &'static str, c: &'static str| {
                if rng.random_bool(0.5) {
                    a
                } else if rng.random_bool(0.5) {
                    b
                } else {
                    c
                }
            };
            let npc_pos = world.objects.get_component::<Position>(&npc_oid).copied();
            let player_pos = world
                .objects
                .get_component::<Position>(&player_oid)
                .copied();
            let near = match (npc_pos, player_pos) {
                (Some(n), Some(p)) => {
                    let (dx, dy) = ((n.x - p.x) as f64, (n.y - p.y) as f64);
                    (dx * dx + dy * dy).sqrt() < 3000.0
                }
                _ => false,
            };
            if near {
                let seen = can_see(world, npc_oid, player_oid)
                    && !crate::game_loop::space::visibility::is_hidden(world, player_oid);
                if seen {
                    pick("i am not blind", "of course i can", "yes")
                } else {
                    pick(
                        "i know you are around",
                        "not at the moment :P",
                        "no, where are you?",
                    )
                }
            } else {
                pick("nope, can't see you", "nope", "no")
            }
        };
        send_chat(world, player_oid, fpc_name, answer);
        return;
    }

    let mut answers: Vec<String> = Vec::new();
    for holder in &world.data.fake_player_chat.messages {
        if holder.fpc_name != fpc_name && holder.fpc_name != "ALL" {
            continue;
        }
        let first = holder.search_text.first().map_or("", String::as_str);
        let matched = match holder.search_method {
            SearchMethod::Equals => text == first,
            SearchMethod::StartsWith => text.starts_with(first),
            SearchMethod::Contains => holder.search_text.iter().all(|w| text.contains(w.as_str())),
            SearchMethod::Other => false,
        };
        if matched {
            let i = world.rng.borrow_mut().random_range(0..holder.answers.len());
            answers.push(holder.answers[i].clone());
        }
    }
    // Java answers once per matching line, in file order.
    for answer in answers {
        send_chat(world, player_oid, fpc_name, &answer);
    }
}

/// `FakePlayerChatManager.sendChat` — a whisper from the fake player, sent
/// only while it stands in the world.
pub(crate) fn send_chat(world: &World, player_oid: i32, fpc_name: &str, message: &str) {
    let Some(npc_oid) = last_spawn(world, fpc_name) else {
        return;
    };
    // A fake player's whisper carries the player tail: a zero relation mask,
    // so its level follows.
    let level = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .and_then(|n| n.template(world))
        .map_or(0, |t| t.level);
    helpers::send_to_player(
        world,
        player_oid,
        server_packets::creature_say(
            npc_oid,
            crate::enums::ChatType::Whisper,
            fpc_name,
            message,
            Some((0, level)),
            None,
        ),
    );
}

/// `AdminFakePlayers`' `//fakechat <player> <fpcName> <message…>` — a whisper
/// to `player` that seems to come from the fake player. Java joins the words
/// with a trailing space, and reports the message sent even when the fake
/// player stands nowhere (so nothing went out).
pub(crate) fn admin_fakechat(world: &mut World, client_id: u32, args: &[&str]) {
    if args.len() < 3 {
        helpers::send_message(
            world,
            client_id,
            "Usage: //fakechat playername fpcname message",
        );
        return;
    }
    let Some((_, player_oid)) = crate::game_loop::party::find_player_by_name(world, args[0]) else {
        helpers::send_message(world, client_id, "Player not found.");
        return;
    };
    let Some(fpc_name) = proper_name(world, args[1]) else {
        helpers::send_message(world, client_id, "Fake player not found.");
        return;
    };
    let message: String = args[2..].iter().map(|w| format!("{w} ")).collect();
    send_chat(world, player_oid, &fpc_name, &message);
    helpers::send_message(world, client_id, "Your message has been sent.");
}

/// Java `Player.isProcessingRequest()`.
pub(crate) fn is_processing_request(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::components::social::PendingRequest>(&object_id)
}

/// `ThreadPool.schedule(() -> scheduleDeny(…), 10000); player.blockRequest();`
/// — the request a fake player will never answer.
pub(crate) fn block_request_and_deny(
    world: &mut World,
    object_id: i32,
    request: crate::model::components::social::FakePlayerRequest,
) {
    use crate::model::components::social::{PendingRequest, RequestKind};
    let seq = world.next_request_seq();
    world.objects.add_components(
        &object_id,
        PendingRequest {
            kind: RequestKind::FakePlayer,
            other: 0,
            answerer: false,
            seq,
        },
    );
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(DENY_DELAY_MS),
        crate::scheduler::ScheduledTask::FakePlayerDeny {
            object_id,
            seq,
            request,
        },
    );
    // `_requestExpireTime`: the block lapses on its own after
    // `REQUEST_TIMEOUT` even when the denial never clears it.
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(REQUEST_TIMEOUT_MS),
        crate::scheduler::ScheduledTask::RequestTimeout { object_id, seq },
    );
}

/// Java's `scheduleDeny` delay.
const DENY_DELAY_MS: i32 = 10_000;
/// `Player.REQUEST_TIMEOUT` (15 s).
const REQUEST_TIMEOUT_MS: i32 = 15_000;

/// `scheduleDeny`: the refusal, then `onTransactionResponse()`.
pub(crate) fn on_deny(
    world: &mut World,
    object_id: i32,
    seq: u64,
    request: crate::model::components::social::FakePlayerRequest,
) {
    use crate::model::components::social::{FakePlayerRequest, PendingRequest};
    use crate::network::server_packets::SmParam;
    use crate::network::server_packets::sm_ids;
    if world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_none()
    {
        return;
    }
    let (id, name) = match request {
        FakePlayerRequest::Party => {
            let in_party = world
                .objects
                .has_component::<crate::model::components::social::PartyRef>(&object_id);
            let id = if in_party {
                sm_ids::THE_PLAYER_DECLINED_TO_JOIN_YOUR_PARTY
            } else {
                sm_ids::THE_PARTY_HAS_DISPERSED
            };
            (id, None)
        }
        FakePlayerRequest::Trade { name } => {
            (sm_ids::C1_HAS_DENIED_YOUR_REQUEST_TO_TRADE, Some(name))
        }
        FakePlayerRequest::Duel { name } => {
            (sm_ids::C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL, Some(name))
        }
        FakePlayerRequest::Friend => (sm_ids::YOU_HAVE_FAILED_TO_ADD_A_FRIEND, None),
        FakePlayerRequest::Clan => {
            // `player.getTarget().getName()` read when the denial fires: with
            // no target Java's task dies on the null, sending nothing and
            // leaving the block to lapse.
            let target = crate::game_loop::combat::target::current(world, object_id);
            let Some(name) =
                target.and_then(|t| crate::game_loop::helpers::maybe_object_name(world, t))
            else {
                return;
            };
            (
                sm_ids::S1_DID_NOT_RESPOND_INVITATION_TO_THE_CLAN_HAS_BEEN_CANCELLED,
                Some(name),
            )
        }
        FakePlayerRequest::CoupleAction => {
            (sm_ids::THE_COUPLE_ACTION_REQUEST_HAS_BEEN_DENIED, None)
        }
    };
    let params: Vec<SmParam> = name.into_iter().map(SmParam::Text).collect();
    helpers::send_sm_to_player(world, object_id, id, &params);
    if world
        .objects
        .get_component::<PendingRequest>(&object_id)
        .is_some_and(|r| r.seq == seq)
    {
        world.objects.remove_component::<PendingRequest>(&object_id);
    }
}

/// `World.getFirstVisibleObjectInRange(player, Npc.class, range, npc ->
/// npc.getName().equals(name)) != null` — the trade and duel distance checks
/// against a fake player.
pub(crate) fn named_npc_in_range(world: &World, player_oid: i32, name: &str, range: i32) -> bool {
    use crate::game_loop::helpers::instance_of;
    use crate::game_loop::space::position::{maybe_position, region_cell_of};
    let (Some(region), Some(origin)) = (
        region_cell_of(world, player_oid),
        maybe_position(world, player_oid),
    ) else {
        return false;
    };
    let instance = instance_of(world, player_oid);
    world.npcs_visible_from(region).into_iter().any(|oid| {
        instance_of(world, oid) == instance
            && world
                .objects
                .get_component::<Npc>(&oid)
                .and_then(|n| n.template(world))
                .is_some_and(|t| t.name == name)
            && maybe_position(world, oid).is_some_and(|q| {
                let (dx, dy, dz) = (
                    f64::from(q.x - origin.x),
                    f64::from(q.y - origin.y),
                    f64::from(q.z - origin.z),
                );
                (dx * dx + dy * dy + dz * dz).sqrt() <= f64::from(range)
            })
    })
}

/// `PvpFlaggingStopTask`'s `REMOVE_FLAG` delay, and how long before
/// `PvpNormalTime` runs out the flag starts blinking.
const FLAG_BLINK_MS: i32 = 20_000;
/// `FLAG_CHECK`'s period.
const FLAG_CHECK_MS: i32 = 5_000;

/// The fake player struck (`Creature.doAutoAttack`) or cast at
/// (`SkillCaster.callSkill`) a playable or another fake player: with
/// `FakePlayerAutoAttackable` off it flags itself (script value 1) and starts
/// the `PvpFlaggingStopTask` check.
pub(crate) fn on_attack(world: &mut World, npc_oid: i32, target_oid: i32) {
    if world.cfg.fake_players.auto_attackable || !is_fake_player(world, npc_oid) {
        return;
    }
    if !helpers::is_playable(world, target_oid) && !is_fake_player(world, target_oid) {
        return;
    }
    let Some(npc) = world.objects.get_component_mut::<Npc>(&npc_oid) else {
        return;
    };
    if npc.script_value == 1 {
        return;
    }
    npc.script_value = 1; // in combat
    crate::game_loop::npc::broadcast_npc_info(world, npc_oid);
    on_flag_event(world, npc_oid, FakePlayerFlagEvent::Check);
}

/// `npc.getTarget()`: what the AI attacks — the intention's target, else the
/// most hated.
fn npc_target(world: &World, npc_oid: i32) -> Option<i32> {
    let set = world
        .objects
        .get_component::<crate::model::npc::NpcAi>(&npc_oid)
        .map_or(0, |ai| ai.target);
    if set != 0 {
        return Some(set);
    }
    world
        .objects
        .get_component::<crate::model::npc::AggroList>(&npc_oid)
        .and_then(|a| a.most_hated())
}

fn timer_slot(timers: &mut FakePlayerFlagTimers, event: FakePlayerFlagEvent) -> &mut Option<u64> {
    match event {
        FakePlayerFlagEvent::Check => &mut timers.check,
        FakePlayerFlagEvent::Finish => &mut timers.finish,
        FakePlayerFlagEvent::Remove => &mut timers.remove,
    }
}

/// `startQuestTimer(name, delay, npc, null)` — a no-op while one is pending.
fn start_flag_timer(world: &mut World, npc_oid: i32, event: FakePlayerFlagEvent, delay_ms: i32) {
    let seq = world.next_request_seq();
    let mut timers = world
        .objects
        .get_component::<FakePlayerFlagTimers>(&npc_oid)
        .copied()
        .unwrap_or_default();
    let slot = timer_slot(&mut timers, event);
    if slot.is_some() {
        return;
    }
    *slot = Some(seq);
    world.objects.add_components(&npc_oid, timers);
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(delay_ms),
        crate::scheduler::ScheduledTask::FakePlayerFlag {
            npc_oid,
            event,
            seq,
        },
    );
}

/// `cancelQuestTimer(name, npc, null)`.
fn cancel_flag_timer(world: &mut World, npc_oid: i32, event: FakePlayerFlagEvent) {
    if let Some(timers) = world
        .objects
        .get_component_mut::<FakePlayerFlagTimers>(&npc_oid)
    {
        *timer_slot(timers, event) = None;
    }
}

/// A `PvpFlaggingStopTask` timer fired: dropped first, then run.
pub(crate) fn on_flag_timer(world: &mut World, npc_oid: i32, event: FakePlayerFlagEvent, seq: u64) {
    let Some(timers) = world
        .objects
        .get_component_mut::<FakePlayerFlagTimers>(&npc_oid)
    else {
        return;
    };
    let slot = timer_slot(timers, event);
    if *slot != Some(seq) {
        return;
    }
    *slot = None;
    on_flag_event(world, npc_oid, event);
}

/// `PvpFlaggingStopTask.onEvent`.
fn on_flag_event(world: &mut World, npc_oid: i32, event: FakePlayerFlagEvent) {
    if !world.objects.has_component::<Npc>(&npc_oid) {
        return;
    }
    if helpers::is_dead(world, npc_oid) {
        cancel_flag_timer(world, npc_oid, FakePlayerFlagEvent::Check);
        cancel_flag_timer(world, npc_oid, FakePlayerFlagEvent::Finish);
        cancel_flag_timer(world, npc_oid, FakePlayerFlagEvent::Remove);
        return;
    }
    let script_value = |world: &World| {
        world
            .objects
            .get_component::<Npc>(&npc_oid)
            .map_or(0, |n| n.script_value)
    };
    let set_script_value = |world: &mut World, value: i32| {
        if let Some(npc) = world.objects.get_component_mut::<Npc>(&npc_oid) {
            npc.script_value = value;
        }
    };
    match event {
        FakePlayerFlagEvent::Check => {
            let fighting = npc_target(world, npc_oid)
                .is_some_and(|t| helpers::is_playable(world, t) || is_fake_player(world, t));
            if fighting {
                set_script_value(world, 1); // in combat
                cancel_flag_timer(world, npc_oid, FakePlayerFlagEvent::Finish);
                cancel_flag_timer(world, npc_oid, FakePlayerFlagEvent::Remove);
                let finish = world.cfg.pvp.pvp_normal_time_ms - FLAG_BLINK_MS;
                start_flag_timer(world, npc_oid, FakePlayerFlagEvent::Finish, finish);
                start_flag_timer(world, npc_oid, FakePlayerFlagEvent::Check, FLAG_CHECK_MS);
            }
        }
        FakePlayerFlagEvent::Finish => {
            if script_value(world) == 1 {
                set_script_value(world, 2); // blink status
                crate::game_loop::npc::broadcast_npc_info(world, npc_oid);
                start_flag_timer(world, npc_oid, FakePlayerFlagEvent::Remove, FLAG_BLINK_MS);
            }
        }
        FakePlayerFlagEvent::Remove => {
            if script_value(world) == 2 {
                set_script_value(world, 0); // not in combat
                crate::game_loop::npc::broadcast_npc_info(world, npc_oid);
            }
        }
    }
}

/// `Npc.doDie`'s fake-player block: a playable that kills an unflagged
/// (`scriptValue` 0), lawful fake player turns PK under `FakePlayerKillKarma`;
/// killing a flagged or red one counts as PvP under `FakePlayerKillPvp`. Each
/// arm pays its `Custom/PvpRewardItem.ini` item and makes its
/// `Custom/PvpAnnounce.ini` line.
///
/// Java quirks kept: the karma uses `calculateKarmaGain(pk, isSummon)` with no
/// PvP-zone or prison check, and the PK arm runs no `onPlayerKill`.
pub(crate) fn on_killed(world: &mut World, npc_oid: i32, killer_oid: i32) {
    if !is_fake_player(world, npc_oid) || !helpers::is_playable(world, killer_oid) {
        return;
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, killer_oid);
    let Some((script_value, reputation)) = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .map(|n| (n.script_value, n.reputation))
    else {
        return;
    };
    let lawful = script_value == 0 && reputation >= 0;
    let cfg = world.cfg.fake_players.clone();
    if lawful && !cfg.kill_karma {
        return;
    }
    if !lawful && !cfg.kill_pvp {
        return;
    }
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&player)
    {
        if lawful {
            p.reputation -= crate::game_loop::combat::pvp::calculate_karma_gain(p.pk_kills);
            p.pk_kills += 1;
        } else {
            p.pvp_kills += 1;
            p.total_kills += 1;
        }
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    if lawful {
        crate::game_loop::items::check_item_restriction(world, player);
    }

    let reward = world.cfg.pvp_reward.clone();
    let (enabled, item_id, amount, message) = if lawful {
        (
            reward.reward_pk,
            reward.pk_item_id,
            reward.pk_item_amount,
            reward.pk_message,
        )
    } else {
        (
            reward.reward_pvp,
            reward.pvp_item_id,
            reward.pvp_item_amount,
            reward.pvp_message,
        )
    };
    let blocked = (reward.disable_in_instances && helpers::instance_of(world, npc_oid) != 0)
        || (reward.disable_in_pvp_zones
            && crate::game_loop::combat::pvp::in_pvp_zone(world, npc_oid));
    if enabled && !blocked {
        crate::game_loop::character::inventory::add_inventory_item(world, player, item_id, amount);
        // `addItem(…, sendMessage)`.
        if message {
            helpers::send_sm_to_player(
                world,
                player,
                server_packets::sm_ids::YOU_HAVE_OBTAINED_S2_S1,
                &[
                    server_packets::SmParam::ItemName(item_id),
                    server_packets::SmParam::Long(amount),
                ],
            );
        }
    }

    if world.cfg.pvp_announce.enabled && !helpers::is_gm(world, player) {
        let killer_name = helpers::object_name(world, player);
        let target_name = helpers::object_name(world, npc_oid);
        crate::game_loop::combat::pvp::announce_kill(world, lawful, &killer_name, &target_name);
    }
}

/// `AttackableAI.thinkActive`'s fake-player arm, for an aggressive fake whose
/// calm window is over. It replaces the ordinary aggro scan (and a guard's).
///
/// With nothing of its own to pick up, the nearest visible creature in aggro
/// range that the `FakePlayerAggro*` keys allow and that it does not hate yet
/// gets 1 hate. Otherwise, out of combat, it walks to the last item it
/// dropped and takes it within 50 units (a herb fires its skills on it).
pub(crate) fn think_active(world: &mut World, npc_oid: i32, aggro_range: i32) {
    let drops = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .map(|n| n.fake_player_drops.clone())
        .unwrap_or_default();
    let Some(&item_oid) = drops.last() else {
        aggro_nearest(world, npc_oid, aggro_range);
        return;
    };
    if crate::game_loop::client::user_commands::in_combat(world, npc_oid) {
        return;
    }
    let pop = |world: &mut World| {
        if let Some(npc) = world.objects.get_component_mut::<Npc>(&npc_oid) {
            npc.fake_player_drops.pop();
        }
    };
    let item = world
        .objects
        .get_component::<crate::model::components::commerce::GroundItem>(&item_oid)
        .map(|g| g.item_id)
        .zip(crate::game_loop::space::position::maybe_position(
            world, item_oid,
        ));
    match item {
        Some((item_id, item_pos)) => {
            let Some(pos) = crate::game_loop::space::position::maybe_position(world, npc_oid)
            else {
                return;
            };
            let dist = (((pos.x - item_pos.x) as f64).powi(2)
                + ((pos.y - item_pos.y) as f64).powi(2))
            .sqrt();
            if dist > 50.0 {
                crate::game_loop::npc::ai::move_npc_to(
                    world, npc_oid, item_pos.x, item_pos.y, item_pos.z,
                );
            } else {
                pop(world);
                // `Item.pickupMe(npc)`.
                let region = crate::game_loop::space::position::region_cell_of(world, item_oid)
                    .unwrap_or_else(|| crate::world::region_of(item_pos.x, item_pos.y));
                crate::game_loop::net::broadcast::broadcast_near_region(
                    world,
                    region,
                    &server_packets::get_item(
                        npc_oid, item_oid, item_pos.x, item_pos.y, item_pos.z,
                    ),
                );
                crate::game_loop::items::ground_items::despawn_ground_item(world, item_oid, region);
                let herb_skills = world
                    .data
                    .item_data
                    .get(item_id)
                    .filter(|t| t.ex_immediate_effect)
                    .map(|t| t.item_skills.clone());
                if let Some(skills) = herb_skills {
                    for (skill_id, level) in skills {
                        if let Some(skill) =
                            crate::game_loop::skills::skill_by_id(world, skill_id, level)
                        {
                            crate::game_loop::skills::cast::trigger_cast_at_own_target(
                                world, npc_oid, npc_oid, skill,
                            );
                        }
                    }
                    crate::game_loop::npc::broadcast_npc_info(world, npc_oid);
                }
            }
        }
        None => pop(world),
    }
    crate::game_loop::npc::ai::set_running(world, npc_oid);
}

/// `World.getNearestVisibleObjectInRange` with the fake player's aggro filter,
/// then `addDamageHate(target, 0, 1)`.
fn aggro_nearest(world: &mut World, npc_oid: i32, aggro_range: i32) {
    let cfg = world.cfg.fake_players.clone();
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, npc_oid) else {
        return;
    };
    let hating = |world: &World, t: i32| {
        world
            .objects
            .get_component::<crate::model::npc::AggroList>(&npc_oid)
            .and_then(|a| a.0.get(&t).map(|i| i.hate))
            .unwrap_or(0.0)
    };
    let mut best: Option<(f64, i32)> = None;
    for t in crate::game_loop::space::visibility::visible_creatures(world, npc_oid) {
        let allowed = (cfg.aggro_fpc && is_fake_player(world, t))
            || (cfg.aggro_monsters
                && !is_fake_player(world, t)
                && crate::game_loop::npc::npc_template(world, t).is_some_and(|t| t.is_monster()))
            || (cfg.aggro_players && world.objects.has_component::<crate::model::Player>(&t));
        if !allowed || hating(world, t) != 0.0 {
            continue;
        }
        let Some(tp) = crate::game_loop::space::position::maybe_position(world, t) else {
            continue;
        };
        let d = (((pos.x - tp.x) as f64).powi(2)
            + ((pos.y - tp.y) as f64).powi(2)
            + ((pos.z - tp.z) as f64).powi(2))
        .sqrt();
        if d <= aggro_range as f64 && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, t));
        }
    }
    if let Some((_, t)) = best
        && let Some(aggro) = world
            .objects
            .get_component_mut::<crate::model::npc::AggroList>(&npc_oid)
    {
        aggro.0.entry(t).or_default().hate += 1.0;
    }
}

/// `Npc.rechargeShots`'s fake-player arm (`FakePlayerUseShots`): the shot
/// animation (2154 soulshot, 2159 spiritshot) and a free charge, no matter
/// what it holds. Its callers only ask while uncharged (`doAttack`'s "always
/// try to charge" and the cast's magic charge). Returns false when the arm
/// does not apply.
pub(crate) fn recharge_shots(world: &mut World, npc_oid: i32, physical: bool, magic: bool) -> bool {
    if !world.cfg.fake_players.use_shots || !is_fake_player(world, npc_oid) {
        return false;
    }
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, npc_oid) else {
        return true;
    };
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, npc_oid) else {
        return true;
    };
    let instance = helpers::instance_of(world, npc_oid);
    let me = (npc_oid, pos.x, pos.y, pos.z);
    for (on, skill_id) in [(physical, 2154), (magic, 2159)] {
        if !on {
            continue;
        }
        crate::game_loop::net::broadcast::broadcast_near_region_in(
            world,
            region,
            instance,
            &server_packets::magic_skill_use_raw(me, me, skill_id, 1, 0),
        );
        if world
            .objects
            .get_component::<crate::model::components::combat::ChargedShots>(&npc_oid)
            .is_none()
        {
            world.objects.add_components(
                &npc_oid,
                crate::model::components::combat::ChargedShots::default(),
            );
        }
        if let Some(c) = world
            .objects
            .get_component_mut::<crate::model::components::combat::ChargedShots>(&npc_oid)
        {
            if skill_id == 2154 {
                c.soulshot = true;
            } else {
                c.spiritshot = true;
            }
        }
    }
    true
}
