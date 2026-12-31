//! Servitors, pets, cubics and the boss-side spawned adds — both the link
//! from owner to summon and the summon's own state.

use bevy_ecs::component::Component;
use rustc_hash::FxHashMap;

/// Java `Npc.setSummoner` + `EffectPoint.getActingPlayer()` — the player who
/// summoned this NPC (a symbol totem). Distinct from [`ServitorOf`]: a totem
/// has an owner but none of the servitor bookkeeping (no follow AI, no
/// `PetInfo`, no upkeep). `acting_player` hops through it, so the friend/foe
/// filter and `PvP` rules treat the seal's pulses as the owner's actions —
/// which is why a seal never debuffs its own owner or their party/clan.
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonerRef(pub i32);

/// A pet ordered to fetch a ground item (`RequestPetGetItem` →
/// `AI_INTENTION_PICK_UP`). Java hangs the target on the AI's intention; the
/// port's NPC intention enum has no pick-up arm, so the order rides as its own
/// component and the summon think checks it before the follow.
///
/// Dropped on arrival, on the item vanishing, and on any other order — which
/// is what `changeIntention` does there.
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonPickup {
    pub item_object_id: i32,
}

/// Java `SummonAI._startFollow == false` — the summon was told to hold its
/// ground (the Hold toggle, a Move order, or a refused attack that left it
/// trailing the target). Java keeps this apart from the current intention:
/// [`ServitorOf::following`] says whether the summon trails its owner *right
/// now*, this says whether it goes back to trailing once it has nothing else
/// to do. Absent = `_startFollow` true, the default of a fresh summon.
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonHold;

/// Java `Intention.CAST` on a `SummonAI` — an owner-ordered skill the summon
/// has not cast yet because its target is out of range. `SummonAI.thinkCast`
/// walks it in (`maybeMoveToPawn(target, getMagicalAttackRange(skill))`) and
/// casts on arrival. Dropped on the cast, on the target vanishing, and on any
/// other order.
/// Java `Summon._previousFollowStatus`: the follow state `setImmobilized(true)`
/// saw, restored by `setImmobilized(false)`. Absent = Java's initial `true`.
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonPreviousFollow(pub bool);

/// Java `SummonAI._startAvoid`: a blow set it, and the summon's 100 ms avoid
/// task consumes it on its next run (only while that task runs, in the
/// ACTIVE/FOLLOW intentions, so a flag set during an attack waits for the
/// follow to resume).
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonAvoidPending;

/// Java `Creature._transform` on a summon — a `Transformation`/`ChangeBody`
/// effect landed on it. A summon is neither a player nor an `Npc`, so
/// `Transform.getTemplate` gives it no template: no model, collision, flight
/// or skills change, and only `getTransformationDisplayId()` reaches the
/// client, as `SummonInfo`'s `TRANSFORMATION` block. Present ⇔ transformed.
#[derive(Component, Debug, Clone, Copy)]
pub struct SummonTransform {
    pub transform_id: i32,
    /// `getTransformationDisplayId()`: 0 for a non-visual transform.
    pub display_id: i32,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct SummonCastOrder {
    pub skill_id: i32,
    pub skill_level: i32,
    pub target_object_id: i32,
}

/// A summoned servitor's link to its owner — Java `Summon._owner` plus the
/// `Servitor` bookkeeping the `Summon` effect sets up.
///
/// Lives on the servitor NPC entity. The owner side is [`SummonRef`]
/// (`Player.getServitors()` / `getPet()`).
#[derive(Component, Debug, Clone, Copy)]
pub struct ServitorOf {
    pub owner_object_id: i32,
    /// Java `Servitor.setReferenceSkill` — the skill that summoned it, used to
    /// re-summon on login and to identify the servitor's own skill set.
    pub reference_skill: i32,
    /// Absolute tick the servitor expires at (Java's `lifeTime`, in seconds in
    /// the XML). `u64::MAX` for the `lifeTime <= 0` case, which Java maps to
    /// `Integer.MAX_VALUE` with the comment "Classic hack. Resummon upon
    /// entering game."
    pub expires_at_tick: u64,
    /// `lifeTime` as declared, for the `PetInfo` fed/max-fed pair (Java sends
    /// `getLifeTimeRemaining()` / `getLifeTime()` there for a servitor).
    pub life_time_secs: i32,
    /// Java `SummonAI._startFollow` / `Summon.getFollowStatus()` — whether the
    /// servitor trails its owner when it has nothing else to do. Toggled by the
    /// "hold" action; cleared when it is ordered to attack.
    pub following: bool,
    /// Java `SummonAI._isDefending` — the `ServitorMode` toggle (action
    /// 1103/1104). When set, being attacked makes the summon turn on its
    /// attacker; when clear, Java's `avoidAttack` has it sidestep instead.
    /// Defaults to **false**, matching `SummonAI`'s field initialiser: a fresh
    /// summon is in passive mode until the owner says otherwise.
    pub defending: bool,
    /// Java `Servitor._itemConsume` — the upkeep item the owner pays
    /// periodically (a gemstone on the golems). `0` = no upkeep.
    pub consume_item_id: i32,
    pub consume_item_count: i64,
    /// Absolute tick the next upkeep payment falls due; `u64::MAX` when there
    /// is no upkeep item.
    pub next_consume_tick: u64,
    /// Java `Summon._summonPoints` — what a `SummonMulti` servitor counts
    /// against its owner's `MAX_SUMMON_POINTS`; 0 for every other summon.
    pub summon_points: i32,
}

/// The pet-specific half of an owned summon. The **owner link, follow state and
/// AI all come from [`ServitorOf`]**, which a pet also carries — "owned summon"
/// is the same relationship whether it came from a skill or a collar, so pets
/// inherit follow/attack/leash for free. This holds only what a servitor has no
/// equivalent of.
#[derive(Component, Debug, Clone, Copy)]
pub struct PetOf {
    /// The **object id** of the collar that summoned it — a pet's identity in
    /// Java's `pets` table (`item_obj_id`), and why two collars of the same
    /// kind are two different pets.
    pub collar_object_id: i32,
    /// Java `Pet.getCurrentFed()` — the food bar.
    pub fed: i32,
    pub max_fed: i32,
    /// Java `PetStat.getLevel()`. A pet levels independently of its owner, so
    /// this is saved rather than derived — the point of the `pets` row.
    pub level: i32,
    /// Java `PetStat.getExp()` / `getSp()`.
    pub exp: i64,
    pub sp: i64,
    /// Java `Pet._expBeforeDeath` — the exp total *before* the death penalty,
    /// so a resurrection can hand back a percentage of what was lost. Zero
    /// when the pet has not died since it was last revived.
    ///
    /// Deliberately **not** persisted: Java holds it on the live instance
    /// only, so a pet that dies and logs out forfeits the restorable exp.
    pub exp_before_death: i64,
}

/// Java `SummonStat`'s own level and exp for a **servitor**, once an admin
/// `//add_level` has moved them. A servitor's `getLevel()` is its template's
/// (`Servitor.getLevel` overrides the stat), so this level shows nowhere; the
/// exp is the one `PetSummonInfo` / `PetStatusUpdate` send. Without the
/// component the stat is as the summon effect leaves it: level 1, exp
/// `getExpForLevel(template level)` (`maxPetLevel - 1` at the top).
#[derive(Component, Debug, Clone, Copy)]
pub struct ServitorStat {
    pub level: i32,
    pub exp: i64,
}

/// Marks a cubic's stats-only caster entity and links it back to its owner.
///
/// Java's `Cubic.getLevel()` is `return _owner.getLevel()` — a cubic borrows
/// its owner's **level** for accuracy and resist checks while using its own
/// template `power` for attack. Without this link the caster resolved to level
/// 1 and every cast was resisted, so the cubic did no damage at all.
#[derive(Component, Debug, Clone, Copy)]
pub struct CubicOf {
    pub owner_object_id: i32,
}

/// The owner's side of the summon link — Java's `Player._pet` / `_servitors`
/// fields.
///
/// The port originally derived this by sweeping the store for a matching
/// [`ServitorOf`], which needed `&mut World` (the ECS builds its `QueryState`
/// mutably) and so could not be read from the packet builders, which take
/// `&World`. Holding the reverse link is both faster and closer to Java, where
/// `getPet()` is a field read, not a world scan.
///
/// The ids are **validated on read** (`servitors_of`/`pet_of` check the
/// entity still exists), so a despawn path that forgets to clear this yields
/// nothing rather than a dangling reference.
///
/// `servitors` is Java's `_servitors` map in summon order. Java iterates a
/// `ConcurrentHashMap` keyed by object id, whose order is the hash table's;
/// summon order is the port's stand-in wherever Java takes "the first".
#[derive(Component, Debug, Clone, Default)]
pub struct SummonRef {
    pub servitors: Vec<i32>,
    pub pet: Option<i32>,
}

/// Every saved pet row belonging to a character, keyed by the **collar's object
/// id** — Java's `pets` primary key (`item_obj_id`).
///
/// Loaded with the character and written back with it, the memory-first model
/// again: Java re-reads the row inside `Pet.restore` on every summon, but this
/// port has the character's whole pet set in hand from login, so summoning is a
/// map lookup with no DB round-trip in the cast path.
///
/// A row here is the pet's state *as last stored*; a live pet's state lives on
/// [`PetOf`] and is flushed back into this map on unsummon and at save time.
#[derive(Component, Debug, Clone, Default)]
pub struct PlayerPets(pub FxHashMap<i32, crate::model::rows::PetRow>);

/// The servitor this character had out at logout (`character_summons`).
///
/// One row per servitor. Held on the owner because a servitor has no
/// persistent identity of its own — it is rebuilt by re-casting the skill.
#[derive(Component, Debug, Clone, Default)]
pub struct PlayerSummons(pub Vec<crate::model::rows::SummonRow>);

/// Java `SummonEffectTable`, one owner's share: the buffs each of their
/// summons carried when it was last put away (`Summon.storeEffect`), handed
/// back when it comes out again (`Summon.restoreEffects`, from `onSpawn`).
///
/// Persisted with the character (`character_summon_skills_save` /
/// `character_pet_skills_save`), so the same summon finds them after a relog.
/// An entry with no buffs is kept — it is what a summon that died without
/// Noblesse leaves (`storeEffect(false)` clears the list), and what a re-summon
/// then restores: nothing.
///
/// Servitors are keyed `(owner class index, reference skill)` as Java's
/// `_servitorEffects[owner][classIndex][referenceSkill]`, pets by the collar's
/// object id (`_petEffects[controlObjectId]`).
#[derive(Component, Debug, Clone, Default)]
pub struct StoredSummonEffects(pub crate::model::rows::SummonEffectRows);

/// Java `Creature._summonedNpcs` — the NPCs *this* NPC has spawned through a
/// script `addSpawn(summoner, …)`. Scripts read its size (`getSummonedNpcCount`)
/// to stop a talk/attack handler re-spawning the same guardian every time it is
/// triggered.
///
/// Only the parent's half of the link is kept. Java also back-links the child
/// (`npc.setSummoner`) so the child can unlink itself on decay; the port prunes
/// dead children when the count is read instead, which needs no despawn hook
/// and gives the same answer — a *corpse* still counts, exactly as in Java,
/// because `removeSummonedNpc` fires at `onDecay`, not at death.
#[derive(Component, Debug, Clone, Default)]
pub struct SummonedNpcs(pub Vec<i32>);

/// A Clone Attack clone (Java `Doppelganger`, from `SummonHallucination`):
/// it follows its summoner and swings at `target` once a second until
/// `expires_tick`. See `game_loop::npc::doppelganger`.
#[derive(Component, Debug, Clone, Copy)]
pub struct Doppelganger {
    pub owner: i32,
    /// Java `_attackTarget`; `None` once the attack task has stopped.
    pub target: Option<i32>,
    pub expires_tick: u64,
    /// The AI's `ATTACK` target, which an Incarnation takes up from its
    /// summoner's blows (`ai/others/Incarnation`); `None` while following.
    pub hunting: Option<i32>,
}

/// A Confusion Decoy (Java `Decoy`, from `SummonNpc` on a `Decoy` template):
/// shown as its owner, provoking around itself until `expires_tick`. See
/// `game_loop::npc::decoy`.
#[derive(Component, Debug, Clone, Copy)]
pub struct Decoy {
    pub owner: i32,
    pub expires_tick: u64,
    /// The `decoy_skill` task's next cast, and how many it has made (the
    /// first is 100 ms in, the second `cast_time` later, then every
    /// `skill_delay`). `None` for a template without one.
    pub next_skill_tick: Option<u64>,
    pub skill_casts: u32,
    /// `HateSpam`'s next cast; `None` for a non-aggressive decoy.
    pub next_hate_tick: Option<u64>,
}

/// A player's trap (Java `Trap`, from `SummonTrap`): hidden from all but its
/// owner, the owner's party and whoever detected it, until it goes off.
#[derive(Component, Debug, Clone, Default)]
pub struct Trap {
    /// `_owner`; `None` once unsummoned.
    pub owner: Option<i32>,
    /// The template's `trap_skill` (id, level).
    pub skill: Option<(i32, i32)>,
    pub has_life_time: bool,
    pub life_time_ms: i32,
    pub remaining_ms: i32,
    pub triggered: bool,
    /// `_playersWhoDetectedMe`.
    pub detected_by: Vec<i32>,
    /// `_isInArena`: spawned in a `PvP` zone that is not a siege zone.
    pub in_arena: bool,
}

/// A Beast Farm tamed beast (Java `TamedBeast`, Freya form): follows its
/// tamer and eats from the tamer's bag.
#[derive(Component, Debug, Clone, Copy)]
pub struct TamedBeastOf {
    /// The tamer's object id.
    pub owner: i32,
    /// The spice item it eats every minute (15474 golden / 15475 crystal).
    pub food_item: i32,
}

/// Marks an NPC as part of the active Sailren wave encounter (its
/// velociraptors, pterosaur, trex, and Sailren himself). The wave mobs also
/// spawn in the open world, so the kill-chain only advances for tagged ones.
#[derive(Component, Debug, Clone, Copy)]
pub struct SailrenWaveMob;
