use bevy_ecs::component::Component;
use commons::util::parsed_or;
use rustc_hash::FxHashMap;

#[derive(Component, Debug, Clone, Default)]
pub struct PlayerVariables(pub FxHashMap<String, String>);

/// Write every change through to the DB.
#[derive(Component, Debug, Clone, Default)]
pub struct AccountVariables(pub FxHashMap<String, String>);

#[derive(Component, Debug, Clone, Copy)]
pub struct BlockCheckerPlayer {
    pub arena: usize,
}

impl PlayerVariables {
    #[must_use]
    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        self.0
            .get(key)
            .map_or(default, |v| v.eq_ignore_ascii_case("true"))
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.0.insert(key.to_string(), value.to_string());
    }

    #[must_use]
    pub fn get_int(&self, key: &str, default: i32) -> i32 {
        parsed_or(&self.0, key, default)
    }

    pub fn set_int(&mut self, key: &str, value: i32) {
        self.0.insert(key.to_string(), value.to_string());
    }

    #[must_use]
    pub fn get_long(&self, key: &str, default: i64) -> i64 {
        parsed_or(&self.0, key, default)
    }

    pub fn set_long(&mut self, key: &str, value: i64) {
        self.0.insert(key.to_string(), value.to_string());
    }

    pub fn remove(&mut self, key: &str) {
        self.0.remove(key);
    }

    /// `k-v` pairs joined by commas; a bad pair is skipped.
    #[must_use]
    pub fn get_int_map(&self, key: &str) -> Vec<(i32, i32)> {
        self.0.get(key).map_or_default(|v| {
            v.split(',')
                .filter_map(|pair| {
                    let (k, v) = pair.split_once('-')?;
                    Some((k.parse().ok()?, v.parse().ok()?))
                })
                .collect()
        })
    }

    pub fn set_int_map(&mut self, key: &str, map: &[(i32, i32)]) {
        if map.is_empty() {
            self.0.remove(key);
            return;
        }
        let joined = map
            .iter()
            .map(|(k, v)| format!("{k}-{v}"))
            .collect::<Vec<_>>()
            .join(",");
        self.0.insert(key.to_string(), joined);
    }

    #[must_use]
    pub fn get_int_list(&self, key: &str) -> Vec<i32> {
        self.0
            .get(key)
            .map_or_default(|v| v.split(',').filter_map(|s| s.parse().ok()).collect())
    }

    pub fn set_int_list(&mut self, key: &str, list: &[i32]) {
        if list.is_empty() {
            self.0.remove(key);
            return;
        }
        let joined: Vec<String> = list.iter().map(i32::to_string).collect();
        self.0.insert(key.to_string(), joined.join(","));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionStatus {
    Available = 1,
    NotAvailable = 2,
    Completed = 3,
}

impl MissionStatus {
    #[must_use]
    pub fn client_id(self) -> i32 {
        self as i32
    }

    #[must_use]
    pub fn from_client_id(id: i32) -> Self {
        match id {
            1 => Self::Available,
            3 => Self::Completed,
            _ => Self::NotAvailable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissionEntry {
    pub status: MissionStatus,
    pub progress: i32,
    pub last_completed: i64,
    /// Never saved: a claimed one-time mission stays listed until the next
    /// login.
    pub recently_completed: bool,
}

impl Default for MissionEntry {
    fn default() -> Self {
        Self {
            status: MissionStatus::NotAvailable,
            progress: 0,
            last_completed: 0,
            recently_completed: false,
        }
    }
}

#[derive(Component, Debug, Clone, Default)]
pub struct DailyMissionEntries(pub FxHashMap<i32, MissionEntry>);

pub const VITALITY_ITEMS_USED: &str = "VITALITY_ITEMS_USED";

/// Absent = shown.
pub const HAIR_ACCESSORY_ENABLED: &str = "HAIR_ACCESSORY_ENABLED";

/// Not stored; dying ends it.
#[derive(Component, Debug, Clone, Copy)]
pub struct CharmOfCourage;

#[derive(Component, Debug, Clone, Copy)]
pub struct DoorRequest(pub i32);

#[derive(Component, Debug, Default)]
pub struct ZoneBuilder {
    pub points: Vec<(i32, i32, i32)>,
    pub save_pending: bool,
}

pub const VISUAL_HAIR_ID: &str = "visualHairId";
pub const VISUAL_HAIR_COLOR_ID: &str = "visualHairColorId";
pub const VISUAL_FACE_ID: &str = "visualFaceId";

pub const ABILITY_POINTS_USED_MAIN_CLASS: &str = "ABILITY_POINTS_USED";
pub const ABILITY_POINTS_USED_DUAL_CLASS: &str = "ABILITY_POINTS_DUAL_CLASS_USED";

/// The raw bytes joined by tabs, replayed verbatim by `ExUISetting`.
pub const UI_KEY_MAPPING: &str = "UI_KEY_MAPPING";

/// Counts up, so the daily reset writes 0: the allowance is config and can
/// change under a stored value.
pub const WORLD_CHAT_USED: &str = "WORLD_CHAT_USED";

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the switches of the client's auto play panel"
)]
pub struct AutoPlaySettings {
    pub active: bool,
    /// Off: the loop acquires a target but never swings.
    pub auto_attack: bool,
    pub pickup: bool,
    pub respectful_hunting: bool,
    pub short_range: bool,
    pub next_target_mode: i32,
    pub potion_percent: i32,
    pub options: i32,
}

impl Default for AutoPlaySettings {
    fn default() -> Self {
        Self {
            active: false,
            auto_attack: false,
            pickup: true,
            respectful_hunting: true,
            short_range: false,
            next_target_mode: 1,
            potion_percent: 50,
            options: 0,
        }
    }
}

#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoUseSettings {
    pub buffs: Vec<i32>,
    pub skills: Vec<i32>,
    pub skill_index: usize,
    pub supply_items: Vec<i32>,
    pub potion_item: i32,
}

/// Keyed by `slot + page * 12`; ordered so that `ShortCutInit` is stable.
#[derive(Component, Debug, Clone, Default)]
pub struct Shortcuts(pub std::collections::BTreeMap<i32, crate::model::shortcut::Shortcut>);

#[derive(Component, Debug, Clone)]
pub struct Macros {
    pub next_id: i32,
    pub entries: Vec<crate::model::shortcut::Macro>,
}

#[derive(Component, Debug, Clone, Default)]
pub struct AdminVisuals(pub Vec<i16>);

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct InCrystallize;

#[derive(Component, Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent GM toggles, one per `//` command"
)]
pub struct AdminFlags {
    pub invul: bool,
    pub undying: bool,
    pub hidden: bool,
    /// Affects whispers only: the sender is told the player is not online. It
    /// is not block-all, which is [`Self::message_refusal`].
    pub silence: bool,
    /// Read it through `social::chat::block_list::is_blocked`, never directly.
    pub message_refusal: bool,
    pub diet: bool,
    pub paralyzed: bool,
    pub untargetable: bool,
    /// Overrides a template's `targetable="false"`.
    pub targetable_forced: bool,
}

/// Slot 0 = the lane (1–8), slot 1 = the price tier (1–8); 0 = unset.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RaceTicket(pub [i32; 2]);

/// HTML bypasses without an `npc_` prefix resolve their NPC through this; the
/// distance check at use time is the only guard.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastFolkNpc(pub i32);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastQuestNpc(pub i32);

/// Epoch ms; walking is refused until then. Absent = 0.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotMoveUntil(pub i64);

/// A new cast or a stop bumps `cast_seq`, which voids the older reel and cast
/// tasks.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FishingSession {
    pub is_fishing: bool,
    pub cast_seq: u64,
    pub bait_x: i32,
    pub bait_y: i32,
    pub bait_z: i32,
    pub wait_ms: i32,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct InTrainingCamp {
    pub return_pos: (i32, i32, i32),
}

/// Kept apart from [`OlympiadObserver`]: the two have their own leave packets,
/// and answering the wrong one would strand a viewer.
#[derive(Component, Debug, Clone, Copy)]
pub struct Observing {
    pub return_pos: (i32, i32, i32),
}

#[derive(Component, Debug, Clone, Copy)]
pub struct OlympiadObserver {
    pub return_pos: (i32, i32, i32),
    pub arena: i32,
}

/// The flag takes half damage.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdvancedHeadquarter;
