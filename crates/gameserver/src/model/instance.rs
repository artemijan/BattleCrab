//! Instances (G27) — logical world partitions (Java `instancemanager/
//! InstanceManager` + `model/instancezone/Instance`). An instance is a private
//! copy of some region: objects in it interact only with each other, not with
//! the overworld (instance 0) or other instances.

use std::collections::{HashMap, HashSet};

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
    pub members: HashMap<i32, (i32, i32, i32)>,
    /// The game tick at which the instance emptied, for the empty-destroy timer.
    pub empty_since: Option<u64>,
    /// Script progress marker (Java `Instance.getStatus`/`setStatus`).
    pub status: i32,
    /// Script scratch integers (Java `Instance.setParameter` for ints — kill
    /// counters, flags, and object-ref parameters stored as object ids).
    pub vars: HashMap<String, i64>,
    /// Script integer lists (`getParameters().setIntegerList`): player ids.
    pub lists: HashMap<String, Vec<i32>>,
    /// Java `Instance._allowed`: everyone let in, whether inside right now or
    /// not. `InstanceManager.getPlayerInstance(player, false)` reads it.
    pub allowed: HashSet<i32>,
    /// Java `_endTime` as a game tick; `None` for an instance that never ends.
    pub end_tick: Option<u64>,
    /// Bumped by every `setDuration`, so a superseded clean-up or destroy task
    /// finds itself stale (Java cancels `_cleanUpTask`).
    pub cleanup_seq: u64,
    /// The spawn lines still respawning (Java `Spawn._doRespawn`), by
    /// [`InstanceSpawn::spawn_id`], with their template and group index.
    ///
    /// [`InstanceSpawn::spawn_id`]: crate::model::components::space::InstanceSpawn
    pub respawning: HashMap<u64, (i32, usize)>,
}

/// Allocates instance ids and tracks the live instances (Java `InstanceManager`).
#[derive(Debug, Default)]
pub struct InstanceManager {
    next_id: i32,
    live: HashMap<i32, Instance>,
    /// Java `_playerTimes`: per character, the re-entry penalty end (millis)
    /// per template id.
    reenter: HashMap<i32, HashMap<i32, i64>>,
}

impl InstanceManager {
    /// `_playerTimes.clear()`, ahead of a reload of the re-entry times.
    pub fn clear_reenter_penalties(&mut self) {
        self.reenter.clear();
    }

    /// `setReenterPenalty`: memory only.
    pub fn set_reenter_penalty(&mut self, player: i32, template_id: i32, time: i64) {
        self.reenter
            .entry(player)
            .or_default()
            .insert(template_id, time);
    }

    /// The penalty end on record, expired or not.
    pub fn reenter_penalty(&self, player: i32, template_id: i32) -> Option<i64> {
        self.reenter.get(&player)?.get(&template_id).copied()
    }

    /// Drop one penalty from memory.
    pub fn remove_reenter_penalty(&mut self, player: i32, template_id: i32) {
        if let Some(m) = self.reenter.get_mut(&player) {
            m.remove(&template_id);
        }
    }

    /// Every penalty on record for `player`, expired or not, in Java's
    /// `ConcurrentHashMap<Integer, Long>` order.
    pub fn reenter_penalties(&self, player: i32) -> Vec<(i32, i64)> {
        let Some(m) = self.reenter.get(&player) else {
            return Vec::new();
        };
        crate::data::pet_data::java_hash_order(m.keys().copied().collect())
            .into_iter()
            .map(|id| (id, m[&id]))
            .collect()
    }

    /// Create a new instance and return its id — always ≥ 1, since 0 is the
    /// shared overworld. `getNewInstanceId` skips an id already live, as a
    /// permanent instance numbered by its template holds one.
    pub fn create(&mut self, template_id: i32) -> i32 {
        loop {
            self.next_id = if self.next_id == i32::MAX {
                1
            } else {
                self.next_id + 1
            };
            if !self.live.contains_key(&self.next_id) {
                break;
            }
        }
        let id = self.next_id;
        self.create_with_id(id, template_id);
        id
    }

    /// `new Instance(id, template, …)` with a chosen id; `register`'s
    /// `putIfAbsent` keeps a live one. Returns whether it was added.
    pub fn create_with_id(&mut self, id: i32, template_id: i32) -> bool {
        if self.live.contains_key(&id) {
            return false;
        }
        self.live.insert(
            id,
            Instance {
                template_id,
                ..Default::default()
            },
        );
        true
    }

    /// Tear an instance down (Java `Instance.destroy`).
    pub fn destroy(&mut self, id: i32) {
        self.live.remove(&id);
    }

    pub fn get(&self, id: i32) -> Option<&Instance> {
        self.live.get(&id)
    }

    pub fn get_mut(&mut self, id: i32) -> Option<&mut Instance> {
        self.live.get_mut(&id)
    }

    /// Record an NPC spawned into the instance (for teardown).
    pub fn record_npc(&mut self, id: i32, npc_oid: i32) {
        if let Some(inst) = self.live.get_mut(&id) {
            inst.npcs.push(npc_oid);
        }
    }

    /// Record a private door copy spawned into the instance (for teardown).
    pub fn record_door(&mut self, id: i32, door_oid: i32) {
        if let Some(inst) = self.live.get_mut(&id) {
            inst.doors.push(door_oid);
        }
    }

    /// Add a member, remembering where to return them on an ORIGIN exit.
    pub fn add_member(&mut self, id: i32, player: i32, return_to: (i32, i32, i32)) {
        if let Some(inst) = self.live.get_mut(&id) {
            inst.members.insert(player, return_to);
            inst.empty_since = None;
        }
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
        if let Some(inst) = self.live.get_mut(&id) {
            inst.allowed.insert(player);
        }
    }

    /// `InstanceManager.getPlayerInstance(player, false)`: the instance that
    /// lets `player` in.
    pub fn allowed_instance_of(&self, player: i32) -> Option<i32> {
        self.live
            .iter()
            .find(|(_, i)| i.allowed.contains(&player))
            .map(|(&id, _)| id)
    }

    pub fn member_count(&self, id: i32) -> usize {
        self.live.get(&id).map_or(0, |i| i.members.len())
    }

    /// Script progress marker (Java `Instance.getStatus`).
    pub fn status(&self, id: i32) -> i32 {
        self.live.get(&id).map_or(0, |i| i.status)
    }

    /// Java `Instance.setStatus`.
    pub fn set_status(&mut self, id: i32, value: i32) {
        if let Some(inst) = self.live.get_mut(&id) {
            inst.status = value;
        }
    }

    /// A scratch integer parameter, 0 when unset (Java `getInt`).
    pub fn get_var(&self, id: i32, key: &str) -> i64 {
        self.live
            .get(&id)
            .and_then(|i| i.vars.get(key))
            .copied()
            .unwrap_or(0)
    }

    /// Java `Instance.setParameter` (integer parameters).
    pub fn set_var(&mut self, id: i32, key: &str, value: i64) {
        if let Some(inst) = self.live.get_mut(&id) {
            inst.vars.insert(key.to_string(), value);
        }
    }

    /// `getParameters().remove(key)`, whichever kind of value it holds.
    pub fn remove_var(&mut self, id: i32, key: &str) {
        if let Some(inst) = self.live.get_mut(&id) {
            inst.vars.remove(key);
            inst.lists.remove(key);
        }
    }

    /// `getParameters().getIntegerList(key)`, empty when unset.
    pub fn int_list(&self, id: i32, key: &str) -> Vec<i32> {
        self.live
            .get(&id)
            .and_then(|i| i.lists.get(key))
            .cloned()
            .unwrap_or_default()
    }

    /// `getParameters().setIntegerList(key, list)`.
    pub fn set_int_list(&mut self, id: i32, key: &str, list: Vec<i32>) {
        if let Some(inst) = self.live.get_mut(&id) {
            inst.lists.insert(key.to_string(), list);
        }
    }

    /// Every live instance as `(id, &Instance)` — the GM panel lists these.
    pub fn iter(&self) -> impl Iterator<Item = (i32, &Instance)> {
        self.live.iter().map(|(id, inst)| (*id, inst))
    }

    /// How many live instances were created from `template_id` (Java
    /// `InstanceTemplate.getWorldCount`).
    pub fn world_count(&self, template_id: i32) -> usize {
        self.live
            .values()
            .filter(|i| i.template_id == template_id)
            .count()
    }

    pub fn contains(&self, id: i32) -> bool {
        self.live.contains_key(&id)
    }

    pub fn len(&self) -> usize {
        self.live.len()
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }
}
