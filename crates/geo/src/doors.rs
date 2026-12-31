//! Door collision — the port of `DoorData.checkIfDoorsBetween`, the check
//! Java runs at the head of `GeoEngine.canSeeTarget` / `getValidLocation` /
//! `canMoveToTarget` (doors don't carve the geodata; every geo query just
//! also tests the segment against nearby closed doors' collision polygons).
//!
//! The grid lives *inside* [`super::GeoEngine`] like Java, so the path
//! worker's `canMoveToTarget` postfilter sees doors for free. Geometry is
//! registered once at boot (`&mut` before the engine is `Arc`-wrapped);
//! the only mutable state — each door's open flag — is an `AtomicBool` the
//! game thread flips through the shared handle (`set_open`).

use commons::number::ToNumber;
use rustc_hash::FxHashMap;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// One door's collision state (Java `Door`'s geometry accessors + `_open`).
pub struct DoorShape {
    pub door_id: i32,
    node_x: [i32; 4],
    node_y: [i32; 4],
    z_min: i32,
    z_max: i32,
    /// `Door.checkCollision()` (`isCheckCollision`, default true): a door
    /// without it never blocks.
    check_collision: bool,
    open: AtomicBool,
    /// `Door.isDead()`: a gate broken during a siege stays closed (the client
    /// draws its rubble) but no longer blocks (`checkIfDoorsBetween` skips a
    /// dead door).
    dead: AtomicBool,
}

#[derive(Default)]
pub struct DoorGrid {
    doors: Vec<DoorShape>,
    by_id: FxHashMap<i32, u32>,
    /// Visibility-region cell (`model::region::REGION_SHIFT`) → door indexes. Doors
    /// register into their own cell *and* the 8 surrounding ones (Java
    /// `WorldRegion.addVisibleObject` pushes a door into every surrounding
    /// region's `_doors`), so a lookup at a segment's start cell finds every
    /// door near it.
    by_region: FxHashMap<(i32, i32), Vec<u32>>,
    /// Per live instance, its own doors (by index) and each copy's state:
    /// inside, these block and the world's do not (`instance.getDoors()`).
    instances: RwLock<FxHashMap<i32, FxHashMap<u32, CopyState>>>,
}

/// An instance's copy of a door: its own `_open` and `isDead()`.
#[derive(Default, Clone, Copy)]
struct CopyState {
    open: bool,
    dead: bool,
}

impl DoorGrid {
    pub fn is_empty(&self) -> bool {
        self.doors.is_empty()
    }

    /// Register a door's collision polygon (boot / tests; `&mut` — geometry
    /// is fixed once the engine is shared).
    pub fn register(
        &mut self,
        door_id: i32,
        node_x: [i32; 4],
        node_y: [i32; 4],
        z_min: i32,
        z_max: i32,
        open: bool,
    ) {
        let idx = self.doors.len().to_u32();
        self.doors.push(DoorShape {
            door_id,
            node_x,
            node_y,
            z_min,
            z_max,
            check_collision: true,
            open: AtomicBool::new(open),
            dead: AtomicBool::new(false),
        });
        self.by_id.insert(door_id, idx);
        let region = (
            (self.doors[idx as usize].node_x.iter().sum::<i32>() / 4)
                >> data::model::region::REGION_SHIFT,
            (self.doors[idx as usize].node_y.iter().sum::<i32>() / 4)
                >> data::model::region::REGION_SHIFT,
        );
        for dx in -1..=1 {
            for dy in -1..=1 {
                self.by_region
                    .entry((region.0 + dx, region.1 + dy))
                    .or_default()
                    .push(idx);
            }
        }
    }

    /// `isCheckCollision="false"`: the door never blocks sight or movement.
    pub fn ignore_collision(&mut self, door_id: i32) {
        if let Some(&idx) = self.by_id.get(&door_id) {
            self.doors[idx as usize].check_collision = false;
        }
    }

    /// Flip a door's open state (game thread, through the shared engine).
    pub fn set_open(&self, door_id: i32, open: bool) {
        if let Some(door) = self.shape(door_id) {
            door.open.store(open, Ordering::Relaxed);
        }
    }

    /// A world door is broken down or raised again (`doDie` / `doRevive`).
    pub fn set_dead(&self, door_id: i32, dead: bool) {
        if let Some(DoorShape { dead: flag, .. }) = self.shape(door_id) {
            flag.store(dead, Ordering::Relaxed);
        }
    }

    fn shape(&self, door_id: i32) -> Option<&DoorShape> {
        self.by_id
            .get(&door_id)
            .map(|&idx| &self.doors[idx as usize])
    }

    /// An instance's own copy of a door opens or closes, or comes to be.
    pub fn set_open_in(&self, instance: i32, door_id: i32, open: bool) {
        if let (Some(&idx), Ok(mut all)) = (self.by_id.get(&door_id), self.instances.write()) {
            all.entry(instance)
                .or_default()
                .entry(idx)
                .or_default()
                .open = open;
        }
    }

    /// An instance's own copy of a door is broken down (`doDie`): like a
    /// world door, a dead copy no longer blocks, even if it closes again.
    pub fn set_dead_in(&self, instance: i32, door_id: i32, dead: bool) {
        if let (Some(&idx), Ok(mut all)) = (self.by_id.get(&door_id), self.instances.write())
            && let Some(copy) = all.get_mut(&instance).and_then(|doors| doors.get_mut(&idx))
        {
            copy.dead = dead;
        }
    }

    /// The instance is gone, and its doors with it.
    pub fn forget_instance(&self, instance: i32) {
        if let Ok(mut all) = self.instances.write() {
            all.remove(&instance);
        }
    }

    pub fn is_open(&self, door_id: i32) -> bool {
        self.by_id
            .get(&door_id)
            .is_some_and(|&idx| self.doors[idx as usize].open.load(Ordering::Relaxed))
    }

    /// Port of `DoorData.checkIfDoorsBetween`: does the segment cross a
    /// *closed* door's collision polygon within its z band? With
    /// `double_face_check` (the LOS variant) a single face crossing is
    /// tolerated — you can see "into" a doorway but not through both faces.
    /// `instance` is whose doors count: 0 is the world's.
    pub fn check_doors_between(
        &self,
        instance: i32,
        (x, y, z): (i32, i32, i32),
        (tx, ty, tz): (i32, i32, i32),
        double_face_check: bool,
    ) -> bool {
        if self.doors.is_empty() {
            return false;
        }
        // `doorInst.isOpen() || !doorInst.checkCollision() || doorInst.getX(0)
        // == 0` → skipped.
        let crosses = |idx: u32| {
            let door = &self.doors[idx as usize];
            door.check_collision
                && door.node_x[0] != 0
                && door.crossed_by((x, y, z), (tx, ty, tz), double_face_check)
        };
        // `instance.getDoors()`, with the same `isDead() || isOpen()` skip.
        if instance != 0 {
            return self.instances.read().is_ok_and(|all| {
                all.get(&instance).is_some_and(|doors| {
                    doors
                        .iter()
                        .any(|(&idx, copy)| !copy.open && !copy.dead && crosses(idx))
                })
            });
        }
        let region = (
            x >> data::model::region::REGION_SHIFT,
            y >> data::model::region::REGION_SHIFT,
        );
        let Some(nearby) = self.by_region.get(&region) else {
            return false;
        };

        // `doorInst.isDead() || doorInst.isOpen()` → skipped.
        nearby.iter().any(|&idx| {
            let door = &self.doors[idx as usize];
            !door.open.load(Ordering::Relaxed) && !door.dead.load(Ordering::Relaxed) && crosses(idx)
        })
    }
}

impl DoorShape {
    /// Whether the segment crosses the door's polygon within its z band.
    fn crossed_by(
        &self,
        (x, y, z): (i32, i32, i32),
        (tx, ty, tz): (i32, i32, i32),
        double_face_check: bool,
    ) -> bool {
        let mut intersect_face = false;
        for i in 0..4usize {
            let j = (i + 1) % 4;
            // Segment-segment intersection via the two line-equation
            // multipliers (integer denominator like Java — 0 = parallel).
            // Java's products are `int` (wrapping) and its multipliers
            // `float`, so the edge cases round the same way here.
            let denominator = (ty - y)
                .wrapping_mul(self.node_x[i] - self.node_x[j])
                .wrapping_sub((tx - x).wrapping_mul(self.node_y[i] - self.node_y[j]));
            if denominator == 0 {
                continue;
            }
            let multiplier1 = (self.node_x[j] - self.node_x[i])
                .wrapping_mul(y - self.node_y[i])
                .wrapping_sub((self.node_y[j] - self.node_y[i]).wrapping_mul(x - self.node_x[i]))
                .to_f32()
                / denominator.to_f32();
            let multiplier2 = (tx - x)
                .wrapping_mul(y - self.node_y[i])
                .wrapping_sub((ty - y).wrapping_mul(x - self.node_x[i]))
                .to_f32()
                / denominator.to_f32();
            if (0.0..=1.0).contains(&multiplier1) && (0.0..=1.0).contains(&multiplier2) {
                // `Math.round(float)`: half up, `floor(v + 0.5)`.
                let intersect_z = (z.to_f32() + multiplier1 * (tz - z).to_f32() + 0.5)
                    .floor()
                    .to_i32();
                if intersect_z > self.z_min && intersect_z < self.z_max {
                    if !double_face_check || intersect_face {
                        return true;
                    }
                    intersect_face = true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid_with_door(open: bool) -> DoorGrid {
        let mut g = DoorGrid::default();
        // A door across the x axis: a thin wall segment from (100,-50) to
        // (100,50), z band [-100, 100].
        g.register(1, [98, 102, 102, 98], [-50, -50, 50, 50], -100, 100, open);
        g
    }

    #[test]
    fn closed_door_blocks_crossing_segment() {
        let g = grid_with_door(false);
        // Straight through the door plane (crosses both faces).
        assert!(g.check_doors_between(0, (0, 0, 0), (200, 0, 0), false));
        assert!(g.check_doors_between(0, (0, 0, 0), (200, 0, 0), true));
        // Segment ending before the door.
        assert!(!g.check_doors_between(0, (0, 0, 0), (90, 0, 0), false));
        // Segment passing beside the door.
        assert!(!g.check_doors_between(0, (0, 100, 0), (200, 100, 0), false));
        // Above the door's z band.
        assert!(!g.check_doors_between(0, (0, 0, 500), (200, 0, 500), false));
    }

    #[test]
    fn open_door_blocks_nothing_and_flag_flips() {
        let g = grid_with_door(true);
        assert!(!g.check_doors_between(0, (0, 0, 0), (200, 0, 0), false));
        assert!(g.is_open(1));
        g.set_open(1, false);
        assert!(!g.is_open(1));
        assert!(g.check_doors_between(0, (0, 0, 0), (200, 0, 0), false));
    }

    #[test]
    fn double_face_check_tolerates_single_face() {
        let g = grid_with_door(false);
        // A segment ending *inside* the door box crosses only one face:
        // the movement variant blocks, the LOS variant does not.
        assert!(g.check_doors_between(0, (0, 0, 0), (100, 0, 0), false));
        assert!(!g.check_doors_between(0, (0, 0, 0), (100, 0, 0), true));
    }

    /// The engine-level wiring: a closed door blocks `can_see_target` /
    /// `can_move_to_target` and pins `get_valid_location` to the origin,
    /// even with no geodata loaded (`NullRegion` everywhere); opening it
    /// restores all three.
    #[test]
    fn geo_engine_queries_respect_doors() {
        let mut engine = crate::GeoEngine::empty();
        engine
            .doors
            .register(7, [98, 102, 102, 98], [-50, -50, 50, 50], -100, 100, false);

        assert!(!engine.can_see_target(0, 0, 0, 200, 0, 0));
        assert!(!engine.can_move_to_target(0, 0, 0, 200, 0, 0));
        assert_eq!(engine.get_valid_location(0, 0, 0, 200, 0, 0), (0, 0, 0));

        engine.doors.set_open(7, true);
        assert!(engine.can_see_target(0, 0, 0, 200, 0, 0));
        assert!(engine.can_move_to_target(0, 0, 0, 200, 0, 0));
        assert_eq!(engine.get_valid_location(0, 0, 0, 200, 0, 0), (200, 0, 0));
    }

    /// `checkIfDoorsBetween` skips a door with `isCheckCollision="false"`
    /// even while it is closed.
    #[test]
    fn a_door_without_collision_never_blocks() {
        let mut g = grid_with_door(false);
        g.ignore_collision(1);
        assert!(!g.is_open(1));
        assert!(!g.check_doors_between(0, (0, 0, 0), (200, 0, 0), false));
    }
}
