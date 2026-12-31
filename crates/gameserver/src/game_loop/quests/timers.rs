//! Cancelling removes an entry, so its armed task no-ops. Stopping an NPC's
//! holders re-keys them instead: `has_timer` keeps answering true while nothing
//! fires.

use super::QuestCtx;
use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::ticks::ms_to_ticks;
use rustc_hash::FxHashMap;

type TimerKey = (&'static str, String, i32, i32);

#[derive(Default)]
pub struct ScriptTimers(FxHashMap<TimerKey, u64>);

impl ScriptTimers {
    pub(crate) fn cancel(&mut self, script: &'static str, event: &str) {
        self.0.remove(&(script, event.to_string(), 0, 0));
    }

    pub(crate) fn cancel_of_npc(&mut self, script: &'static str, event: &str, npc: i32) {
        self.0.remove(&(script, event.to_string(), npc, 0));
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    #[cfg(test)]
    pub(crate) fn has_on_npc(&self, script: &str, event: &str, npc: i32) -> bool {
        self.0
            .keys()
            .any(|(s, e, n, _)| *s == script && e == event && *n == npc)
    }
}

/// Replaces a timer with the same key. `period` is the repeat interval, `None`
/// for one-shot.
pub(crate) fn add(
    world: &mut World,
    script: &'static str,
    event: &str,
    delay_ms: u64,
    npc: i32,
    player: i32,
    repeating: bool,
) {
    let seq = world.next_request_seq();
    world
        .script_timers
        .0
        .insert((script, event.to_string(), npc, player), seq);
    let ticks = ms_to_ticks(delay_ms);
    world.scheduler.schedule(
        world.tick + ticks,
        ScheduledTask::ScriptTimer {
            script,
            event: event.to_string(),
            npc,
            player,
            seq,
            period: repeating.then_some(ticks),
        },
    );
}

/// The holders stay in the map, so `has_timer` still answers true for them.
pub(crate) fn stop_timer_holders(world: &mut World, npc_oid: i32) {
    let keys: Vec<TimerKey> = world
        .script_timers
        .0
        .keys()
        .filter(|(_, _, npc, _)| *npc == npc_oid)
        .cloned()
        .collect();
    for key in keys {
        let seq = world.next_request_seq();
        world.script_timers.0.insert(key, seq);
    }
}

type QuestTimerKey = (&'static str, String, i32, i32);

#[derive(Default)]
pub struct QuestTimers(FxHashMap<QuestTimerKey, u64>);

impl QuestTimers {
    pub(crate) fn of_quest<'a>(
        &'a self,
        quest: &'a str,
    ) -> impl Iterator<Item = (&'a str, i32, i32, u64)> + 'a {
        self.0
            .iter()
            .filter(move |((q, ..), _)| *q == quest)
            .map(|((_, name, npc, player), seq)| (name.as_str(), *npc, *player, *seq))
    }

    #[cfg(test)]
    pub(crate) fn has(&self, quest: &str, name: &str, npc: i32, player: i32) -> bool {
        self.0
            .keys()
            .any(|(q, n, k, p)| *q == quest && n == name && *k == npc && *p == player)
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}

/// Refused while the same (name, npc, player) timer is pending: a script that
/// restarts one on every hit fires it once, counted from the first call.
#[allow(clippy::too_many_arguments)]
pub(crate) fn start_quest_timer(
    world: &mut World,
    quest: &'static str,
    name: &str,
    delay_ms: u64,
    npc: i32,
    player: i32,
    repeating: bool,
) {
    let key = (quest, name.to_string(), npc, player);
    if world.quest_timers.0.contains_key(&key) && (npc == 0 || world.objects.contains_id(&npc)) {
        return;
    }
    let seq = world.next_request_seq();
    let ticks = ms_to_ticks(delay_ms);
    world.quest_timers.0.insert(key, seq);
    world.scheduler.schedule(
        world.tick + ticks,
        ScheduledTask::QuestTimer {
            quest,
            name: name.to_string(),
            player,
            npc,
            seq,
            period: repeating.then_some(ticks),
        },
    );
}

pub(crate) fn cancel_quest_timer(
    world: &mut World,
    quest: &'static str,
    name: &str,
    npc: i32,
    player: i32,
) {
    world
        .quest_timers
        .0
        .remove(&(quest, name.to_string(), npc, player));
}

pub(crate) fn cancel_quest_timers(world: &mut World, quest: &'static str, name: &str) {
    world
        .quest_timers
        .0
        .retain(|(q, n, _, _), _| !(*q == quest && n == name));
}

pub(crate) fn take_due_quest_timer(
    world: &mut World,
    key: (&'static str, &str, i32, i32),
    seq: u64,
    period: Option<u64>,
) -> bool {
    let (quest, name, npc, player) = key;
    let key = (quest, name.to_string(), npc, player);
    if world.quest_timers.0.get(&key) != Some(&seq) {
        return false;
    }
    match period {
        Some(ticks) => world.scheduler.schedule(
            world.tick + ticks.max(1),
            ScheduledTask::QuestTimer {
                quest,
                name: key.1,
                player,
                npc,
                seq,
                period,
            },
        ),
        None => {
            world.quest_timers.0.remove(&key);
        }
    }
    true
}

/// Run as the NPC leaves the world; a timer started on it afterwards still
/// fires.
pub(crate) fn stop_quest_timers(world: &mut World, npc_oid: i32) {
    world
        .quest_timers
        .0
        .retain(|(_, _, npc, _), _| *npc != npc_oid);
}

/// The holders are removed: kept, they would answer `has_timer` for the
/// character's next login, which has the same id.
pub(crate) fn drop_player_timer_holders(world: &mut World, player: i32) {
    world
        .quest_timers
        .0
        .retain(|(_, _, _, holder), _| *holder != player);
    world
        .script_timers
        .0
        .retain(|(_, _, _, holder_player), _| *holder_player != player);
}

pub(crate) fn handle_script_timer(
    world: &mut World,
    script: &'static str,
    event: String,
    npc: i32,
    player: i32,
    seq: u64,
    period: Option<u64>,
) {
    let key = (script, event, npc, player);
    if world.script_timers.0.get(&key) != Some(&seq) {
        return;
    }
    match period {
        Some(ticks) => world.scheduler.schedule(
            world.tick + ticks.max(1),
            ScheduledTask::ScriptTimer {
                script,
                event: key.1.clone(),
                npc,
                player,
                seq,
                period,
            },
        ),
        None => {
            world.script_timers.0.remove(&key);
        }
    }
    let event = key.1;
    let registry = world.quests.clone();
    let Some(quest) = registry.by_name(script) else {
        return;
    };
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    let mut ctx = QuestCtx::new(world, client_id, player, npc, quest.clone());
    quest.on_timer_event(&mut ctx, &event);
}

impl QuestCtx<'_> {
    pub(super) fn run_timer_action(&mut self, actions: &[super::TimerAction], fired: &str) {
        for (_, act) in actions.iter().filter(|(name, _)| *name == fired) {
            act(self);
        }
    }

    fn start_timer(&mut self, event: &str, ms: u64, (npc, player): (i32, i32), repeating: bool) {
        self.act(|ctx| {
            let script = ctx.script.name();
            add(ctx.world, script, event, ms, npc, player, repeating);
        });
    }

    pub fn add_timer(&mut self, event: &str, delay_ms: u64, npc: i32, player: i32) {
        self.start_timer(event, delay_ms, (npc, player), false);
    }

    pub fn add_npc_timers(&mut self, npc: i32, timers: &[(&str, u64)]) {
        for &(event, delay_ms) in timers {
            self.add_timer(event, delay_ms, npc, 0);
        }
    }

    pub fn add_repeating_timer(&mut self, event: &str, period_ms: u64, npc: i32, player: i32) {
        self.start_timer(event, period_ms, (npc, player), true);
    }

    pub fn cancel_timer(&mut self, event: &str, npc: i32, player: i32) {
        self.act(|ctx| {
            ctx.world
                .script_timers
                .0
                .remove(&(ctx.script.name(), event.to_string(), npc, player))
        });
    }

    pub fn has_timer(&self, event: &str, npc: i32, player: i32) -> bool {
        self.world.script_timers.0.contains_key(&(
            self.script.name(),
            event.to_string(),
            npc,
            player,
        ))
    }
}
