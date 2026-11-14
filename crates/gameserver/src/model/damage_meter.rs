//! Java `DamageMeterManager`'s state: the server side of the client's Damage
//! Meter window. Each player has their own meter, fed with the damage their
//! party, pets and servitors deal, and split into fights. The game-loop half
//! (recording, subscribing, the 1-second push) is `upkeep::damage_meter`; the
//! wire form is `server_packets::ex_damage_meter`.

use std::collections::HashMap;

/// Source kinds. A source index is `slot * 3 + kind`.
pub const KIND_PLAYER: i32 = 0;
pub const KIND_PET: i32 = 1;
pub const KIND_SERVITOR: i32 = 2;

/// Client limits.
pub const MAX_SLOTS: usize = 8;
pub const MAX_SOURCES: usize = MAX_SLOTS * 3;
/// Plus the live fight, 9 segments.
pub const MAX_FIGHTS: usize = 8;
pub const MAX_TIP_ROWS: usize = 9;
pub const MAX_DETAIL_ROWS: usize = 25;
pub const NO_SOURCE: i32 = 255;

/// Subscribe request bits.
pub const OPEN_DETAIL: i32 = 2;
pub const OPTION_MERGED_PETS: i32 = 1;
pub const OPTION_KEEP_RECORDING: i32 = 2;

/// Packet blocks.
pub const BLOCK_ROSTER: i32 = 1;
pub const BLOCK_SEGMENTS: i32 = 2;
pub const BLOCK_TOTALS: i32 = 4;
pub const BLOCK_TIP: i32 = 8;
pub const BLOCK_DETAIL: i32 = 16;

/// Shown segment selection.
pub const SELECT_CURRENT: i32 = 0;
pub const SELECT_FIGHT: i32 = 1;
pub const SELECT_OVERALL: i32 = 2;

/// Segment flags.
pub const FLAG_LIVE: i32 = 1;
pub const FLAG_RAID: i32 = 2;
pub const FLAG_PVP: i32 = 4;

/// Roster flags.
pub const ROSTER_DEPARTED: i32 = 1;
pub const ROSTER_HAS_PET: i32 = 2;
pub const ROSTER_HAS_SERVITOR: i32 = 4;
pub const ROSTER_PET_OUT: i32 = 8;
pub const ROSTER_SERVITOR_OUT: i32 = 16;

/// Row skill ids.
pub const SKILL_ATTACK: i32 = 0;
pub const SKILL_REFLECT: i32 = -1;

/// A new fight starts after 5 seconds without damage.
pub const FIGHT_TIMEOUT_MS: i64 = 5000;
/// The client heartbeats every 20 seconds while subscribed.
pub const HEARTBEAT_TIMEOUT_MS: i64 = 60000;
/// Data is cleared 30 minutes after the last fight.
pub const DATA_TIMEOUT_MS: i64 = 1_800_000;
pub const PUSH_INTERVAL_MS: u64 = 1000;

/// `DamageMeterManager._viewers`, plus whether the fixed-rate push task is
/// running (Java starts it with the manager; here it starts with the first
/// subscribe, which is the first moment it can have anything to do).
#[derive(Debug, Default)]
pub struct DamageMeter {
    pub viewers: HashMap<i32, Viewer>,
    pub push_running: bool,
}

/// Java `Viewer`: one player's meter state. The data is the player's own, so
/// a reset does not affect party members.
#[derive(Debug)]
pub struct Viewer {
    pub data: MeterData,
    pub open: i32,
    pub segment: i32,
    pub tip_source: i32,
    pub detail_source: i32,
    pub options: i32,
    /// -1: not seen yet this session.
    pub reset_seq: i32,
    pub subscribed: bool,
    /// Recording starts when the meter is first opened.
    pub recording_started: bool,
    /// When recording stops after a close without keep recording, 0 if not
    /// scheduled.
    pub stop_at: i64,
    pub last_heartbeat: i64,
    pub last_version: i32,
}

impl Default for Viewer {
    fn default() -> Self {
        Self {
            data: MeterData::default(),
            open: 0,
            segment: 0,
            tip_source: NO_SOURCE,
            detail_source: NO_SOURCE,
            options: 0,
            reset_seq: -1,
            subscribed: false,
            recording_started: false,
            stop_at: 0,
            last_heartbeat: 0,
            last_version: -1,
        }
    }
}

impl Viewer {
    pub fn is_recording(&self, now: i64) -> bool {
        self.recording_started && (self.subscribed || now < self.stop_at)
    }
}

/// Java `ViewSettings`: the client view settings, copied for each update.
#[derive(Debug, Clone, Copy)]
pub struct ViewSettings {
    pub open: i32,
    pub segment: i32,
    pub tip_source: i32,
    pub detail_source: i32,
    pub options: i32,
    pub reset_seq: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowKey {
    pub kind: i32,
    pub skill_id: i32,
    pub level: i32,
    pub sub_level: i32,
    pub dot: bool,
}

#[derive(Debug, Clone)]
pub struct RowStats {
    pub key: RowKey,
    pub damage: i64,
    pub hits: i32,
    pub crits: i32,
    pub max_hit: i64,
}

#[derive(Debug, Clone, Default)]
pub struct SourceStats {
    pub damage: i64,
    pub hits: i32,
    pub non_dot_hits: i32,
    pub crits: i32,
    pub max_hit: i64,
    pub npc_id: i32,
    /// Java's `HashMap<RowKey, RowStats>`, kept in first-hit order so the
    /// stable damage sort breaks ties the same way every time.
    pub rows: Vec<RowStats>,
}

impl SourceStats {
    fn add(&mut self, key: RowKey, amount: i64, critical: bool) {
        self.damage += amount;
        self.hits += 1;
        if !key.dot {
            self.non_dot_hits += 1;
        }
        if critical {
            self.crits += 1;
        }
        self.max_hit = self.max_hit.max(amount);

        let row = match self.rows.iter().position(|r| r.key == key) {
            Some(i) => &mut self.rows[i],
            None => {
                self.rows.push(RowStats {
                    key,
                    damage: 0,
                    hits: 0,
                    crits: 0,
                    max_hit: 0,
                });
                self.rows.last_mut().expect("just pushed")
            }
        };
        row.damage += amount;
        row.hits += 1;
        if critical {
            row.crits += 1;
        }
        row.max_hit = row.max_hit.max(amount);
    }
}

/// What `Segment.add` reads off the damaged creature.
#[derive(Debug, Clone, Copy)]
pub struct HitTarget {
    /// `getId()`: the NPC template id.
    pub npc_id: i32,
    /// `isRaid()`.
    pub raid: bool,
    /// `isPlayable()`.
    pub playable: bool,
    /// `isNpc()` (a summon is not one).
    pub npc: bool,
}

#[derive(Debug, Clone)]
pub struct Segment {
    pub seq: i32,
    pub start: i64,
    pub last: i64,
    pub flags: i32,
    pub raid_npc_id: i32,
    /// Damage per NPC id, in first-hit order (Java's `HashMap`).
    pub target_damage: Vec<(i32, i64)>,
    pub sources: [Option<SourceStats>; MAX_SOURCES],
}

impl Segment {
    fn new(seq: i32, time: i64) -> Self {
        Self {
            seq,
            start: time,
            last: time,
            flags: 0,
            raid_npc_id: 0,
            target_damage: Vec::new(),
            sources: std::array::from_fn(|_| None),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        source: usize,
        npc_id: i32,
        target: HitTarget,
        key: RowKey,
        amount: i64,
        critical: bool,
        time: i64,
    ) {
        self.last = self.last.max(time);
        if target.raid {
            self.flags |= FLAG_RAID;
            self.raid_npc_id = target.npc_id;
        } else if target.playable {
            self.flags |= FLAG_PVP;
        }
        if target.npc {
            match self
                .target_damage
                .iter_mut()
                .find(|(id, _)| *id == target.npc_id)
            {
                Some((_, d)) => *d += amount,
                None => self.target_damage.push((target.npc_id, amount)),
            }
        }
        let stats = self.sources[source].get_or_insert_with(SourceStats::default);
        stats.npc_id = npc_id;
        stats.add(key, amount, critical);
    }

    pub fn duration(&self, now: i64, live: bool) -> i32 {
        ((if live { now } else { self.last }) - self.start).clamp(0, i64::from(i32::MAX)) as i32
    }

    /// The raid boss if one was hit, else the NPC that took the most damage.
    pub fn label_npc_id(&self) -> i32 {
        if self.raid_npc_id > 0 {
            return self.raid_npc_id;
        }
        let mut npc_id = 0;
        let mut best = 0;
        for &(id, damage) in &self.target_damage {
            if damage > best {
                best = damage;
                npc_id = id;
            }
        }
        npc_id
    }
}

/// What the roster shows of an online player: Java reads it straight off the
/// `Player`, the port snapshots it from the world first.
#[derive(Debug, Clone, Default)]
pub struct RosterView {
    pub name: String,
    pub class_id: i32,
    pub level: i32,
    /// `(npc id, pet data index, level, name)` of the pet out.
    pub pet: Option<(i32, i32, i32, String)>,
    /// `(npc id, level, name)` of the first servitor out.
    pub servitor: Option<(i32, i32, String)>,
}

#[derive(Debug, Clone)]
pub struct RosterEntry {
    pub object_id: i32,
    pub name: String,
    pub class_id: i32,
    pub level: i32,
    pub departed: bool,
    pub pet_npc_id: i32,
    pub pet_index: i32,
    pub pet_level: i32,
    /// `None` until a pet was seen: what `ROSTER_HAS_PET` tests.
    pub pet_name: Option<String>,
    pub pet_out: bool,
    pub servitor_npc_id: i32,
    pub servitor_level: i32,
    pub servitor_name: Option<String>,
    pub servitor_out: bool,
}

/// Java `RosterEntry.toString()`, the change detector: everything shown
/// except the pet index.
type RosterState = (
    String,
    i32,
    i32,
    bool,
    i32,
    i32,
    Option<String>,
    bool,
    i32,
    i32,
    Option<String>,
    bool,
);

impl RosterEntry {
    fn new(object_id: i32) -> Self {
        Self {
            object_id,
            name: String::new(),
            class_id: 0,
            level: 0,
            departed: false,
            pet_npc_id: 0,
            pet_index: 0,
            pet_level: 0,
            pet_name: None,
            pet_out: false,
            servitor_npc_id: 0,
            servitor_level: 0,
            servitor_name: None,
            servitor_out: false,
        }
    }

    fn state(&self) -> RosterState {
        (
            self.name.clone(),
            self.class_id,
            self.level,
            self.departed,
            self.pet_npc_id,
            self.pet_level,
            self.pet_name.clone(),
            self.pet_out,
            self.servitor_npc_id,
            self.servitor_level,
            self.servitor_name.clone(),
            self.servitor_out,
        )
    }

    /// `player` is `None` when offline. Returns whether anything shown in the
    /// roster changed.
    fn update(&mut self, player: Option<&RosterView>, in_group: bool) -> bool {
        let old = self.state();
        self.departed = !in_group;
        match player {
            Some(p) => {
                self.name.clone_from(&p.name);
                self.class_id = p.class_id;
                self.level = p.level;
                self.pet_out = p.pet.is_some();
                if let Some((npc_id, index, level, name)) = &p.pet {
                    self.pet_npc_id = *npc_id;
                    self.pet_index = *index;
                    self.pet_level = *level;
                    self.pet_name = Some(name.clone());
                }
                self.servitor_out = p.servitor.is_some();
                if let Some((npc_id, level, name)) = &p.servitor {
                    self.servitor_npc_id = *npc_id;
                    self.servitor_level = *level;
                    self.servitor_name = Some(name.clone());
                }
            }
            None => {
                self.pet_out = false;
                self.servitor_out = false;
            }
        }
        old != self.state()
    }

    pub fn flags(&self) -> i32 {
        let mut flags = 0;
        if self.departed {
            flags |= ROSTER_DEPARTED;
        }
        if self.pet_name.is_some() {
            flags |= ROSTER_HAS_PET;
            if self.pet_out {
                flags |= ROSTER_PET_OUT;
            }
        }
        if self.servitor_name.is_some() {
            flags |= ROSTER_HAS_SERVITOR;
            if self.servitor_out {
                flags |= ROSTER_SERVITOR_OUT;
            }
        }
        flags
    }
}

/// Java `MeterData`: one viewer's damage records.
#[derive(Debug)]
pub struct MeterData {
    pub roster: [Option<RosterEntry>; MAX_SLOTS],
    pub fights: Vec<Segment>,
    pub current: Option<Segment>,
    pub overall: Option<Segment>,
    pub overall_combat_ms: i64,
    pub next_seq: i32,
    pub roster_version: i32,
    pub version: i32,
    pub last_fight_time: i64,
}

impl Default for MeterData {
    fn default() -> Self {
        Self {
            roster: std::array::from_fn(|_| None),
            fights: Vec::new(),
            current: None,
            overall: None,
            overall_combat_ms: 0,
            next_seq: 1,
            roster_version: 0,
            version: 0,
            last_fight_time: 0,
        }
    }
}

impl MeterData {
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        owner_id: i32,
        owner: &RosterView,
        kind: i32,
        npc_id: i32,
        target: HitTarget,
        key: RowKey,
        damage: i64,
        critical: bool,
        time: i64,
    ) {
        let Some(slot) = self.slot(owner_id, Some(owner)) else {
            return;
        };
        if self.roster[slot]
            .as_mut()
            .is_some_and(|e| e.update(Some(owner), true))
        {
            self.roster_version += 1;
        }

        self.close_expired_fight(time);
        if self.current.is_none() {
            self.current = Some(Segment::new(self.next_seq, time));
            self.next_seq += 1;
        }
        if self.overall.is_none() {
            self.overall = Some(Segment::new(0, time));
        }

        let source = slot * 3 + kind as usize;
        let npc_id = if kind == KIND_PLAYER { 0 } else { npc_id };
        for segment in [self.current.as_mut(), self.overall.as_mut()]
            .into_iter()
            .flatten()
        {
            segment.add(source, npc_id, target, key, damage, critical, time);
        }
        self.last_fight_time = time;
        self.version += 1;
    }

    /// Clears all fights. The roster is kept so slots stay stable.
    pub fn clear(&mut self) {
        self.fights.clear();
        self.current = None;
        self.overall = None;
        self.overall_combat_ms = 0;
        self.last_fight_time = 0;
        self.version += 1;
    }

    pub fn is_expired(&self, now: i64) -> bool {
        self.last_fight_time > 0 && now - self.last_fight_time > DATA_TIMEOUT_MS
    }

    pub fn close_expired_fight(&mut self, now: i64) {
        if self
            .current
            .as_ref()
            .is_some_and(|c| now - c.last > FIGHT_TIMEOUT_MS)
        {
            let current = self.current.take().expect("checked");
            self.overall_combat_ms += i64::from(current.duration(now, false));
            self.fights.push(current);
            while self.fights.len() > MAX_FIGHTS {
                self.fights.remove(0);
            }
            self.version += 1;
        }
    }

    /// Java `syncRoster`: adds the viewer's group to the roster and marks the
    /// departed. `members` is the viewer's party (or the viewer alone) with
    /// each one's view; `lookup` answers `World.getPlayer` for a roster entry
    /// (`None` when offline).
    pub fn sync_roster(
        &mut self,
        members: &[(i32, RosterView)],
        lookup: impl Fn(i32) -> Option<RosterView>,
    ) {
        for (oid, view) in members {
            self.slot(*oid, Some(view));
        }
        for i in 0..MAX_SLOTS {
            let Some(entry) = self.roster[i].as_mut() else {
                continue;
            };
            let player = lookup(entry.object_id);
            let in_group =
                player.is_some() && members.iter().any(|(oid, _)| *oid == entry.object_id);
            if entry.update(player.as_ref(), in_group) {
                self.roster_version += 1;
                self.version += 1;
            }
        }
    }

    /// Java `getSlot`: the player's roster slot, taking the first free one for
    /// a newcomer; `None` when all eight are taken.
    fn slot(&mut self, object_id: i32, view: Option<&RosterView>) -> Option<usize> {
        let mut free = None;
        for (i, e) in self.roster.iter().enumerate().take(MAX_SLOTS) {
            match e {
                None => {
                    if free.is_none() {
                        free = Some(i);
                    }
                }
                Some(e) if e.object_id == object_id => return Some(i),
                Some(_) => {}
            }
        }
        if let Some(i) = free {
            let mut entry = RosterEntry::new(object_id);
            entry.update(view, true);
            self.roster[i] = Some(entry);
            self.roster_version += 1;
            self.version += 1;
        }
        free
    }

    pub fn has_live_fight(&self) -> bool {
        self.current.is_some()
    }

    pub fn overall_ms(&self, now: i64) -> i32 {
        let live = self
            .current
            .as_ref()
            .map_or(0, |c| i64::from(c.duration(now, true)));
        (self.overall_combat_ms + live).min(i64::from(i32::MAX)) as i32
    }
}
