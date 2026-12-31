use rustc_hash::FxHashMap;

/// Read from `characters` (`base_class`) while offline, taken live while
/// online.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberInfo {
    pub object_id: i32,
    pub name: String,
    pub class_id: i32,
    pub level: i32,
}

/// A mentor has up to three mentees, a mentee one mentor.
#[derive(Debug, Default)]
pub struct Mentoring {
    /// `ExMentorList` lists a mentor's mentees by object id, not in the order
    /// the bonds were made.
    mentees: FxHashMap<i32, Vec<i32>>,
    info: FxHashMap<i32, MemberInfo>,
    /// Mentor → seq of the pending buff removal after logout.
    pub removal_timers: FxHashMap<i32, u64>,
    pub next_timer_seq: u64,
}

impl Mentoring {
    pub fn add(&mut self, mentor: i32, mentee: i32) {
        let list = self.mentees.entry(mentor).or_default();
        if let Err(at) = list.binary_search(&mentee) {
            list.insert(at, mentee);
        }
    }

    pub fn remove(&mut self, mentor: i32, mentee: i32) {
        if let Some(list) = self.mentees.get_mut(&mentor) {
            list.retain(|m| *m != mentee);
            if list.is_empty() {
                self.mentees.remove(&mentor);
            }
        }
    }

    #[must_use]
    pub fn is_mentor(&self, object_id: i32) -> bool {
        self.mentees.contains_key(&object_id)
    }

    #[must_use]
    pub fn mentor_of(&self, mentee: i32) -> Option<i32> {
        self.mentees
            .iter()
            .find(|(_, list)| list.contains(&mentee))
            .map(|(mentor, _)| *mentor)
    }

    #[must_use]
    pub fn is_mentee(&self, object_id: i32) -> bool {
        self.mentor_of(object_id).is_some()
    }

    pub fn mentees_of(&self, mentor: i32) -> &[i32] {
        self.mentees.get(&mentor).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn is_pair(&self, mentor: i32, mentee: i32) -> bool {
        self.mentees_of(mentor).contains(&mentee)
    }

    #[must_use]
    pub fn info(&self, object_id: i32) -> Option<&MemberInfo> {
        self.info.get(&object_id)
    }

    pub fn set_info(&mut self, info: MemberInfo) {
        self.info.insert(info.object_id, info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bonds_come_and_go() {
        let mut m = Mentoring::default();
        m.add(1, 10);
        m.add(1, 11);
        assert!(m.is_mentor(1));
        assert_eq!(m.mentor_of(11), Some(1));
        assert_eq!(m.mentees_of(1), &[10, 11]);
        m.remove(1, 10);
        assert!(m.is_mentor(1));
        m.remove(1, 11);
        assert!(!m.is_mentor(1), "no mentees, no mentor");
        assert!(!m.is_mentee(11));
    }
}
