//! State the scripted grand-boss fights keep between events; it lives here so
//! that `World` does not name the scripts.

#[derive(Debug, Clone, Default)]
pub struct TraskenFight {
    /// Scheduled leftovers are matched against this tick, so one fight does not
    /// run what the previous one left pending.
    pub(crate) began: u64,
    /// 0 the tentacles, 1 the Teredors, 2 the tail, 3 Trasken, 4 and 5 once he
    /// has fainted.
    pub(crate) stage: i32,
    pub(crate) ties: i32,
    pub(crate) teredors: i32,
    pub(crate) empty: u64,
    pub(crate) heart_ends: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct LindviorFight {
    pub(crate) stage: i32,
    pub(crate) generators: Vec<i32>,
    pub(crate) active: [bool; 4],
    pub(crate) charge: [i32; 4],
    pub(crate) dragon: i32,
    pub(crate) marks: usize,
    pub(crate) empty: u64,
}

#[derive(Debug, Clone, Default)]
pub struct HeliosFight {
    pub(crate) form: usize,
    /// Helios himself, 0 between two forms.
    pub(crate) boss: i32,
    pub(crate) struck: bool,
    pub(crate) origins: bool,
    pub(crate) half: bool,
}

#[derive(Debug, Clone, Default)]
pub struct RamonaFight {
    pub(crate) form: usize,
    /// The Queen herself, 0 before and between her forms.
    pub(crate) queen: i32,
    pub(crate) generators: usize,
    pub(crate) idle: u64,
}

#[derive(Debug, Clone, Default)]
pub struct KelbimFight {
    /// Kelbim himself, 0 before he comes.
    pub(crate) boss: i32,
    pub(crate) marks: usize,
    pub(crate) idle: u64,
}

#[derive(Debug, Clone, Default)]
pub struct NecropolisRaid {
    pub(crate) brought: Vec<i32>,
    pub(crate) remnants: Vec<i32>,
    pub(crate) struck: u64,
    pub(crate) ends: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct BelethChamber {
    /// The step of the scene going on, 0 while there is none.
    pub(crate) scene: i32,
    pub(crate) killed: i32,
    pub(crate) right: i32,
    pub(crate) struck: u64,
    pub(crate) heir: i32,
    /// Whom the scene holds, and whether they were invulnerable before.
    pub(crate) held: Vec<(i32, bool)>,
}
