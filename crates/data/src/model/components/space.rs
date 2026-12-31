use bevy_ecs::component::Component;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

impl Position {
    #[must_use]
    pub fn distance_2d(&self, other: &Position) -> f64 {
        let dx = f64::from(other.x) - f64::from(self.x);
        let dy = f64::from(other.y) - f64::from(self.y);
        (dx.powi(2) + dy.powi(2)).sqrt()
    }

    #[must_use]
    pub fn distance_3d(&self, other: &Position) -> f64 {
        let square = |a: i32, b: i32| (f64::from(a) - f64::from(b)).powi(2);
        (square(self.x, other.x) + square(self.y, other.y) + square(self.z, other.z)).sqrt()
    }
}

/// Absent = instance 0, the shared world. Objects interact only within one
/// instance.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstanceId(pub i32);

/// On instance door copies only; overworld doors use the `geo.doors` flags.
#[derive(Component, Debug, Clone, Copy)]
pub struct InstanceDoorOpen(pub bool);

#[derive(Component, Debug, Clone, Copy)]
pub struct InstanceSpawn {
    pub group_idx: usize,
    pub npc_idx: usize,
}

/// Keep in step with `Position`: visibility and broadcasts compare this, never
/// coordinates.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionCell(pub crate::model::region::RegionKey);

#[derive(Component, Debug, Default)]
pub struct SeenCreatures(pub rustc_hash::FxHashSet<i32>);

#[derive(Component, Debug, Default)]
pub struct ScriptZones(pub Vec<i32>);

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct HiddenNpc;

#[derive(Component, Debug, Default)]
pub struct TeleportZones(pub Vec<usize>);

#[derive(Component, Debug, Clone, Copy)]
pub struct Collision {
    pub radius: f64,
    pub height: f64,
}

#[derive(Component, Debug, Clone, PartialEq)]
pub struct Movement(pub crate::model::movement::MoveData);

impl Movement {
    #[must_use]
    pub fn has_next_point(&self) -> bool {
        let route = self.0.geo_path.as_ref();
        route.is_some_and(crate::model::movement::GeoPath::has_next)
    }
}

/// A path reply with an older `seq` is stale and dropped.
#[derive(Component, Debug, Clone, Copy)]
pub struct PathWait {
    pub seq: u64,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ClientPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

/// Bounds how far a player's own position reports may carry them; absent until
/// the first report.
#[derive(Component, Debug, Clone, Copy)]
pub struct ReportBudget {
    /// The last accepted report or where the server last put the player,
    /// whichever is newer.
    pub at: (i32, i32, i32),
    pub distance: f64,
    pub speed: f64,
    pub refilled_tick: u64,
    pub quiet_until_tick: u64,
}

/// The range is latched when the follow starts (100 less for a moving target)
/// and never refreshed; the engage gate is 100 wider only while following.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Following {
    pub target_object_id: i32,
    pub offset: i32,
}

/// `seq` keys the 1 s task chain, so a stopped or restarted follow leaves the
/// old chain inert.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct NpcFollow {
    pub target_object_id: i32,
    pub seq: u64,
    /// Only then are the follower's moves announced as `MoveToPawn`.
    pub follow_intention: bool,
}

/// Lets the next think test the engage range before the walk has ended.
#[derive(Component, Debug, Clone, Copy)]
pub struct FollowRevalidate;

/// Set every 2 s on a geodata walk: the next think may re-aim a plain chase (a
/// ground item, a door).
#[derive(Component, Debug, Clone, Copy)]
pub struct RouteRevalidate;

/// Stops a re-path or `MoveToPawn` more than once a second toward the same pawn
/// at the same offset.
#[derive(Component, Debug, Clone, Copy)]
pub struct MoveToPawnState {
    pub target_object_id: i32,
    pub offset: i32,
    pub timeout_tick: u64,
}

/// Never cleared, only overwritten by the next ground cast: the channeling tick
/// re-reads it.
#[derive(Component, Debug, Clone, Copy)]
pub struct GroundSkillTarget {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Component, Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent zone memberships; a creature can be in several at once"
)]
pub struct ZoneFlags {
    pub mask: u8,
    pub last_validate: (i32, i32, i32),
    /// Starts at 0, not a valid code, so the first revalidate pushes the real
    /// one; without it the client refuses to open the world map.
    pub last_compass: i32,
    /// A siege zone is a combat zone only while its siege runs, which `mask`
    /// cannot express.
    pub in_active_siege: bool,
    pub danger_area: bool,
    pub in_fishing_zone: bool,
    /// 0 = none; a `FishingZonePoll` task with another value does nothing.
    pub fishing_poll_seq: u64,
    /// 1 = blue, 2 = red, 0 = neither.
    pub tvt_hq_zone: u8,
    pub sayune_zone: Option<usize>,
    /// Set only for a player who qualified on entry, so it is not the geometry.
    pub sayune: bool,
    pub in_no_landing: bool,
    /// Fire tick of the pending dismount, 0 = none; a task firing with another
    /// tick is stale.
    pub no_landing_dismount_due: u64,
    /// By geometry: the mask's `PvP` bit also covers zones that send no arena
    /// messages.
    pub in_arena: bool,
    pub in_jail: bool,
    pub mother_tree: Option<usize>,
    pub swamp_event: i32,
    /// By geometry only; for the rule itself use
    /// `game_loop::space::zones::in_no_pvp`.
    pub in_no_pvp_zone: bool,
}

impl Default for ZoneFlags {
    fn default() -> Self {
        // `i32::MIN` keeps the distance filter from skipping the first
        // revalidate.
        Self {
            mask: 0,
            last_validate: (i32::MIN, i32::MIN, i32::MIN),
            last_compass: 0,
            in_active_siege: false,
            danger_area: false,
            tvt_hq_zone: 0,
            in_fishing_zone: false,
            fishing_poll_seq: 0,
            sayune_zone: None,
            sayune: false,
            in_no_landing: false,
            no_landing_dismount_due: 0,
            in_arena: false,
            in_jail: false,
            mother_tree: None,
            swamp_event: 0,
            in_no_pvp_zone: false,
        }
    }
}

impl ZoneFlags {
    #[must_use]
    pub fn contains(&self, kind: crate::zone_data::ZoneKind) -> bool {
        self.mask & kind.bit() != 0
    }
}

/// NPC zone tracking, only for `WaterZone`, whose enter and exit resend
/// `NpcInfo` (the swim flag).
#[derive(Component, Debug, Clone, Copy)]
pub struct NpcZoneCheck {
    pub last_validate: (i32, i32, i32),
    pub in_water: bool,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct WaterTask {
    pub next_damage_tick: u64,
}

/// Swept as a component because the scheduler has no cancel: each further fall
/// report just pushes `due_tick` out.
#[derive(Component, Debug, Clone, Copy)]
pub struct FallingDamage {
    pub due_tick: u64,
    /// Computed once, on the report that opened the fall; not recomputed as the
    /// fall goes on.
    pub damage: i32,
}

/// A second movie is refused while this is present.
#[derive(Component, Debug, Clone)]
pub struct InMovie {
    pub movie_id: i32,
    pub escapable: bool,
    /// Everyone the movie was started for together; each viewer holds the same
    /// list.
    pub viewers: Vec<i32>,
    /// The viewers who pressed Esc, kept the same on every viewer still
    /// watching; half of `viewers` ends it for all.
    pub votes: Vec<i32>,
}

#[derive(Component, Debug, Clone, Default)]
pub struct DebugDraw {
    pub doors: bool,
    pub geo: bool,
    pub movement: bool,
    pub shown_doors: Vec<i32>,
    pub door_anchor: (i32, i32, i32),
    pub geo_anchor: (i32, i32, i32),
    pub move_anchor: (i32, i32, i32),
    pub last_dest: Option<(i32, i32, i32)>,
    pub last_path: Option<Vec<(i32, i32, i32)>>,
}

#[derive(Component, Debug, Clone)]
pub struct SayuneRequest {
    pub map_id: i32,
    pub selecting: bool,
    pub possible: std::collections::VecDeque<crate::sayune_data::SayuneEntry>,
}
