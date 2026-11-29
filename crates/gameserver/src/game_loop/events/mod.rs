//! The event engine — the Rust counterpart of the `Event`-derived scripts
//! (`Event extends Quest`, adding `eventStart`/`eventStop`/`eventBypass`) plus
//! their schedule. Java has no central engine class; each event drives itself.
//! The port centralizes the *lifecycle* (start/stop a named event) so the admin
//! trigger — and, later, a cron schedule — can drive any registered event,
//! while each event's logic and state live in its own module.
//!
//! The `custom/events` scripts are `QuestScript`s with
//! [`crate::game_loop::quests::QuestScript::is_event`]; they start from the
//! cron schedule in their `config.xml` ([`schedule_at_boot`], Java's
//! `loadConfig` + `Schedule<n>` timers) or by GM trigger (`//event_start`,
//! `game_loop/admin/events.rs`).

pub(crate) mod arena;
pub(crate) mod balthus;
pub(crate) mod black_coupon;
pub(crate) mod clan_dungeon;
pub(crate) mod cross_event;
pub(crate) mod ctf;
pub(crate) mod deathmatch;
pub(crate) mod elpies;
pub(crate) mod golden_wheel;
pub(crate) mod holiday;
pub(crate) mod keber;
pub(crate) mod leonas_dungeon;
pub(crate) mod letter_collector;
pub(crate) mod long_time_event;
pub(crate) mod lucky_game;
pub(crate) mod rabbits;
pub(crate) mod race;
pub(crate) mod secret_shop;
pub(crate) mod tvt;
pub(crate) mod unique_gacha;

use crate::world::World;

/// Java's per-event `loadConfig()`: each event script reads the
/// `<schedule pattern="…">` entries of its `config.xml` and arms the first
/// firing of each. Called once at boot; every firing re-arms itself. **This
/// dist ships every schedule commented out**, so nothing auto-starts.
pub(crate) fn schedule_at_boot(world: &mut World) {
    let registry = world.quests.clone();
    for script in registry.all() {
        if !script.is_event() {
            continue;
        }
        let patterns = load_schedule(&world.data.root, script.html_dir());
        for (index, pattern) in patterns.into_iter().enumerate() {
            arm_schedule(world, script.name(), index, &pattern);
        }
    }
}

/// The `<schedule pattern="…"/>` entries of
/// `data/scripts/<dir>/config.xml`.
pub(crate) fn load_schedule(root: &str, dir: &str) -> Vec<String> {
    let path = format!("{root}data/scripts/{dir}/config.xml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut reader = quick_xml::Reader::from_str(&text);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e)) | Ok(quick_xml::events::Event::Empty(e)) => {
                if e.name().as_ref() == "schedule"
                    && let Some(pattern) = e
                        .attributes()
                        .flatten()
                        .find(|a| a.key.as_ref() == "pattern")
                        .map(|a| a.value.into_owned())
                {
                    out.push(pattern);
                }
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

/// Arm one schedule slot's next firing (Java `getTimers().addTimer("Schedule<n>",
/// …, getDelayToNextFromNow() + 5000)` — "Added 5 seconds to prevent
/// overlapping").
pub(crate) fn arm_schedule(world: &mut World, event: &str, index: usize, pattern: &str) {
    let Some(parsed) = commons::cron::SchedulingPattern::parse(pattern) else {
        tracing::warn!("Events: bad schedule pattern [{pattern}], ignored.");
        return;
    };
    let now = commons::util::now_millis();
    let Some(delay_ms) = parsed.delay_from(now) else {
        tracing::warn!("Events: schedule pattern [{pattern}] never fires, ignored.");
        return;
    };
    tracing::info!(
        "Event {event} scheduled in {} s (pattern [{pattern}]).",
        delay_ms / 1000
    );
    crate::game_loop::time::schedule_in_ms(
        world,
        delay_ms + 5000,
        crate::scheduler::ScheduledTask::EventSchedule {
            event: event.to_string(),
            index,
            pattern: pattern.to_string(),
        },
    );
}

/// A schedule slot fired: `eventStart(null)`, then re-arm for the next
/// occurrence.
pub(crate) fn on_schedule_fired(world: &mut World, event: String, index: usize, pattern: String) {
    crate::game_loop::quests::dispatch::notify_event(
        world,
        0,
        0,
        &event,
        crate::game_loop::quests::dispatch::EventCall::Start,
    );
    arm_schedule(world, &event, index, &pattern);
}

/// The `custom/events` scripts' `GeneralConfig.CUSTOM_NPC_DATA` gate: with
/// the custom NPC table off the event refuses, telling `event_maker` (a GM;
/// a schedule firing has none, where Java throws).
pub(crate) fn custom_npcs_allowed(world: &World, event_maker: i32, message: &str) -> bool {
    if world.cfg.general.custom_npc_data {
        return true;
    }
    tracing::info!("{message}");
    crate::game_loop::helpers::send_message_to_player(world, event_maker, message);
    false
}

/// `getRandom(min, max)`, both ends included.
pub(crate) fn random_between(world: &mut World, min: i32, max: i32) -> i32 {
    if max <= min {
        return min;
    }
    min + world.roll(max - min + 1)
}

/// Arm an event's own timer (`ThreadPool.schedule` / `startQuestTimer`);
/// the returned token is what the event keeps to recognise — or cancel — it.
pub(crate) fn schedule_timer(
    world: &mut World,
    event: &'static str,
    timer: &'static str,
    delay_ms: u64,
) -> u64 {
    let seq = world.next_request_seq();
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(delay_ms),
        crate::scheduler::ScheduledTask::EventTimer { event, timer, seq },
    );
    seq
}

/// An [`schedule_timer`] timer fired.
pub(crate) fn on_event_timer(world: &mut World, event: &str, timer: &str, seq: u64) {
    match event {
        elpies::NAME => elpies::on_timer(world, timer, seq),
        rabbits::NAME => rabbits::on_timer(world, timer, seq),
        race::NAME => race::on_timer(world, timer, seq),
        deathmatch::NAME => deathmatch::on_timer(world, timer, seq),
        tvt::NAME => tvt::on_timer(world, &tvt::TVT, timer, seq),
        ctf::NAME => tvt::on_timer(world, &ctf::CTF, timer, seq),
        _ => {}
    }
}

/// Arm a player-bound event timer (`startQuestTimer(name, delay, null,
/// player)`) carrying the caller's token.
pub(crate) fn schedule_player_timer(
    world: &mut World,
    event: &'static str,
    timer: &'static str,
    player: i32,
    delay_ms: u64,
    seq: u64,
) {
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(delay_ms),
        crate::scheduler::ScheduledTask::EventPlayerTimer {
            event,
            timer,
            player,
            seq,
        },
    );
}

/// A [`schedule_player_timer`] timer fired.
pub(crate) fn on_event_player_timer(
    world: &mut World,
    event: &str,
    timer: &str,
    player: i32,
    seq: u64,
) {
    match event {
        deathmatch::NAME => deathmatch::on_player_timer(world, timer, player, seq),
        tvt::NAME => tvt::on_player_timer(world, &tvt::TVT, timer, player, seq),
        ctf::NAME => tvt::on_player_timer(world, &ctf::CTF, timer, player, seq),
        _ => {}
    }
}

/// `Npc.dropItem(player, itemId, count)`: the item lands at the NPC's feet,
/// the player's for 15 s when `AutoLoot` is off or the NPC is an
/// `EventMonster` dropping on the ground (`ItemManager.createItem`'s loot
/// arm).
pub(crate) fn npc_drop_item(
    world: &mut World,
    npc: i32,
    player: i32,
    item_id: i32,
    count: i64,
    event_monster_drop: bool,
) {
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, npc) else {
        return;
    };
    let ground = crate::game_loop::items::ground_items::spawn_ground_item(
        world,
        item_id,
        count,
        0,
        pos.x,
        pos.y,
        pos.z,
        npc,
        crate::game_loop::items::ground_items::DropSource::Npc,
    );
    if !world.cfg.character.auto_loot || event_monster_drop {
        crate::game_loop::items::ground_items::reserve_for(world, ground, player, 150);
    }
    // `item.getDropProtection().protect(creature)`.
    crate::game_loop::items::ground_items::protect(world, ground, player);
}
