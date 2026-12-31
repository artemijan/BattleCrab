use commons::number::ToNumber;
use enum_ordinalize::Ordinalize;

/// Values of the `siege_clans.type` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ordinalize)]
#[repr(i32)]
#[ordinalize(ordinal(pub const fn as_db, doc = "The `siege_clans.type` column value."))]
#[ordinalize(from_ordinal(pub const fn from_db, doc = "Inverse of [`SiegeClanType::as_db`] — `None` for a value no type has."))]
pub enum SiegeClanType {
    Owner = -1,
    Defender = 0,
    Attacker = 1,
    DefenderPending = 2,
}

#[derive(Debug, Clone, Copy)]
pub struct SiegeClan {
    pub clan_id: i32,
    pub kind: SiegeClanType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SiegeSpawn {
    pub npc_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

impl SiegeSpawn {
    #[must_use]
    pub const fn tower(npc_id: i32, at: (i32, i32, i32)) -> Self {
        Self {
            npc_id,
            x: at.0,
            y: at.1,
            z: at.2,
            heading: 0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Mercenary {
    pub item_id: i32,
    pub npc_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    /// The dropped ticket's object id; 0 for a row restored at boot and not yet
    /// re-dropped.
    pub ticket_oid: i32,
}

#[derive(Debug, Clone)]
pub struct Siege {
    pub castle_id: i32,
    pub clans: Vec<SiegeClan>,
    pub in_progress: bool,
    /// Castle owner at siege start (0 = NPC), to tell "defender held" from
    /// "attacker captured".
    pub first_owner_clan_id: i32,
    pub spawned_npcs: Vec<i32>,
    /// Live control towers. At 0 the mass gatekeeper's evacuation stretches
    /// from 30 s to 8 minutes; the count only picks the resurrection refusal
    /// message and never gates respawn.
    pub control_tower_count: i32,
    /// `(clan id, flag npc oid)`.
    pub flags: Vec<(i32, i32)>,
    /// By flag oid: the tick before which a struck HQ flag sends no new
    /// under-attack warning.
    pub flag_quiet_until: rustc_hash::FxHashMap<i32, u64>,
    /// The world tick the siege ends on; a countdown hop carrying an older
    /// value dies.
    pub siege_end_tick: u64,
    /// Bumped on every start of the auto task; a hop armed under an older value
    /// does nothing.
    pub auto_task_gen: u32,
    pub guards: Vec<GuardSlot>,
    /// Bumped whenever the garrison is unspawned, so a respawn armed for the
    /// old one does nothing.
    pub guard_epoch: u32,
    /// `(tower oid, trap zones it switched on)`; the zones go off when the
    /// tower goes.
    pub flame_towers: Vec<(i32, Vec<i32>)>,
}

#[derive(Debug, Clone, Copy)]
pub struct GuardSlot {
    pub spawn: SiegeSpawn,
    /// Seconds; 0 = never respawns.
    pub respawn_delay: i32,
    /// 0 while waiting to respawn.
    pub oid: i32,
    pub do_respawn: bool,
    /// 0 for none.
    pub tower_oid: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StationedGuard {
    pub spawn: SiegeSpawn,
    pub respawn_delay: i32,
}

impl Siege {
    #[must_use]
    pub fn new(castle_id: i32) -> Self {
        Self {
            castle_id,
            clans: Vec::new(),
            in_progress: false,
            first_owner_clan_id: 0,
            spawned_npcs: Vec::new(),
            control_tower_count: 0,
            flags: Vec::new(),
            flag_quiet_until: rustc_hash::FxHashMap::default(),
            siege_end_tick: 0,
            auto_task_gen: 0,
            guards: Vec::new(),
            guard_epoch: 0,
            flame_towers: Vec::new(),
        }
    }

    #[must_use]
    pub fn flag_count(&self, clan_id: i32) -> i32 {
        self.flags
            .iter()
            .filter(|&&(c, _)| c == clan_id)
            .count()
            .to_i32()
    }

    #[must_use]
    pub fn flag_of(&self, clan_id: i32) -> Option<i32> {
        self.flags
            .iter()
            .find(|&&(c, _)| c == clan_id)
            .map(|&(_, oid)| oid)
    }

    pub fn add_flag(&mut self, clan_id: i32, npc_oid: i32) {
        self.flags.push((clan_id, npc_oid));
    }

    pub fn remove_flag(&mut self, npc_oid: i32) -> bool {
        let before = self.flags.len();
        self.flags.retain(|&(_, oid)| oid != npc_oid);
        self.flags.len() != before
    }

    /// Owner or approved defender. Pending defenders are spectators, not a
    /// side.
    #[must_use]
    pub fn is_defender(&self, clan_id: i32) -> bool {
        self.clans.iter().any(|c| {
            c.clan_id == clan_id && matches!(c.kind, SiegeClanType::Owner | SiegeClanType::Defender)
        })
    }

    #[must_use]
    pub fn is_attacker(&self, clan_id: i32) -> bool {
        self.clans
            .iter()
            .any(|c| c.clan_id == clan_id && c.kind == SiegeClanType::Attacker)
    }

    /// 1 attacker, 2 defender, 0 uninvolved.
    #[must_use]
    pub fn side_of(&self, clan_id: i32) -> u8 {
        if self.is_attacker(clan_id) {
            1
        } else if self.is_defender(clan_id) {
            2
        } else {
            0
        }
    }

    #[must_use]
    pub fn defender_count(&self) -> usize {
        self.clans
            .iter()
            .filter(|c| matches!(c.kind, SiegeClanType::Owner | SiegeClanType::Defender))
            .count()
    }

    #[must_use]
    pub fn attacker_count(&self) -> usize {
        self.clans
            .iter()
            .filter(|c| c.kind == SiegeClanType::Attacker)
            .count()
    }

    #[must_use]
    pub fn has_attackers(&self) -> bool {
        self.clans.iter().any(|c| c.kind == SiegeClanType::Attacker)
    }

    #[must_use]
    pub fn is_registered(&self, clan_id: i32) -> bool {
        self.clans.iter().any(|c| c.clan_id == clan_id)
    }

    pub fn add_clan(&mut self, clan_id: i32, kind: SiegeClanType) {
        self.clans.push(SiegeClan { clan_id, kind });
    }

    pub fn remove_clan(&mut self, clan_id: i32) -> bool {
        let before = self.clans.len();
        self.clans.retain(|c| c.clan_id != clan_id);
        self.clans.len() != before
    }

    #[must_use]
    pub fn summary(&self) -> String {
        let count = |k: SiegeClanType| self.clans.iter().filter(|c| c.kind == k).count();
        format!(
            "attackers: {}, defenders: {}, pending defenders: {}",
            count(SiegeClanType::Attacker),
            count(SiegeClanType::Defender),
            count(SiegeClanType::DefenderPending),
        )
    }
}
