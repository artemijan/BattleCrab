/// A servitor has no identity of its own: it is restored by re-casting its
/// summon skill, then stamping back the saved vitals and lifetime.
#[derive(Debug, Clone)]
pub struct SummonRow {
    /// Re-cast at the player's current level of the skill.
    pub summon_skill_id: i32,
    pub cur_hp: i32,
    pub cur_mp: i32,
    /// Seconds of lifetime left, so relogging gives no fresh duration.
    pub remaining_secs: i32,
}

#[derive(Debug, Clone, Default)]
pub struct SummonEffectRows {
    pub servitors: rustc_hash::FxHashMap<(i32, i32), Vec<SkillBuffRow>>,
    pub pets: rustc_hash::FxHashMap<i32, Vec<SkillBuffRow>>,
}

/// Keyed by the collar's object id, so two collars of one kind are two
/// different pets.
#[derive(Debug, Clone)]
pub struct PetRow {
    pub collar_object_id: i32,
    pub name: Option<String>,
    pub level: i32,
    pub cur_hp: f64,
    pub cur_mp: f64,
    pub exp: i64,
    pub sp: i64,
    pub fed: i32,
    pub restore: bool,
}

/// `systime_ms` is the absolute wall-clock end, so a cooldown runs down while
/// offline.
#[derive(Debug, Clone, Copy)]
pub struct SkillReuseRow {
    /// Reuse group id, or the skill id when the skill has no group; stored in
    /// the `skill_id` column.
    pub reuse_key: i32,
    pub skill_level: i32,
    pub reuse_delay: i32,
    pub systime_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemReuseRow {
    pub item_id: i32,
    pub item_object_id: i32,
    pub reuse_delay: i32,
    pub systime_ms: i64,
}

/// Stores time left, not an end instant: a buff is frozen while the character
/// is offline.
#[derive(Debug, Clone, Copy)]
pub struct SkillBuffRow {
    pub skill_id: i32,
    pub skill_level: i32,
    pub remaining_time_secs: i32,
    /// Seconds a cancel still keeps the buff off, 0 for a working buff; frozen
    /// offline too.
    pub suppressed_secs: i32,
}

#[derive(Debug, Clone)]
pub struct OlympiadEomRow {
    pub class_id: i32,
    pub name: String,
    pub points: i32,
    pub comp_done: i32,
    pub comp_won: i32,
}
