#[derive(Debug, Clone)]
pub struct CommandChannel {
    /// Stays the original leader even if they disconnect.
    pub leader: i32,
    pub parties: Vec<u32>,
    pub level: i32,
}

impl CommandChannel {
    #[must_use]
    pub fn new(leader: i32, founding_party: u32, level: i32) -> Self {
        Self {
            leader,
            parties: vec![founding_party],
            level,
        }
    }

    #[must_use]
    pub fn contains_party(&self, party_id: u32) -> bool {
        self.parties.contains(&party_id)
    }

    #[must_use]
    pub fn is_leader(&self, object_id: i32) -> bool {
        self.leader == object_id
    }
}
