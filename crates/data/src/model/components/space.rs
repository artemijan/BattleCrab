//! Where a creature is and how it is moving — position, the region cell it
//! is indexed in, pathing state, and the zone/instance flags read alongside
//! them.

use bevy_ecs::component::Component;

/// World position + facing (from Java `WorldObject`'s x/y/z +
/// `Creature._heading`). On both players and NPCs.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

impl Position {
    /// 2D center-to-center distance (the shape every range/reach check uses).
    #[must_use]
    pub fn distance_2d(&self, other: &Position) -> f64 {
        let dx = f64::from(other.x) - f64::from(self.x);
        let dy = f64::from(other.y) - f64::from(self.y);
        (dx.powi(2) + dy.powi(2)).sqrt()
    }

    /// [`Self::distance_2d`] with the height.
    #[must_use]
    pub fn distance_3d(&self, other: &Position) -> f64 {
        let square = |a: i32, b: i32| (f64::from(a) - f64::from(b)).powi(2);
        (square(self.x, other.x) + square(self.y, other.y) + square(self.z, other.z)).sqrt()
    }
}

/// The instance (logical world partition) an object is in — Java
/// `WorldObject.getInstanceId()`. The component is only present on objects that
/// have left the overworld; its absence means instance 0 (the shared world).
/// Two objects interact only when their instance ids match (G27).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstanceId(pub i32);

/// Per-instance door open state (G27 Frintezza slice 2). Instance door copies
/// carry their own open/closed flag instead of the global `geo.doors` atomic —
/// concurrent instances of the same template toggle independently. Absent on
/// the overworld boot doors (they follow the shared collision grid).
#[derive(Component, Debug, Clone, Copy)]
pub struct InstanceDoorOpen(pub bool);

/// The template spawn line an instance NPC came from (group and NPC index into
/// `InstanceTemplate.groups`), for its `respawnTime` respawn back into the
/// same instance.
#[derive(Component, Debug, Clone, Copy)]
pub struct InstanceSpawn {
    pub group_idx: usize,
    pub npc_idx: usize,
}

/// The world-region cell this object is registered in (Java
/// `WorldObject._worldRegion`). Kept in sync with `Position` by the
/// visibility/movement systems (Java `updateWorldRegion`/`switchRegion`) —
/// visibility deltas and broadcast scoping compare this, never raw
/// coordinates. Separate from `Position` because it changes on a different
/// cadence (cell crossings) and has different readers (visibility, not math).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionCell(pub crate::model::region::RegionKey);

/// Java `Creature._seenCreatures` — the fire-once set behind
/// `addCreatureSeeId`: creature object ids this watcher NPC has already
/// noticed. Attached lazily by the creature-see sweep; a respawn (fresh
/// entity) starts blank, like Java.
#[derive(Component, Debug, Default)]
pub struct SeenCreatures(pub rustc_hash::FxHashSet<i32>);

/// The script-listened zones (`addEnterZoneId` / `addExitZoneId`) a player is
/// listed in — their slice of Java's `ZoneType._characterList`, so the
/// enter/exit notifications fire on edges only.
#[derive(Component, Debug, Default)]
pub struct ScriptZones(pub Vec<i32>);

/// `npc.setInvisible(true)`: the NPC is in the world and acts, but is shown
/// to a GM alone.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct HiddenNpc;

/// The `TeleportZone`s (indices into `ZoneData::zones`) a player is listed
/// in: each sends them off once, on the way in.
#[derive(Component, Debug, Default)]
pub struct TeleportZones(pub Vec<usize>);

/// Collision cylinder (template `collision_radius`/`collision_height`) —
/// reach/range gates and packet fields.
#[derive(Component, Debug, Clone, Copy)]
pub struct Collision {
    pub radius: f64,
    pub height: f64,
}

/// An in-flight move — **present only while moving** (the stage-2 shape of
/// Java's nullable `Creature._move`). Presence is the movement tick's sweep
/// filter: the interpolation query visits only entities that carry this,
/// instead of scanning 34.9k static NPCs' `None`s every 100 ms. Insert =
/// `moveToLocation`, remove = arrival/stop/teleport/death.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Movement(pub crate::model::movement::MoveData);

impl Movement {
    /// Whether the move follows a geodata route with a point left after this
    /// one.
    #[must_use]
    pub fn has_next_point(&self) -> bool {
        let route = self.0.geo_path.as_ref();
        route.is_some_and(crate::model::movement::GeoPath::has_next)
    }
}

/// A move deferred on the path worker — **present only while waiting** for
/// the `PathEvent` reply. `seq` is the request's sequence number: a reply
/// with an older one is stale (superseded by a newer click) and is dropped.
/// Java has no equivalent state — `CellPathFinding.findPath` runs
/// synchronously inside `moveToLocation`.
#[derive(Component, Debug, Clone, Copy)]
pub struct PathWait {
    pub seq: u64,
}

/// Last position/heading the client reported via `ValidatePosition`
/// (Java `Player._clientX/_clientY/_clientZ/_clientHeading`).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ClientPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

/// How far a player's own position reports may still carry them — no Java
/// counterpart (Java takes any reported point). Kept by
/// `space::position::reported`; absent until the first report.
#[derive(Component, Debug, Clone, Copy)]
pub struct ReportBudget {
    /// The last report that was accepted, or where the server last put the
    /// player, whichever is newer.
    pub at: (i32, i32, i32),
    /// Distance the reports may still cover, refilled by the move speed.
    pub distance: f64,
    /// The move speed at the last report.
    pub speed: f64,
    /// When `distance` was last refilled.
    pub refilled_tick: u64,
    /// No correction goes out before this tick.
    pub quiet_until_tick: u64,
}

/// `AbstractAI.isFollowing()` — an attack-follow toward `target_object_id` is
/// registered (Java: the actor sits in `CreatureFollowTaskManager`'s
/// `ATTACK_FOLLOW_CREATURES` map, put there by `startFollow`, taken out by
/// `stopFollow`). Present only while the chase leg of an intent is running.
///
/// It carries the same payload Java's map value does — the follow range
/// recorded **at the moment the follow started**, already shrunk by 100 for a
/// target that was moving then. Java never refreshes it while the follow lives
/// (`maybeMoveToPawn` returns early before reaching `startFollow` again), so
/// neither does this.
///
/// The latch is what makes the 100-unit engage hysteresis in
/// `combat::maybe_move_to_pawn` possible: Java widens the range gate by 100
/// *only while following*.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Following {
    pub target_object_id: i32,
    pub offset: i32,
}

/// An NPC in `CreatureFollowTaskManager`'s normal-follow map
/// (`getAI().startFollow(target)` with no range). `seq` keys the 1 s
/// `scheduler::ScheduledTask` chain, so a
/// stopped or restarted follow leaves the old chain inert.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct NpcFollow {
    pub target_object_id: i32,
    pub seq: u64,
    /// Started through `setIntention(FOLLOW, target)` rather than a plain
    /// `startFollow`: only then does `broadcastMoveToLocation` announce the
    /// follower's moves as `MoveToPawn` (its ATTACK/FOLLOW intention test).
    pub follow_intention: bool,
}

/// The 2 s `notifyActionArrivedRevalidate` fired for a running follow: the
/// next think reads the engage gate although the walk has not ended.
#[derive(Component, Debug, Clone, Copy)]
pub struct FollowRevalidate;

/// The 2 s `notifyActionArrivedRevalidate` fired while a player walks a
/// geodata route: the next think may re-aim a plain `moveToPawn` chase (a
/// ground item, a door) that Java only thinks about on its events.
#[derive(Component, Debug, Clone, Copy)]
pub struct RouteRevalidate;

/// `AbstractAI._target` / `_clientMovingToPawnOffset` / `_moveToPawnTimeout` —
/// the throttle `moveToPawn` keeps so it neither re-paths nor re-broadcasts
/// `MoveToPawn` more than once a second toward the same pawn at the same
/// offset ("prevent possible extra calls to this function, also don't send
/// movetopawn packets too often"). `_clientMoving` is the `Movement` component
/// itself, so it is not duplicated here.
#[derive(Component, Debug, Clone, Copy)]
pub struct MoveToPawnState {
    pub target_object_id: i32,
    pub offset: i32,
    /// Tick at which a re-path at the *same* offset is allowed again.
    pub timeout_tick: u64,
}

/// Java `Player._currentSkillWorldPosition` — the ground point stored by
/// `RequestExMagicSkillUseGround` (ex 0x41) that a `targetType GROUND` cast
/// aims at. **Never cleared, only overwritten** by the next ground cast
/// (Java's field has exactly one setter call site); the channeling tick
/// re-reads it, which is safe for the same reason.
#[derive(Component, Debug, Clone, Copy)]
pub struct GroundSkillTarget {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// Zone membership (Java `Creature._zones` narrowed to the loaded
/// `ZoneKind`s) + the revalidation bookkeeping `Creature`/`Player` keep
/// alongside it. Player-only for now: the peace gate only ever checks
/// playables, and NPC water/no-restart behavior has no consumer yet.
#[derive(Component, Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent zone memberships; a creature can be in several at once"
)]
pub struct ZoneFlags {
    /// OR of `ZoneKind::bit()`s the player currently stands in.
    pub mask: u8,
    /// `Creature._lastZoneValidateLocation` — revalidation is skipped while
    /// within 100 units of the last validated spot (movement calls it every
    /// tick).
    pub last_validate: (i32, i32, i32),
    /// `Player._lastCompassZone` (`ExSetCompassZoneCode` value last sent).
    /// Starts at 0 like Java's field default — 0 is not a valid zone code
    /// (they run 0x08–0x0F), so the first revalidate always pushes the real
    /// code. The client needs that initial push: without a valid code it
    /// treats the zone as unknown and refuses to open the world map.
    pub last_compass: i32,
    /// Whether the player currently stands in an *active* siege zone (its
    /// castle's siege in progress). Tracked so `revalidateZone` can fire
    /// `SiegeZone.onEnter`/`onExit` (combat-zone messages + the leave-flag) on
    /// the transition — a `SiegeZone` is only a combat zone while active, which
    /// the plain zone mask (membership only) can't express.
    pub in_active_siege: bool,
    /// Java `isInsideZone(ZoneId.DANGER_AREA)` — inside an effect zone that
    /// shows the danger icon; `EtcStatusUpdate`'s 0x02 bit.
    pub danger_area: bool,
    /// Java `isInsideZone(ZoneId.FISHING)`, edge-triggering
    /// `FishingZone.onEnter`/`onExit`. `FishingZone` has no membership bit, so
    /// this can't ride the plain mask.
    pub in_fishing_zone: bool,
    /// The live `FishingZone` availability poll (`ExAutoFishAvailable` every
    /// 1.5 s while inside), 0 for none; a stale `FishingZonePoll` task whose
    /// seq differs no-ops.
    pub fishing_poll_seq: u64,
    /// Which `TvT` headquarters peace zone the player was last inside — `1` blue
    /// (`colosseum_peace1`), `2` red (`colosseum_peace2`), `0` neither. The
    /// event's `onEnterZone`/`onExitZone` hooks are edge-triggered off this;
    /// the zone mask is per *kind*, so a named-zone transition needs its own
    /// field.
    pub tvt_hq_zone: u8,
    /// The Sayune zone (index into `ZoneData::zones`) the player is listed in
    /// — Java's `SayuneZone._characterList` membership, edge-triggering its
    /// `onEnter`/`onExit`.
    pub sayune_zone: Option<usize>,
    /// Java `isInsideZone(ZoneId.SAYUNE)`. Set by `SayuneZone.onEnter` only
    /// for a player who qualified on entry, so it is not the geometry.
    pub sayune: bool,
    /// Java `isInsideZone(ZoneId.NO_LANDING)`, edge-triggering
    /// `NoLandingZone.onEnter`/`onExit` (no membership bit is left).
    pub in_no_landing: bool,
    /// The fire tick of the pending `DismountTask` (`Player._dismountTask`),
    /// 0 for none; a `NoLandingDismount` firing with another tick is stale.
    pub no_landing_dismount_due: u64,
    /// Inside an `ArenaZone` by geometry, edge-triggering its combat-zone
    /// messages (the mask's `PvP` bit also carries the stadium, the arenas of
    /// the events and the `PvP` instances, which send none).
    pub in_arena: bool,
    /// Inside a `JailZone`, edge-triggering its `JAIL_IS_PVP` messages.
    pub in_jail: bool,
    /// The `MotherTreeZone` (index into `ZoneData::zones`) the player is listed
    /// in, edge-triggering its enter/leave messages.
    pub mother_tree: Option<usize>,
    /// The `eventId` of the `SwampZone` the player was last inside (0 for
    /// none), edge-triggering its `OnEventTrigger` on and off.
    pub swamp_event: i32,
    /// Inside a `NoPvPZone` by geometry (its `_characterList`), edge-triggering
    /// its `onEnter`/`onExit` `broadcastInfo`. `ZoneId.NO_PVP` itself is
    /// `game_loop::space::zones::in_no_pvp`.
    pub in_no_pvp_zone: bool,
}

impl Default for ZoneFlags {
    fn default() -> Self {
        // A fresh player has no validated location yet — `i32::MIN` keeps the
        // first revalidate from being skipped by the distance filter.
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

/// Java `Player._taskWater` — the drowning clock, present exactly while
/// An NPC's side of `Creature.revalidateZone`, kept for the one zone whose
/// enter/exit reaches an NPC: `WaterZone` resends its `NpcInfo` (the swim
/// flag). `last_validate` is `_lastZoneValidateLocation`.
#[derive(Component, Debug, Clone, Copy)]
pub struct NpcZoneCheck {
    pub last_validate: (i32, i32, i32),
    pub in_water: bool,
}

/// `Player.isInWater()` is true. Java holds a `ScheduledFuture` whose initial
/// delay is the breath gauge and whose period is 1 s; the port keeps the tick
/// the next damage beat is due on and lets
/// `game_loop::space::water` sweep it, so "cancel the
/// task" is just removing the component.
#[derive(Component, Debug, Clone, Copy)]
pub struct WaterTask {
    /// `world.tick` the next 1 s drowning beat lands on. Seeded to
    /// `now + breath`, so nothing happens at all until the gauge runs out.
    pub next_damage_tick: u64,
}

/// Java `Player._fallingDamage` + `_fallingDamageTask` — the pending fall.
///
/// Java computes the damage on the *first* report of a fall and hangs a 1.5 s
/// `ScheduledFuture` off the player, cancelling and re-scheduling it on every
/// further report so the clock only starts once the player stops falling. The
/// port keeps the same shape as a component swept by
/// `game_loop::space::falling`: "cancel and reschedule"
/// is writing [`Self::due_tick`], and the task firing removes the component.
///
/// Same trick as [`WaterTask`], and for the same reason: the scheduler has no
/// cancel, and a component that is *overwritten* cannot leave a stale future
/// behind the way a re-armed heap entry could.
#[derive(Component, Debug, Clone, Copy)]
pub struct FallingDamage {
    /// `world.tick` the 1.5 s damage task lands on. Pushed further out by
    /// every subsequent falling report.
    pub due_tick: u64,
    /// `Player._fallingDamage` — computed once, on the report that opened the
    /// fall (`if (_fallingDamage == 0)`), and deliberately *not* recomputed as
    /// the fall continues.
    pub damage: i32,
}

/// Java `Player._movieHolder` — a client cinematic is playing for this
/// player, started by the GM's `//playmovie` or a script's `playMovie`.
/// Present from `ExStartScenePlayer`
/// until the client's own `EndScenePlayer` notice, or until a
/// `RequestExEscapeScene` vote when the movie is escapable; a second
/// `playMovie` while one is running is refused, as in Java.
#[derive(Component, Debug, Clone)]
pub struct InMovie {
    /// The `Movie` enum's client id — echoed back by `EndScenePlayer` and
    /// written into `ExStopScenePlayer`.
    pub movie_id: i32,
    /// `Movie.isEscapable()` — whether Esc (`RequestExEscapeScene`) may end it.
    pub escapable: bool,
    /// `MovieHolder._players`: everyone the movie was started for together
    /// (just this player for a solo `playMovie`). Every viewer holds the same
    /// list; it is what identifies the shared holder.
    pub viewers: Vec<i32>,
    /// `MovieHolder._votedPlayers`: the viewers who pressed Esc. Kept in step
    /// on every viewer still watching; half of `viewers` ends it for all.
    pub votes: Vec<i32>,
}

/// `AdminDebug`'s per-GM visualizer state (`//debug doors|geodata|movement`):
/// which draw loops are on, the anchor the last frame was drawn from (redraw
/// after moving > 15 units, like Java's `PLAYER_*_LOCATIONS`), the door ids
/// currently drawn (`PLAYER_SHOWN_DOORS`), and the last movement line state.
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

/// Java `SayuneRequest` — a Sayune flight in progress, present from the jump
/// button until the path runs out.
#[derive(Component, Debug, Clone)]
pub struct SayuneRequest {
    pub map_id: i32,
    /// `_isSelecting` — the player stands on a junction choosing a branch.
    pub selecting: bool,
    /// `_possibleEntries`.
    pub possible: std::collections::VecDeque<crate::sayune_data::SayuneEntry>,
}
