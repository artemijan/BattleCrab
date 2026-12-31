use bevy_ecs::component::Component;
use rustc_hash::FxHashMap;

/// The player who summoned a totem. `acting_player` follows it, so the totem's
/// pulses count as the owner's actions.
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonerRef(pub i32);

#[derive(Component, Debug, Clone, Copy)]
pub struct SummonPickup {
    pub item_object_id: i32,
}

/// Whether the summon goes back to trailing its owner once idle;
/// [`ServitorOf::following`] is whether it trails now. Absent = it does.
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonHold;

/// The follow state saved when immobilized, restored afterwards; absent =
/// `true`.
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonPreviousFollow(pub bool);

/// The avoid task consumes it only while idle or following, so a blow taken
/// during an attack waits.
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonAvoidPending;

/// Only the display id reaches the client: no change of model, collision,
/// flight or skills.
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonTransform {
    pub transform_id: i32,
    pub display_id: i32,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct SummonCastOrder {
    pub skill_id: i32,
    pub skill_level: i32,
    pub target_object_id: i32,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct ServitorOf {
    pub owner_object_id: i32,
    pub reference_skill: i32,
    /// `u64::MAX` for a `lifeTime` of 0 or less.
    pub expires_at_tick: u64,
    pub life_time_secs: i32,
    pub following: bool,
    /// Set: the summon turns on its attacker; clear (the default): it
    /// sidesteps.
    pub defending: bool,
    /// 0 = no upkeep.
    pub consume_item_id: i32,
    pub consume_item_count: i64,
    pub next_consume_tick: u64,
    /// What a `SummonMulti` servitor counts against the owner's summon points;
    /// 0 for any other summon.
    pub summon_points: i32,
}

/// A pet also carries [`ServitorOf`] for the owner link, follow state and AI.
#[derive(Component, Debug, Clone, Copy)]
pub struct PetOf {
    pub collar_object_id: i32,
    pub fed: i32,
    pub max_fed: i32,
    pub level: i32,
    pub exp: i64,
    pub sp: i64,
    /// The total before the death penalty, 0 if not dead since the last revive.
    /// Deliberately not persisted.
    pub exp_before_death: i64,
}

/// Present once `//add_level` moves them. A servitor shows its template's
/// level, so only the exp is sent.
#[derive(Component, Debug, Clone, Copy)]
pub struct ServitorStat {
    pub level: i32,
    pub exp: i64,
}

/// A cubic uses its owner's level for accuracy and resist checks.
#[derive(Component, Debug, Clone, Copy)]
pub struct CubicOf {
    pub owner_object_id: i32,
}

/// The ids may be stale: read them through `servitors_of`/`pet_of`. `servitors`
/// is in summon order, so "the first" is the oldest.
#[derive(Component, Debug, Clone, Default)]
pub struct SummonRef {
    pub servitors: Vec<i32>,
    pub pet: Option<i32>,
}

/// Keyed by the collar's object id. A live pet's state is on [`PetOf`] and is
/// flushed back here on unsummon and at save.
#[derive(Component, Debug, Clone, Default)]
pub struct PlayerPets(pub FxHashMap<i32, crate::model::rows::PetRow>);

#[derive(Component, Debug, Clone, Default)]
pub struct PlayerSummons(pub Vec<crate::model::rows::SummonRow>);

/// Servitors are keyed `(class index, reference skill)`, pets by the collar's
/// object id. Keep empty entries: such a summon comes back with no buffs.
#[derive(Component, Debug, Clone, Default)]
pub struct StoredSummonEffects(pub crate::model::rows::SummonEffectRows);

/// Gone children are pruned when the count is read; a corpse still counts.
#[derive(Component, Debug, Clone, Default)]
pub struct SummonedNpcs(pub Vec<i32>);

#[derive(Component, Debug, Clone, Copy)]
pub struct Doppelganger {
    pub owner: i32,
    /// `None` once the attack task has stopped.
    pub target: Option<i32>,
    pub expires_tick: u64,
    /// `None` while following.
    pub hunting: Option<i32>,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct Decoy {
    pub owner: i32,
    pub expires_tick: u64,
    /// `None` for a template with no decoy skill.
    pub next_skill_tick: Option<u64>,
    pub skill_casts: u32,
    pub next_hate_tick: Option<u64>,
}

/// Hidden from all but its owner, the owner's party and whoever detected it,
/// until it goes off.
#[derive(Component, Debug, Clone, Default)]
pub struct Trap {
    pub owner: Option<i32>,
    pub skill: Option<(i32, i32)>,
    pub has_life_time: bool,
    pub life_time_ms: i32,
    pub remaining_ms: i32,
    pub triggered: bool,
    pub detected_by: Vec<i32>,
    pub in_arena: bool,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct TamedBeastOf {
    pub owner: i32,
    pub food_item: i32,
}

/// These mobs also spawn in the open world, so the kill chain advances only for
/// tagged ones.
#[derive(Component, Debug, Clone, Copy)]
pub struct SailrenWaveMob;
