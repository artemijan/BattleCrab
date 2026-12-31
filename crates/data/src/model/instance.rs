//! Instances (G27) — logical world partitions (Java `instancemanager/
//! InstanceManager` + `model/instancezone/Instance`). An instance is a private
//! copy of some region: objects in it interact only with each other, not with
//! the overworld (instance 0) or other instances.

use rustc_hash::{FxHashMap, FxHashSet};

/// A live instance's bookkeeping (Java `Instance`).
#[derive(Debug, Clone, Default)]
pub struct Instance {
    /// The `InstanceTemplate` id, or 0 for a bare instance (an Olympiad arena).
    pub template_id: i32,
    /// Object ids of the NPCs spawned into this instance, torn down with it.
    pub npcs: Vec<i32>,
    /// Object ids of this instance's private door copies (Java the instance's
    /// own door instances), torn down with it.
    pub doors: Vec<i32>,
    /// Members currently inside, and where each is returned to on an ORIGIN exit.
    pub members: FxHashMap<i32, (i32, i32, i32)>,
    /// The game tick at which the instance emptied, for the empty-destroy timer.
    pub empty_since: Option<u64>,
    /// Script progress marker (Java `Instance.getStatus`/`setStatus`).
    pub status: i32,
    /// Script scratch integers (Java `Instance.setParameter` for ints — kill
    /// counters, flags, and object-ref parameters stored as object ids).
    pub vars: FxHashMap<String, i64>,
    /// Java `Instance._allowed`: everyone let in, whether inside right now or
    /// not. `InstanceManager.getPlayerInstance(player, false)` reads it.
    pub allowed: FxHashSet<i32>,
    /// Java `_endTime` as a game tick; `None` for an instance that never ends.
    pub end_tick: Option<u64>,
    /// Bumped by every `setDuration`, so a superseded clean-up or destroy task
    /// finds itself stale (Java cancels `_cleanUpTask`).
    pub cleanup_seq: u64,
    /// Empty-destroy checks scheduled and not fired yet. Only the last one
    /// decides: Java cancels `_emptyDestroyTask` when a player enters, so a
    /// check armed before a re-entry must not destroy the instance.
    pub empty_checks_pending: u32,
    /// The template's re-entry penalty was already given by `finishInstance`
    /// (`ON_FINISH`), so `destroy` does not give it a second time.
    pub reenter_applied: bool,
}

/// One player's place in Java `Instance._ejectDeadTasks`.
#[derive(Debug, Clone, Copy, Default)]
struct EjectDead {
    /// Eject tasks scheduled for the player and not fired yet. They all wait
    /// the same time, so they fire in the order they were armed and only the
    /// last one is the live task (a new death replaces the old task).
    pending: u32,
    /// The instance the live task belongs to; `None` once a revive or leaving
    /// the instance cancelled it.
    armed_in: Option<i32>,
}

/// Allocates instance ids and tracks the live instances (Java `InstanceManager`).
#[derive(Debug, Default)]
pub struct InstanceManager {
    next_id: i32,
    live: FxHashMap<i32, Instance>,
    /// Java `_playerTimes`: per player object id, each template's re-entry
    /// penalty end in unix milliseconds.
    reenter: FxHashMap<i32, FxHashMap<i32, i64>>,
    /// Java `Instance._ejectDeadTasks`, per player object id.
    eject_dead: FxHashMap<i32, EjectDead>,
}

impl InstanceManager {
    /// `Instance.onDeath`: a new eject task for `player` in instance `id`,
    /// replacing the one a former death armed.
    pub fn arm_eject_dead(&mut self, id: i32, player: i32) {
        let entry = self.eject_dead.entry(player).or_default();
        entry.pending += 1;
        entry.armed_in = Some(id);
    }

    /// `Instance.doRevive`, and leaving the instance: the player's eject task
    /// is cancelled. The scheduled task still fires and finds nothing armed.
    pub fn cancel_eject_dead(&mut self, player: i32) {
        if let Some(entry) = self.eject_dead.get_mut(&player) {
            entry.armed_in = None;
        }
    }

    /// An eject task of `player` fired: the instance to eject them from when
    /// this is the live task, `None` when it was replaced or cancelled.
    pub fn eject_dead_fired(&mut self, player: i32) -> Option<i32> {
        let entry = self.eject_dead.get_mut(&player)?;
        entry.pending = entry.pending.saturating_sub(1);
        if entry.pending > 0 {
            return None;
        }
        self.eject_dead.remove(&player).and_then(|e| e.armed_in)
    }

    /// An empty-destroy check was scheduled for instance `id`.
    pub fn empty_check_armed(&mut self, id: i32) {
        self.change(id, |inst| inst.empty_checks_pending += 1);
    }

    /// An empty-destroy check of instance `id` fired: `true` when it is the
    /// last one scheduled and the instance stands empty.
    pub fn empty_check_fired(&mut self, id: i32) -> bool {
        let Some(inst) = self.live.get_mut(&id) else {
            return false;
        };
        inst.empty_checks_pending = inst.empty_checks_pending.saturating_sub(1);
        inst.empty_checks_pending == 0 && inst.members.is_empty()
    }

    /// `InstanceManager.setReenterPenalty`: memory only; the caller writes
    /// the row.
    pub fn set_reenter_penalty(&mut self, player: i32, template_id: i32, time: i64) {
        let times = self.reenter.entry(player).or_default();
        times.insert(template_id, time);
    }

    /// The penalty end for `template_id`, `None` when there is none or it
    /// has passed by `now_ms` (Java `getInstanceTime`'s -1). A passed one is
    /// dropped and reported in the second value, for the caller to delete
    /// its row.
    pub fn instance_time(
        &mut self,
        player: i32,
        template_id: i32,
        now_ms: i64,
    ) -> (Option<i64>, bool) {
        let Some(times) = self.reenter.get_mut(&player) else {
            return (None, false);
        };
        match times.get(&template_id).copied() {
            None => (None, false),
            Some(t) if t <= now_ms => {
                times.remove(&template_id);
                (None, true)
            }
            Some(t) => (Some(t), false),
        }
    }

    /// `getAllInstanceTimes`: every live penalty, the passed ones dropped and
    /// returned second.
    pub fn all_instance_times(&mut self, player: i32, now_ms: i64) -> (Vec<(i32, i64)>, Vec<i32>) {
        let Some(times) = self.reenter.get_mut(&player) else {
            return (Vec::new(), Vec::new());
        };
        let expired: Vec<i32> = times
            .iter()
            .filter(|&(_, &t)| t <= now_ms)
            .map(|(&id, _)| id)
            .collect();
        for id in &expired {
            times.remove(id);
        }
        let mut live: Vec<(i32, i64)> = times.iter().map(|(&id, &t)| (id, t)).collect();
        live.sort_unstable();
        (live, expired)
    }

    /// `deleteInstanceTime`'s memory half.
    pub fn remove_reenter_penalty(&mut self, player: i32, template_id: i32) {
        if let Some(times) = self.reenter.get_mut(&player) {
            times.remove(&template_id);
        }
    }

    /// Create a new instance and return its id — always ≥ 1, since 0 is the
    /// shared overworld.
    pub fn create(&mut self, template_id: i32) -> i32 {
        self.next_id += 1;
        let id = self.next_id;
        self.live.insert(
            id,
            Instance {
                template_id,
                ..Default::default()
            },
        );
        id
    }

    /// Tear an instance down (Java `Instance.destroy`).
    pub fn destroy(&mut self, id: i32) {
        self.live.remove(&id);
    }

    #[must_use]
    pub fn get(&self, id: i32) -> Option<&Instance> {
        self.live.get(&id)
    }

    pub fn get_mut(&mut self, id: i32) -> Option<&mut Instance> {
        self.live.get_mut(&id)
    }

    /// Applies `change` to instance `id`; `None` when it is gone.
    fn change<R>(&mut self, id: i32, change: impl FnOnce(&mut Instance) -> R) -> Option<R> {
        self.live.get_mut(&id).map(change)
    }

    /// Record an NPC spawned into the instance (for teardown).
    pub fn record_npc(&mut self, id: i32, npc_oid: i32) {
        self.change(id, |inst| inst.npcs.push(npc_oid));
    }

    /// Record a private door copy spawned into the instance (for teardown).
    pub fn record_door(&mut self, id: i32, door_oid: i32) {
        self.change(id, |inst| inst.doors.push(door_oid));
    }

    /// Add a member, remembering where to return them on an ORIGIN exit.
    pub fn add_member(&mut self, id: i32, player: i32, return_to: (i32, i32, i32)) {
        self.change(id, |inst| {
            inst.members.insert(player, return_to);
            inst.empty_since = None;
        });
    }

    /// Remove a member; returns their stored return location. Stamps
    /// `empty_since` (at `now_tick`) when the instance becomes empty.
    pub fn remove_member(
        &mut self,
        id: i32,
        player: i32,
        now_tick: u64,
    ) -> Option<(i32, i32, i32)> {
        let inst = self.live.get_mut(&id)?;
        let ret = inst.members.remove(&player);
        if inst.members.is_empty() {
            inst.empty_since = Some(now_tick);
        }
        ret
    }

    /// Java `Instance.addAllowed`.
    pub fn add_allowed(&mut self, id: i32, player: i32) {
        self.change(id, |inst| inst.allowed.insert(player));
    }

    /// `InstanceManager.getPlayerInstance(player, false)`: the instance that
    /// lets `player` in.
    #[must_use]
    pub fn allowed_instance_of(&self, player: i32) -> Option<i32> {
        self.live
            .iter()
            .find(|(_, i)| i.allowed.contains(&player))
            .map(|(&id, _)| id)
    }

    #[must_use]
    pub fn member_count(&self, id: i32) -> usize {
        self.live.get(&id).map_or(0, |i| i.members.len())
    }

    /// Script progress marker (Java `Instance.getStatus`).
    #[must_use]
    pub fn status(&self, id: i32) -> i32 {
        self.live.get(&id).map_or(0, |i| i.status)
    }

    /// Java `Instance.setStatus`.
    pub fn set_status(&mut self, id: i32, value: i32) {
        self.change(id, |inst| inst.status = value);
    }

    /// A scratch integer parameter, 0 when unset (Java `getInt`).
    #[must_use]
    pub fn get_var(&self, id: i32, key: &str) -> i64 {
        self.live
            .get(&id)
            .and_then(|i| i.vars.get(key))
            .copied()
            .unwrap_or(0)
    }

    /// Java `Instance.setParameter` (integer parameters).
    pub fn set_var(&mut self, id: i32, key: &str, value: i64) {
        self.change(id, |inst| inst.vars.insert(key.to_string(), value));
    }

    /// Every live instance as `(id, &Instance)` — the GM panel lists these.
    pub fn iter(&self) -> impl Iterator<Item = (i32, &Instance)> {
        self.live.iter().map(|(id, inst)| (*id, inst))
    }

    /// The live instances created from `template_id`.
    pub fn of_template(&self, template_id: i32) -> impl Iterator<Item = (i32, &Instance)> {
        self.iter()
            .filter(move |(_, i)| i.template_id == template_id)
    }

    /// How many live instances were created from `template_id` (Java
    /// `InstanceTemplate.getWorldCount`).
    #[must_use]
    pub fn world_count(&self, template_id: i32) -> usize {
        self.of_template(template_id).count()
    }

    #[must_use]
    pub fn contains(&self, id: i32) -> bool {
        self.live.contains_key(&id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.live.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }
}
