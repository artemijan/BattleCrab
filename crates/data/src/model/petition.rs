use rustc_hash::FxHashMap;

use enum_ordinalize::Ordinalize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Ordinalize, strum::IntoStaticStr)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE", const_into_str)]
#[repr(i32)]
#[ordinalize(from_ordinal(const fn from_ordinal, doc = "`values()[ordinal]` — note the wire value is this **plus one**."))]
pub enum PetitionType {
    Immobility = 0,
    RecoveryRelated = 1,
    BugReport = 2,
    QuestRelated = 3,
    BadUser = 4,
    Suggestions = 5,
    GameTip = 6,
    OperationRelated = 7,
    Other = 8,
}

impl PetitionType {
    /// The wire value is 1-indexed.
    #[must_use]
    pub fn from_wire(type_id: i32) -> Option<Self> {
        Self::from_ordinal(type_id.checked_sub(1)?)
    }

    #[must_use]
    pub fn as_label(self) -> String {
        self.into_str().replace('_', " ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetitionState {
    Pending,
    ResponderCancel,
    ResponderMissing,
    ResponderReject,
    PetitionerCancel,
    Completed,
    InProcess,
}

pub struct Petition {
    pub id: i32,
    pub ptype: PetitionType,
    pub state: PetitionState,
    pub content: String,
    pub petitioner: i32,
    pub petitioner_name: String,
    pub responder: Option<i32>,
    pub responder_name: Option<String>,
    pub submit_time: i64,
    /// Serialized `CreatureSay` packets, replayed to a petitioner who
    /// reconnects mid-consultation.
    pub log: Vec<Vec<u8>>,
}

impl Petition {
    #[must_use]
    pub fn involves(&self, object_id: i32) -> bool {
        self.petitioner == object_id || self.responder == Some(object_id)
    }
}

#[derive(Default)]
pub struct PetitionManager {
    pub pending: FxHashMap<i32, Petition>,
    pub completed: FxHashMap<i32, Petition>,
    next_id: i32,
}

impl PetitionManager {
    /// The receipt number a player sees is an object id (`pooled`); with the
    /// pool dry the manager's own counter stands in.
    fn alloc_id(&mut self, pooled: Option<i32>) -> i32 {
        if let Some(id) = pooled {
            return id;
        }
        self.next_id += 1;
        self.next_id
    }

    pub fn submit(
        &mut self,
        pooled: Option<i32>,
        petitioner: i32,
        petitioner_name: String,
        content: String,
        ptype: PetitionType,
    ) -> i32 {
        let id = self.alloc_id(pooled);
        self.pending.insert(
            id,
            Petition {
                id,
                ptype,
                state: PetitionState::Pending,
                content,
                petitioner,
                petitioner_name,
                responder: None,
                responder_name: None,
                submit_time: commons::util::now_millis(),
                log: Vec::new(),
            },
        );
        id
    }

    /// Pending plus completed: the per-day cap counts both.
    #[must_use]
    pub fn player_total_petition_count(&self, petitioner: i32) -> usize {
        self.pending
            .values()
            .chain(self.completed.values())
            .filter(|p| p.petitioner == petitioner)
            .count()
    }

    #[must_use]
    pub fn is_player_petition_pending(&self, petitioner: i32) -> bool {
        self.pending.values().any(|p| p.petitioner == petitioner)
    }

    #[must_use]
    pub fn pending_id_of(&self, petitioner: i32) -> Option<i32> {
        self.pending
            .values()
            .find(|p| p.petitioner == petitioner)
            .map(|p| p.id)
    }

    #[must_use]
    pub fn is_player_in_consultation(&self, object_id: i32) -> bool {
        self.pending
            .values()
            .any(|p| p.state == PetitionState::InProcess && p.involves(object_id))
    }

    #[must_use]
    pub fn active_id_of(&self, object_id: i32) -> Option<i32> {
        self.pending
            .values()
            .find(|p| p.state == PetitionState::InProcess && p.involves(object_id))
            .map(|p| p.id)
    }

    /// Returns `(id, is_petitioner)`; `false` means they are the responding GM.
    #[must_use]
    pub fn participation_of(&self, object_id: i32) -> Option<(i32, bool)> {
        self.pending.values().find_map(|p| {
            if p.petitioner == object_id {
                Some((p.id, true))
            } else if p.responder == Some(object_id) {
                Some((p.id, false))
            } else {
                None
            }
        })
    }

    #[must_use]
    pub fn any_in_process(&self) -> bool {
        self.pending
            .values()
            .any(|p| p.state == PetitionState::InProcess)
    }

    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn take_pending(&mut self, id: i32) -> Option<Petition> {
        self.pending.remove(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn petition_type_wire_values_are_one_indexed() {
        let expected = [
            (PetitionType::Immobility, 1),
            (PetitionType::RecoveryRelated, 2),
            (PetitionType::BugReport, 3),
            (PetitionType::QuestRelated, 4),
            (PetitionType::BadUser, 5),
            (PetitionType::Suggestions, 6),
            (PetitionType::GameTip, 7),
            (PetitionType::OperationRelated, 8),
            (PetitionType::Other, 9),
        ];
        for (kind, wire) in expected {
            assert_eq!(PetitionType::from_wire(wire), Some(kind), "{kind:?}");
        }
        for wire in [i32::MIN, -1, 0, 10, i32::MAX] {
            assert_eq!(PetitionType::from_wire(wire), None, "{wire}");
        }
    }
}
