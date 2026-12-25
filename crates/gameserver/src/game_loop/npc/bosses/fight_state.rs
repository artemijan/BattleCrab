//! What the scripted grand-boss fights keep between two events: the state
//! `World` holds for each (`World::trasken`, `World::necropolis`, …). The
//! fights themselves are scripts (`scripts::trasken`, `scripts::lindvior`,
//! `scripts::helios`, `scripts::ramona`, `scripts::kelbim`,
//! `scripts::anakim_and_lilith`, `scripts::beleth`); their state lives here so
//! that `World` does not name the scripts.

/// The fight going on in Trasken's cave (`scripts::trasken`).
#[derive(Debug, Clone, Default)]
pub struct TraskenFight {
    /// When it began: what one fight left to be done, the next does not do.
    pub(crate) began: u64,
    /// 0 the tentacles, 1 the Teredors, 2 the tail, 3 Trasken, 4 and 5 once he
    /// has fainted.
    pub(crate) stage: i32,
    pub(crate) ties: i32,
    pub(crate) teredors: i32,
    /// How long nobody has been there.
    pub(crate) empty: u64,
    /// The tick the time by the heart ends at.
    pub(crate) heart_ends: Option<u64>,
}

/// The fight going on at Lindvior's altar (`scripts::lindvior`).
#[derive(Debug, Clone, Default)]
pub struct LindviorFight {
    pub(crate) stage: i32,
    /// In the order of the script's `GENERATOR_PLACES`.
    pub(crate) generators: Vec<i32>,
    pub(crate) active: [bool; 4],
    pub(crate) charge: [i32; 4],
    /// Lindvior, in the form he has now.
    pub(crate) dragon: i32,
    /// How many of the script's `MARKS` are behind him.
    pub(crate) marks: usize,
    /// How long nobody has been there.
    pub(crate) empty: u64,
}

/// The fight at Helios's throne (`scripts::helios`).
#[derive(Debug, Clone, Default)]
pub struct HeliosFight {
    /// Which of the script's `FORMS` he has, or is about to take.
    pub(crate) form: usize,
    /// Helios himself, 0 between two forms.
    pub(crate) boss: i32,
    /// What this form has behind it.
    pub(crate) struck: bool,
    pub(crate) origins: bool,
    pub(crate) half: bool,
}

/// The fight in Queen Ramona's controller room, from when the Controller can
/// be broken (`scripts::ramona`).
#[derive(Debug, Clone, Default)]
pub struct RamonaFight {
    /// Which of the script's `FORMS` she has, or is about to take.
    pub(crate) form: usize,
    /// The Queen herself, 0 before and between her forms.
    pub(crate) queen: i32,
    /// How many generators have given way.
    pub(crate) generators: usize,
    /// How long nobody has struck her.
    pub(crate) idle: u64,
}

/// The fight in the Atelia Castle (`scripts::kelbim`).
#[derive(Debug, Clone, Default)]
pub struct KelbimFight {
    /// Kelbim himself, 0 before he comes.
    pub(crate) boss: i32,
    /// How many of the script's `MARKS` are behind him.
    pub(crate) marks: usize,
    /// How long nobody has struck him.
    pub(crate) idle: u64,
}

/// A raid on Anakim or on Lilith (`scripts::anakim_and_lilith`).
#[derive(Debug, Clone, Default)]
pub struct NecropolisRaid {
    /// Everyone it brought and who still stands: the guards, the ways and the
    /// boss.
    pub(crate) brought: Vec<i32>,
    pub(crate) remnants: Vec<i32>,
    /// The tick of the last blow.
    pub(crate) struck: u64,
    /// The tick it ends at, once the boss is there.
    pub(crate) ends: Option<u64>,
}

/// What lasts from one moment of Beleth's chamber to the next
/// (`scripts::beleth`).
#[derive(Debug, Clone, Default)]
pub struct BelethChamber {
    /// The step of the scene going on, 0 while there is none.
    pub(crate) scene: i32,
    /// How many right ones have fallen.
    pub(crate) killed: i32,
    /// The right one of those there now.
    pub(crate) right: i32,
    /// The tick of the last blow.
    pub(crate) struck: u64,
    /// Who may take the ring.
    pub(crate) heir: i32,
    /// Whom the scene holds, and whether they were invulnerable before.
    pub(crate) held: Vec<(i32, bool)>,
}
