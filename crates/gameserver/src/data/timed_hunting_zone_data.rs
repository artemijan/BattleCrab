//! Port of `data/xml/TimedHuntingZoneData` — `data/TimedHuntingZoneData.xml`,
//! the Essence time-limited hunting zones: entry fee, level band, the time
//! budget and its refills.
//!
//! `pvpZone` / `noPvpZone` are not read: no zone in the file sets either, so
//! `TimedHuntingZone.onEnter`'s PvP / no-PvP branches never run.

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const TIMED_HUNTING_ZONE_FILE: &str = "data/TimedHuntingZoneData.xml";

/// Java `TimedHuntingZoneHolder`. The times are milliseconds except the two
/// refill pools, which the file and the client both keep in seconds.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TimedHuntingZone {
    pub zone_id: i32,
    pub initial_time: i64,
    pub max_added_time: i64,
    pub reset_delay: i64,
    pub entry_item_id: i32,
    pub entry_fee: i64,
    pub min_level: i32,
    pub max_level: i32,
    pub remain_refill_time: i32,
    pub refill_time_max: i32,
    pub instance_id: i32,
    pub solo_instance: bool,
    pub weekly: bool,
    pub use_world_prefix: bool,
    pub premium_only: bool,
    pub enter_location: (i32, i32, i32),
    pub exit_location: Option<(i32, i32, i32)>,
    pub is_even_week: bool,
    pub is_swap_week: bool,
}

impl TimedHuntingZone {
    fn new(zone_id: i32) -> Self {
        Self {
            zone_id,
            initial_time: 0,
            max_added_time: 0,
            reset_delay: 0,
            entry_item_id: 57,
            entry_fee: 10000,
            min_level: 1,
            max_level: 999,
            remain_refill_time: 3600,
            refill_time_max: 3600,
            instance_id: 0,
            solo_instance: true,
            weekly: false,
            use_world_prefix: false,
            premium_only: false,
            enter_location: (0, 0, 0),
            exit_location: None,
            is_even_week: true,
            is_swap_week: false,
        }
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct TimedHuntingZoneData {
    zones: HashMap<i32, TimedHuntingZone>,
    /// `getAllHuntingZones()`'s order: Java's `HashMap<Integer, …>` values.
    order: Vec<i32>,
}

impl TimedHuntingZoneData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) =
            std::fs::read_to_string(format!("{file_path}{TIMED_HUNTING_ZONE_FILE}"))
        {
            data.parse(&content);
        }
        if !data.zones.is_empty() {
            info!(
                "TimedHuntingZoneData: Loaded {} timed hunting zones.",
                data.zones.len()
            );
        }
        data
    }

    fn parse(&mut self, content: &str) {
        let mut enabled = false;
        let mut cur: Option<TimedHuntingZone> = None;
        let mut field: Option<String> = None;
        for event in xml::events_trimmed(content) {
            match event {
                Event::Start(e) => match e.name().as_ref() {
                    "list" => {
                        enabled = xml::attr_str(&e, "enabled")
                            .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                    }
                    "zone" if enabled => {
                        cur = xml::attr_i32(&e, "id").map(TimedHuntingZone::new);
                    }
                    name => field = Some(name.to_string()),
                },
                Event::Text(t) => {
                    let (Some(z), Some(name)) = (cur.as_mut(), field.take()) else {
                        continue;
                    };
                    let text = t.into_inner();
                    let text = text.trim();
                    let int = || text.parse::<i32>().unwrap_or(0);
                    let flag = || text.eq_ignore_ascii_case("true");
                    let loc = || {
                        let mut it = text.split(',').map(|v| v.trim().parse().unwrap_or(0));
                        (
                            it.next().unwrap_or(0),
                            it.next().unwrap_or(0),
                            it.next().unwrap_or(0),
                        )
                    };
                    match name.as_str() {
                        "enterLocation" => z.enter_location = loc(),
                        "exitLocation" => z.exit_location = Some(loc()),
                        "initialTime" => z.initial_time = int() as i64 * 1000,
                        "maxAddedTime" => z.max_added_time = int() as i64 * 1000,
                        "resetDelay" => z.reset_delay = int() as i64 * 1000,
                        "entryItemId" => z.entry_item_id = int(),
                        "entryFee" => z.entry_fee = int() as i64,
                        "minLevel" => z.min_level = int(),
                        "maxLevel" => z.max_level = int(),
                        "remainRefillTime" => z.remain_refill_time = int(),
                        "refillTimeMax" => z.refill_time_max = int(),
                        "instanceId" => z.instance_id = int(),
                        "soloInstance" => z.solo_instance = flag(),
                        "weekly" => z.weekly = flag(),
                        "useWorldPrefix" => z.use_world_prefix = flag(),
                        "zonePremiumUserOnly" => z.premium_only = flag(),
                        "isEvenWeek" => z.is_even_week = flag(),
                        "isSwapWeek" => z.is_swap_week = flag(),
                        _ => {}
                    }
                }
                Event::End(e) => {
                    field = None;
                    if e.name().as_ref() == "zone"
                        && let Some(z) = cur.take()
                    {
                        self.zones.insert(z.zone_id, z);
                    }
                }
                _ => {}
            }
        }
        self.order = crate::data::pet_data::java_hash_order(self.zones.keys().copied().collect());
    }

    /// `getHuntingZone(id)`.
    pub fn get(&self, zone_id: i32) -> Option<&TimedHuntingZone> {
        self.zones.get(&zone_id)
    }

    /// `getAllHuntingZones()`, in Java's iteration order.
    pub fn all(&self) -> impl Iterator<Item = &TimedHuntingZone> {
        self.order.iter().filter_map(|id| self.zones.get(id))
    }

    #[cfg(test)]
    pub fn from_zones(zones: Vec<TimedHuntingZone>) -> Self {
        let mut data = Self::default();
        for z in zones {
            data.zones.insert(z.zone_id, z);
        }
        data.order = crate::data::pet_data::java_hash_order(data.zones.keys().copied().collect());
        data
    }

    #[cfg(test)]
    pub fn zone_for_test(zone_id: i32) -> TimedHuntingZone {
        TimedHuntingZone::new(zone_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_shipped_zones() {
        let data = TimedHuntingZoneData::load_from(crate::data::DIST_GAME);
        assert_eq!(data.all().count(), 15);
        let isle = data.get(1).unwrap();
        assert_eq!(isle.enter_location, (6025, -2274, -2990));
        assert_eq!(isle.initial_time, 7_200_000);
        assert_eq!(isle.reset_delay, 86_400_000);
        assert_eq!(isle.max_added_time, 50_400_000);
        assert_eq!(isle.remain_refill_time, 43200);
        assert_eq!(isle.entry_item_id, 57);
        assert_eq!(isle.entry_fee, 10000);
        assert_eq!(isle.min_level, 76);
        assert!(!isle.weekly && isle.is_even_week && !isle.is_swap_week);
        let pagan = data.get(28).unwrap();
        assert_eq!(pagan.instance_id, 1021);
        assert!(!pagan.solo_instance);
        // `soloInstance` defaults to true, Ironheart Fortress included.
        assert!(data.get(35).unwrap().solo_instance);
        assert_eq!(data.get(108).unwrap().instance_id, 228);
        assert!(pagan.weekly && pagan.is_swap_week && !pagan.is_even_week);
        assert!(data.all().all(|z| z.exit_location.is_none()));
        // Java's HashMap order: 15 entries live in a 32-slot table.
        let order: Vec<i32> = data.all().map(|z| z.zone_id).collect();
        assert_eq!(
            order,
            [32, 1, 35, 4, 11, 12, 108, 110, 18, 23, 26, 27, 28, 29, 30]
        );
    }
}
