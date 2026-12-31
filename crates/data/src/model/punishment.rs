//! Keyed by the affected value plus [`PunishmentAffect`] and
//! [`PunishmentType`], so matching a player means checking all four affect
//! keys.

/// The variant name persists in `punishments.type`; a row with an unknown one
/// is skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE", const_into_str)]
pub enum PunishmentType {
    Ban,
    ChatBan,
    PartyBan,
    Jail,
}

/// `None` still writes the audit record: it is "log only", not "ignore".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, strum::EnumString, strum::IntoStaticStr)]
#[strum(
    serialize_all = "SCREAMING_SNAKE_CASE",
    const_into_str,
    ascii_case_insensitive
)]
pub enum IllegalActionPunishment {
    None,
    Broadcast,
    #[default]
    Kick,
    #[strum(serialize = "KICKBAN")]
    KickBan,
    Jail,
}

impl IllegalActionPunishment {
    /// Case-insensitive; an unknown name gives `None`, not the configured
    /// default.
    #[must_use]
    pub fn find_by_name(name: &str) -> Self {
        name.parse().unwrap_or(Self::None)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE", const_into_str)]
pub enum PunishmentAffect {
    Account,
    Character,
    Ip,
    Hwid,
}

#[derive(Debug, Clone)]
pub struct Punishment {
    pub id: i32,
    pub key: String,
    pub affect: PunishmentAffect,
    pub ptype: PunishmentType,
    /// Absolute unix millis, 0 = permanent.
    pub expiration: i64,
    pub reason: String,
    pub punished_by: String,
}

impl Punishment {
    #[must_use]
    pub fn is_expired(&self, now: i64) -> bool {
        self.expiration > 0 && now > self.expiration
    }
}

#[derive(Default)]
pub struct PunishmentManager {
    tasks: Vec<Punishment>,
    pub next_id: i32,
}

impl PunishmentManager {
    pub fn seed_next_id(&mut self, loaded: &[Punishment]) {
        self.next_id = loaded.iter().map(|p| p.id).max().unwrap_or(0) + 1;
    }

    pub fn alloc_id(&mut self) -> i32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Ignores an expired one. The same `(key, affect, type)` is replaced: a
    /// duplicate would keep the player punished after one `remove`.
    pub fn add(&mut self, task: Punishment, now: i64) {
        if task.is_expired(now) {
            return;
        }
        self.tasks
            .retain(|p| !(p.key == task.key && p.affect == task.affect && p.ptype == task.ptype));
        self.tasks.push(task);
    }

    #[must_use]
    pub fn has_punishment(
        &self,
        key: &str,
        affect: PunishmentAffect,
        ptype: PunishmentType,
    ) -> bool {
        self.get(key, affect, ptype).is_some()
    }

    #[must_use]
    pub fn get(
        &self,
        key: &str,
        affect: PunishmentAffect,
        ptype: PunishmentType,
    ) -> Option<&Punishment> {
        self.tasks
            .iter()
            .find(|p| p.key == key && p.affect == affect && p.ptype == ptype)
    }

    pub fn remove(
        &mut self,
        key: &str,
        affect: PunishmentAffect,
        ptype: PunishmentType,
    ) -> Option<Punishment> {
        let idx = self
            .tasks
            .iter()
            .position(|p| p.key == key && p.affect == affect && p.ptype == ptype)?;
        Some(self.tasks.swap_remove(idx))
    }

    /// Expiry timers remove by row id, so a re-jailed player is not released
    /// early.
    pub fn remove_by_id(&mut self, id: i32) -> Option<Punishment> {
        let idx = self.tasks.iter().position(|p| p.id == id)?;
        Some(self.tasks.swap_remove(idx))
    }

    pub fn iter(&self) -> impl Iterator<Item = &Punishment> {
        self.tasks.iter()
    }

    #[must_use]
    pub fn player_has(
        &self,
        ptype: PunishmentType,
        char_id: i32,
        account: &str,
        ip: &str,
        hwid: Option<&str>,
    ) -> bool {
        self.has_punishment(&char_id.to_string(), PunishmentAffect::Character, ptype)
            || self.has_punishment(account, PunishmentAffect::Account, ptype)
            || self.has_punishment(ip, PunishmentAffect::Ip, ptype)
            || hwid.is_some_and(|h| self.has_punishment(h, PunishmentAffect::Hwid, ptype))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_and_affect_names_round_trip() {
        for t in [
            PunishmentType::Ban,
            PunishmentType::ChatBan,
            PunishmentType::PartyBan,
            PunishmentType::Jail,
        ] {
            assert_eq!(t.into_str().parse(), Ok(t));
        }
        for a in [
            PunishmentAffect::Account,
            PunishmentAffect::Character,
            PunishmentAffect::Ip,
            PunishmentAffect::Hwid,
        ] {
            assert_eq!(a.into_str().parse(), Ok(a));
        }
        assert!("NOPE".parse::<PunishmentType>().is_err());
        assert!("NOPE".parse::<PunishmentAffect>().is_err());
    }

    #[test]
    fn is_expired_only_for_a_past_timed_stamp() {
        let base = |exp| Punishment {
            id: 1,
            key: "1".into(),
            affect: PunishmentAffect::Character,
            ptype: PunishmentType::Jail,
            expiration: exp,
            reason: String::new(),
            punished_by: String::new(),
        };
        assert!(!base(0).is_expired(1_000));
        assert!(!base(2_000).is_expired(1_000));
        assert!(base(500).is_expired(1_000));
    }

    #[test]
    fn add_has_remove_and_seed() {
        let mut m = PunishmentManager::default();
        m.seed_next_id(&[]);
        assert_eq!(m.next_id, 1);
        let id = m.alloc_id();
        assert_eq!(id, 1);
        m.add(
            Punishment {
                id,
                key: "42".into(),
                affect: PunishmentAffect::Character,
                ptype: PunishmentType::Jail,
                expiration: 0,
                reason: String::new(),
                punished_by: String::new(),
            },
            0,
        );
        assert!(m.has_punishment("42", PunishmentAffect::Character, PunishmentType::Jail));
        assert!(m.player_has(PunishmentType::Jail, 42, "acc", "1.2.3.4", None));
        assert!(!m.player_has(PunishmentType::Jail, 99, "acc", "1.2.3.4", None));
        assert!(!m.has_punishment("42", PunishmentAffect::Account, PunishmentType::Jail));
        assert!(!m.has_punishment("42", PunishmentAffect::Character, PunishmentType::Ban));

        assert!(
            m.remove("42", PunishmentAffect::Character, PunishmentType::Jail)
                .is_some()
        );
        assert!(!m.has_punishment("42", PunishmentAffect::Character, PunishmentType::Jail));
    }

    #[test]
    fn seed_next_id_clears_the_highest_loaded_id() {
        let mut m = PunishmentManager::default();
        let rows = vec![Punishment {
            id: 12,
            key: "1".into(),
            affect: PunishmentAffect::Ip,
            ptype: PunishmentType::Ban,
            expiration: 0,
            reason: String::new(),
            punished_by: String::new(),
        }];
        m.seed_next_id(&rows);
        assert_eq!(m.next_id, 13);
    }
}
