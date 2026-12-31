//! Java `Quest.getTimers()` — the per-script `TimerExecutor<String>`: one-shot
//! and repeating timers keyed by `(event, npc, player)`, fired into
//! `onTimerEvent`. Separate from the older `startQuestTimer`
//! ([`QuestTimers`], `Quest._questTimers`), which Salvation scripts still use
//! alongside it.
//!
//! Each live holder is an entry in [`ScriptTimers`] carrying the seq its
//! scheduled task was armed with. Cancelling removes the entry; Java's
//! `stopTimerHolders` (NPC decay, player logout) only kills the task and
//! leaves the holder in the executor's map, so the NPC path re-keys the entry
//! to a fresh seq instead — `hasTimer` keeps answering true for it exactly
//! as Java's does, and the armed task no-ops. The logout path drops the
//! player's entries: see [`drop_player_timer_holders`].

use super::QuestCtx;
use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::ticks::ms_to_ticks;
use rustc_hash::FxHashMap;

/// `TimerHolder.isEqual`'s identity: script, event, npc (0 = none), player
/// (0 = none).
type TimerKey = (&'static str, String, i32, i32);

#[derive(Default)]
pub struct ScriptTimers(FxHashMap<TimerKey, u64>);

impl ScriptTimers {
    /// `cancelTimer(event, null, null)` from outside a script's context.
    pub(crate) fn cancel(&mut self, script: &'static str, event: &str) {
        self.0.remove(&(script, event.to_string(), 0, 0));
    }

    /// `cancelTimer(event, npc, null)` from outside a script's context.
    pub(crate) fn cancel_of_npc(&mut self, script: &'static str, event: &str, npc: i32) {
        self.0.remove(&(script, event.to_string(), npc, 0));
    }

    /// Holders in the executor, live or stopped.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether `script` holds an `event` timer on `npc`, for any player.
    #[cfg(test)]
    pub(crate) fn has_on_npc(&self, script: &str, event: &str, npc: i32) -> bool {
        self.0
            .keys()
            .any(|(s, e, n, _)| *s == script && e == event && *n == npc)
    }
}

/// `TimerExecutor.addTimer` / `addRepeatingTimer`: a same-key holder is
/// cancelled first, then the new one is armed. `period` is the repeat
/// interval (`scheduleAtFixedRate(this, time, time)`), `None` for one-shot.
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

/// `TimerHolder.cancelTask` for every holder bound to `npc_oid` as its NPC
/// (`Npc.stopTimerHolders` on decay). The holders stay in the map, as Java's
/// do, so `hasTimer` still answers true for them.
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

/// `QuestTimer.equals`' identity: quest, name, npc (0 = none), player
/// (0 = none).
type QuestTimerKey = (&'static str, String, i32, i32);

/// `Quest._questTimers`: every pending `startQuestTimer`, keyed as Java's
/// `getQuestTimer(name, npc, player)` looks it up, holding the seq its
/// scheduled task carries. Cancelling removes the entry, so the task no-ops.
/// Not persisted, like Java.
#[derive(Default)]
pub struct QuestTimers(FxHashMap<QuestTimerKey, u64>);

impl QuestTimers {
    /// `quest`'s pending timers: name, npc, player (0 = none) and the seq
    /// their task carries (start order).
    pub(crate) fn of_quest<'a>(
        &'a self,
        quest: &'a str,
    ) -> impl Iterator<Item = (&'a str, i32, i32, u64)> + 'a {
        self.0
            .iter()
            .filter(move |((q, ..), _)| *q == quest)
            .map(|((_, name, npc, player), seq)| (name.as_str(), *npc, *player, *seq))
    }

    /// Whether `quest` holds a pending `name` timer on `npc` for `player`.
    #[cfg(test)]
    pub(crate) fn has(&self, quest: &str, name: &str, npc: i32, player: i32) -> bool {
        self.0
            .keys()
            .any(|(q, n, k, p)| *q == quest && n == name && *k == npc && *p == player)
    }

    /// Pending timers of every quest.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}

/// `Quest.startQuestTimer(name, time, npc, player, repeating)`: refused while
/// the same `(name, npc, player)` timer is pending (`getQuestTimer(...) ==
/// null`) — a script that restarts a timer on every hit (Den of Evil's
/// low-HP reward) fires it once, counted from the first call. A fired
/// one-shot or a cancelled timer leaves the map, freeing the key. A
/// repeating timer runs every `delay_ms` (`scheduleAtFixedRate(task, time,
/// time)`) until cancelled.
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
    // A pending timer whose NPC has left the world was stopped with it
    // (`stop_quest_timers`); one that left by another path is free too.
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

/// `Quest.cancelQuestTimer(name, npc, player)`: the one timer with that key.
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

/// `Quest.cancelQuestTimers(name)`: every timer of that name, whatever its
/// NPC and player.
pub(crate) fn cancel_quest_timers(world: &mut World, quest: &'static str, name: &str) {
    world
        .quest_timers
        .0
        .retain(|(q, n, _, _), _| !(*q == quest && n == name));
}

/// `QuestTimer.ScheduleTimerTask.run`'s bookkeeping: whether the task armed
/// with `seq` is still the live one, and if so a one-shot leaves the map
/// (`cancel()`) while a repeating one re-arms.
pub(crate) fn take_due_quest_timer(
    world: &mut World,
    key: (&'static str, &str, i32, i32),
    seq: u64,
    period: Option<u64>,
) -> bool {
    let (quest, name, npc, player) = key;
    let key = (quest, name.to_string(), npc, player);
    if world.quest_timers.0.get(&key) != Some(&seq) {
        return false; // cancelled or superseded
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

/// `Npc.onDecay` → `stopQuestTimers`: cancel every quest timer bound to
/// `npc_oid`, freeing its key. Run when the NPC leaves the world, as in
/// Java: a timer started on it afterwards (a script that removes its NPCs and
/// then schedules on the one it was called for) still fires.
pub(crate) fn stop_quest_timers(world: &mut World, npc_oid: i32) {
    world
        .quest_timers
        .0
        .retain(|(_, _, npc, _), _| *npc != npc_oid);
}

/// `Player.deleteMe`'s two timer loops: `cancelTask` on each quest timer
/// bound to the player (which leaves `Quest._questTimers`), and the
/// `TimerHolder.cancelTask` loop. For the latter Java leaves the holder in
/// the map, but keyed by a `Player` object nothing reaches again: the
/// character's next login is a new object, so no `hasTimer`, `cancelTimer` or
/// `addTimer` ever matches it. The port keys by the character id, which the
/// next login reuses, so the stopped holders go: kept, they would answer
/// `hasTimer` for the new session (round 15).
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

/// `TimerHolder.run`: `onTimerPostExecute` (a one-shot leaves the map; a
/// repeating one stays and re-arms) then `onTimerEvent`. The script runs with
/// the timer's NPC and player — either may be 0.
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
        return; // cancelled, superseded or its task was stopped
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

    /// `getTimers().addTimer(event, time, npc, player)`.
    pub fn add_timer(&mut self, event: &str, delay_ms: u64, npc: i32, player: i32) {
        self.start_timer(event, delay_ms, (npc, player), false);
    }

    /// Several timers on one npc, for no player.
    pub fn add_npc_timers(&mut self, npc: i32, timers: &[(&str, u64)]) {
        for &(event, delay_ms) in timers {
            self.add_timer(event, delay_ms, npc, 0);
        }
    }

    /// `getTimers().addRepeatingTimer(event, time, npc, player)`.
    pub fn add_repeating_timer(&mut self, event: &str, period_ms: u64, npc: i32, player: i32) {
        self.start_timer(event, period_ms, (npc, player), true);
    }

    /// `getTimers().cancelTimer(event, npc, player)`.
    pub fn cancel_timer(&mut self, event: &str, npc: i32, player: i32) {
        self.act(|ctx| {
            ctx.world
                .script_timers
                .0
                .remove(&(ctx.script.name(), event.to_string(), npc, player))
        });
    }

    /// `getTimers().hasTimer(event, npc, player)`.
    pub fn has_timer(&self, event: &str, npc: i32, player: i32) -> bool {
        self.world.script_timers.0.contains_key(&(
            self.script.name(),
            event.to_string(),
            npc,
            player,
        ))
    }
}
