//! The saved-state rows a live character carries as they came from the
//! DB: summons, pets, buffs, cooldowns and the Olympiad board snapshot. The
//! DB thread fills them and the save path writes them back.

/// One `character_summons` row — a servitor that was out when its owner logged
/// off, so the next login brings it back.
///
/// Unlike a pet, a servitor has no collar and no identity of its own: it is
/// recreated by **re-casting the skill that summoned it** (Java's restore is
/// literally `skill.applyEffects(player, player)`), then having its saved
/// vitals and remaining lifetime stamped back on.
#[derive(Debug, Clone)]
pub struct SummonRow {
    /// `summonSkillId` — the skill to re-cast. The player's *current* level of
    /// it is used, as Java does, so a servitor restored after a level-up comes
    /// back at the stronger tier.
    pub summon_skill_id: i32,
    pub cur_hp: i32,
    pub cur_mp: i32,
    /// `time` — seconds of lifetime left, so a servitor does not get a fresh
    /// full duration for free by relogging.
    pub remaining_secs: i32,
}

/// The buffs a character's summons were put away with (Java
/// `SummonEffectTable`), as `character_summon_skills_save` and
/// `character_pet_skills_save` hold them. Reuses [`SkillBuffRow`]: the same
/// relative remaining time as the player's own buffs, frozen while offline.
#[derive(Debug, Clone, Default)]
pub struct SummonEffectRows {
    /// Servitors, keyed `(ownerClassIndex, summonSkillId)`.
    pub servitors: rustc_hash::FxHashMap<(i32, i32), Vec<SkillBuffRow>>,
    /// Pets, keyed by the collar's object id (`petObjItemId`).
    pub pets: rustc_hash::FxHashMap<i32, Vec<SkillBuffRow>>,
}

/// One `pets` row — a pet's saved state, keyed by the **object id of its
/// collar** (`item_obj_id`), which is what makes two collars of the same kind
/// two different pets.
///
#[derive(Debug, Clone)]
pub struct PetRow {
    pub collar_object_id: i32,
    /// `pets.name`: `None` (NULL) until the owner names the pet.
    pub name: Option<String>,
    pub level: i32,
    pub cur_hp: f64,
    pub cur_mp: f64,
    pub exp: i64,
    pub sp: i64,
    pub fed: i32,
    /// Java's `restore` column — "True restores pet on login". Set when the
    /// pet was **out** at logout, so the next login brings it back
    /// (`CharSummonTable.INIT_PET` reads exactly `restore = 'true'`).
    pub restore: bool,
}

/// One `character_skills_save` reuse row (Java `Player.storeEffect`'s
/// `restore_type = 1` half). `systime_ms` is the **absolute** wall-clock end
/// time (Java `TimeStamp.getStamp()`), so cooldowns decay by real elapsed time
/// across a relog/restart; the game side converts it to/from a game tick.
#[derive(Debug, Clone, Copy)]
pub struct SkillReuseRow {
    /// The reuse-map key (Java `getReuseHashCode()`): the reuse group id, or the
    /// skill id when the skill has no group. Stored in the `skill_id` column —
    /// Java-schema-compatible for the (common) ungrouped case, and the value the
    /// `Reuses` map is re-keyed by on restore.
    pub reuse_key: i32,
    pub skill_level: i32,
    /// Full reuse duration ms (`reuse_delay` column / `SkillReuse::total_ms`).
    pub reuse_delay: i32,
    /// Absolute wall-clock instant the cooldown ends (`systime` column, ms).
    pub systime_ms: i64,
}

/// One `character_item_reuse_save` row (Java `Player.storeItemReuseDelay`):
/// `systime_ms` is the absolute end, like [`SkillReuseRow`]'s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemReuseRow {
    pub item_id: i32,
    pub item_object_id: i32,
    /// Full reuse in ms.
    pub reuse_delay: i32,
    pub systime_ms: i64,
}

/// One `character_skills_save` **buff** row (Java `Player.storeEffect`'s
/// `restore_type = 0` half). Unlike a reuse row this stores a *relative*
/// `remaining_time` (seconds left at logout), never an absolute instant:
/// Java's `restoreEffects` feeds it straight back into
/// `skill.applyEffects(this, this, false, remainingTime)`, so a buff's
/// countdown is **frozen while the character is offline**. Buffs deliberately
/// do not decay across the offline gap the way cooldowns (which carry an
/// absolute `systime`) do.
#[derive(Debug, Clone, Copy)]
pub struct SkillBuffRow {
    pub skill_id: i32,
    pub skill_level: i32,
    /// Seconds of buff time left (`remaining_time` column, Java
    /// `BuffInfo.getTime()`).
    pub remaining_time_secs: i32,
    /// Seconds a cancel still keeps the buff off (`suppressed_time` column,
    /// not Java's); 0 for a buff that works. Frozen offline like the other.
    pub suppressed_secs: i32,
}

/// One `olympiad_nobles_eom` row — the end-of-cycle snapshot the Grand Olympiad
/// Manager's class leaderboard reads (`OlympiadShowMonthlyWinners = True` here, so
/// the board shows the *last completed* cycle rather than the live one). `name`
/// comes from the `characters` join Java's query does.
#[derive(Debug, Clone)]
pub struct OlympiadEomRow {
    pub class_id: i32,
    pub name: String,
    pub points: i32,
    pub comp_done: i32,
    pub comp_won: i32,
}
