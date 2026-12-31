use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Debug, Clone, Default)]
pub struct Instance {
    pub template_id: i32,
    pub npcs: Vec<i32>,
    pub doors: Vec<i32>,
    /// Member → where an ORIGIN exit returns them.
    pub members: FxHashMap<i32, (i32, i32, i32)>,
    pub empty_since: Option<u64>,
    pub status: i32,
    pub vars: FxHashMap<String, i64>,
    /// Everyone let in, whether inside right now or not.
    pub allowed: FxHashSet<i32>,
    pub end_tick: Option<u64>,
    /// Bumped by every change of duration, so a superseded clean-up or destroy
    /// task is stale.
    pub cleanup_seq: u64,
    /// Only the last scheduled empty check may destroy: one armed before a
    /// re-entry must not.
    pub empty_checks_pending: u32,
    /// The re-entry penalty was already given on finish, so `destroy` must not
    /// give it again.
    pub reenter_applied: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct EjectDead {
    /// The eject tasks all wait the same time, so they fire in order and only
    /// the last one is live.
    pending: u32,
    armed_in: Option<i32>,
}

#[derive(Debug, Default)]
pub struct InstanceManager {
    next_id: i32,
    live: FxHashMap<i32, Instance>,
    /// Player → template → end of the re-entry penalty, unix ms.
    reenter: FxHashMap<i32, FxHashMap<i32, i64>>,
    eject_dead: FxHashMap<i32, EjectDead>,
}

impl InstanceManager {
    pub fn arm_eject_dead(&mut self, id: i32, player: i32) {
        let entry = self.eject_dead.entry(player).or_default();
        entry.pending += 1;
        entry.armed_in = Some(id);
    }

    pub fn cancel_eject_dead(&mut self, player: i32) {
        if let Some(entry) = self.eject_dead.get_mut(&player) {
            entry.armed_in = None;
        }
    }

    /// `None` when the task was replaced or cancelled.
    pub fn eject_dead_fired(&mut self, player: i32) -> Option<i32> {
        let entry = self.eject_dead.get_mut(&player)?;
        entry.pending = entry.pending.saturating_sub(1);
        if entry.pending > 0 {
            return None;
        }
        self.eject_dead.remove(&player).and_then(|e| e.armed_in)
    }

    pub fn empty_check_armed(&mut self, id: i32) {
        self.change(id, |inst| inst.empty_checks_pending += 1);
    }

    /// True only for the last check scheduled, with the instance still empty.
    pub fn empty_check_fired(&mut self, id: i32) -> bool {
        let Some(inst) = self.live.get_mut(&id) else {
            return false;
        };
        inst.empty_checks_pending = inst.empty_checks_pending.saturating_sub(1);
        inst.empty_checks_pending == 0 && inst.members.is_empty()
    }

    /// Memory only; the caller writes the row.
    pub fn set_reenter_penalty(&mut self, player: i32, template_id: i32, time: i64) {
        let times = self.reenter.entry(player).or_default();
        times.insert(template_id, time);
    }

    /// A passed penalty is dropped and reported in the second value: the caller
    /// must delete its row.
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

    /// Passed penalties are dropped and returned second: the caller must delete
    /// their rows.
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

    pub fn remove_reenter_penalty(&mut self, player: i32, template_id: i32) {
        if let Some(times) = self.reenter.get_mut(&player) {
            times.remove(&template_id);
        }
    }

    /// Ids start at 1: 0 is the overworld.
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

    fn change<R>(&mut self, id: i32, change: impl FnOnce(&mut Instance) -> R) -> Option<R> {
        self.live.get_mut(&id).map(change)
    }

    pub fn record_npc(&mut self, id: i32, npc_oid: i32) {
        self.change(id, |inst| inst.npcs.push(npc_oid));
    }

    pub fn record_door(&mut self, id: i32, door_oid: i32) {
        self.change(id, |inst| inst.doors.push(door_oid));
    }

    pub fn add_member(&mut self, id: i32, player: i32, return_to: (i32, i32, i32)) {
        self.change(id, |inst| {
            inst.members.insert(player, return_to);
            inst.empty_since = None;
        });
    }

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

    pub fn add_allowed(&mut self, id: i32, player: i32) {
        self.change(id, |inst| inst.allowed.insert(player));
    }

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

    #[must_use]
    pub fn status(&self, id: i32) -> i32 {
        self.live.get(&id).map_or(0, |i| i.status)
    }

    pub fn set_status(&mut self, id: i32, value: i32) {
        self.change(id, |inst| inst.status = value);
    }

    #[must_use]
    pub fn get_var(&self, id: i32, key: &str) -> i64 {
        self.live
            .get(&id)
            .and_then(|i| i.vars.get(key))
            .copied()
            .unwrap_or(0)
    }

    pub fn set_var(&mut self, id: i32, key: &str, value: i64) {
        self.change(id, |inst| inst.vars.insert(key.to_string(), value));
    }

    pub fn iter(&self) -> impl Iterator<Item = (i32, &Instance)> {
        self.live.iter().map(|(id, inst)| (*id, inst))
    }

    pub fn of_template(&self, template_id: i32) -> impl Iterator<Item = (i32, &Instance)> {
        self.iter()
            .filter(move |(_, i)| i.template_id == template_id)
    }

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
