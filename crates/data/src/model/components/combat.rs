//! What a creature is doing right now — attacking, casting, targeting — and
//! the markers that gate those actions.

use bevy_ecs::component::Component;

/// `Block._colorEffect`: a Block Checker block's colour,
/// `block_checker::RED_BLOCK` or 0 for blue.
#[derive(Component, Debug, Clone, Copy)]
pub struct BlockColor(pub i32);

/// Swing/stance timing (Java `_attackEndTime` + `AttackStanceTaskManager`
/// membership). A summon's stance is its owner's, so it stays 0 on summons.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AttackState {
    /// Busy-swinging until this tick; the next swing may start once past.
    pub attack_end_tick: u64,
    /// In combat stance until this tick — 15 s past the last swing/hit;
    /// 0 = not in stance.
    pub stance_until_tick: u64,
    /// Which swing the pending `AttackHit` tasks belong to.
    ///
    /// Java's `CreatureAttackTaskManager.abortAttack` holds a handle on the
    /// scheduled hit and cancels it. The port's scheduler is a plain heap with
    /// no cancel, so an abort bumps this counter instead: every `AttackHit`
    /// carries the value current when it was scheduled, and a hit whose value
    /// no longer matches is a swing that was aborted after it was queued and
    /// is dropped when it fires.
    ///
    /// This is equivalent to cancelling, not an approximation of it: the two
    /// disagree only if the counter could be bumped *back*, and it only ever
    /// increments.
    pub swing_seq: u64,
    /// The current swing's `READY_TO_ACT` was cancelled: Java's
    /// `CreatureAttackTaskManager.abortAttack` drops the scheduled finish
    /// along with the hit. Set by `abort_attack`, cleared when the next swing
    /// starts. The `AttackFinish` task checks `swing_seq` for this; the
    /// player sweep, which has no task to compare against, reads this flag.
    pub finish_cancelled: bool,
    /// `AbstractAI._clientAutoAttacking` for an NPC — Java's `isInCombat()`.
    /// Set with the `AutoAttackStart` broadcast, cleared with the
    /// `AutoAttackStop` of `clientStopAutoAttack` or of the stance's expiry
    /// (which leaves the stance task itself running). Players go by
    /// `stance_until_tick` alone.
    pub auto_attacking: bool,
}

/// `PvP` flag state (Java `Player._pvpFlag` + `_pvpFlagLasts`), runtime-only —
/// never persisted, so it lives in its own component rather than on the stored
/// `Player`. `flag` is the broadcast value: 0 = clean, 1 = solid purple,
/// 2 = blinking (the last 20 s before it clears). `expires_tick` is when the
/// flag drops back to 0; `PvpFlagTaskManager`'s 1 s sweep drives the 1→2→0
/// transitions.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct PvpState {
    pub flag: u8,
    pub expires_tick: u64,
}

/// Java `Playable._lockedTarget` — set by the `TargetMe` effect (Aggression
/// 28, Aggression Aura 18) and cleared when it expires. While it is present,
/// `Npc.onAction` refuses to let the bearer select **any other NPC**
/// ("Failed to change enmity"), which is what makes a taunt stick on a player
/// or summon rather than merely nudging their current target.
///
/// **Playables only.** Java's `TargetMe.onStart` is wrapped in
/// `if (effected.isPlayable())`, so taunting a *monster* does nothing here —
/// a monster's aggro comes from `AddHate`/`GetAgro` instead, which is why
/// Aggression carries those effects too.
#[derive(Component, Debug, Clone, Copy)]
pub struct LockedTarget(pub i32);

/// `DistrustAI._forcedTarget`: the monster a `Distrust` debuff (Curse Discord
/// 1163) turned this monster on. While it is present the NPC's `thinkAttack`
/// swings at this monster alone; `Distrust.onExit` removes it.
#[derive(Component, Debug, Clone, Copy)]
pub struct DistrustTarget(pub i32);

/// Currently targeted object id (Java `Creature._target`), player-only —
/// NPC targeting goes through the aggro list.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TargetRef(pub Option<i32>);

/// A ground item held as the target: the one non-creature target Java's
/// `Player.setTarget` takes in play (`ItemClick`'s mercenary-ticket refusal).
/// [`TargetRef`] stays creature-only and reads `None` meanwhile; every
/// target write (`combat::target::set_ref`) drops this.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemTargetRef(pub i32);

/// An in-flight cast — **present only mid-cast** (Java's single NORMAL
/// `SkillCaster` slot, `Player.cast` before stage 2). The generation counter
/// (`Player.cast_seq`) stays on the player: it must survive across casts for
/// the scheduler's stale-task no-op contract.
#[derive(Component, Debug, Clone)]
pub struct Casting(pub crate::model::CastState);

/// A persistent AI intention (the attack loop) — **present only while set**,
/// so the player combat tick sweeps intent-holders only.
#[derive(Component, Debug, Clone, Copy)]
pub struct Intent(pub crate::model::PlayerIntent);

/// A player's `AbstractAI._target`: set by the attack, interact, pick-up and
/// follow intentions, by `startFollow` and by `moveToPawn` (a walk-to-cast
/// included), and cleared only by `setTarget(null)` (the forget of the
/// object, death, fake death, sitting, a lost attack or cast target) — not
/// by IDLE, so it outlives the intention that set it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiTarget(pub i32);

/// A player's `AbstractAI._intention == MOVE_TO`: set by
/// `setIntention(MOVE_TO)` (`position::move_to::intention_move_to`: a move click, a
/// replayed held-back move, a GM `//move_to`, fear, a pull; and auto-play's
/// walks), dropped by every other intention change — IDLE (the arrival
/// included), ATTACK, INTERACT, FOLLOW, `PICK_UP`, CAST, REST, fake death,
/// death. A move no intention ordered (a knock-back, a charge) is not
/// `MOVE_TO`. Read only through `position::move_to::is_move_to_intention`, which also
/// asks that no intention component or cast stands.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveToIntent;

/// Where a CAST intention's target stood when it left the world while the
/// walk to it was not following it (the caster rooted, or held in a
/// non-combat form). Java keeps the object itself in `_castTarget`, with its
/// last coordinates; the port keeps those and the collision radius, which is
/// all `maybeMoveToPawn` reads of it.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CastTargetLastSeen {
    pub target_object_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub collision_radius: f64,
}

/// The one order a busy actor holds back — Java's `PlayerAI._nextIntention`
/// `MOVE_TO` and `Player._queuedSkill` folded into a single presence-based
/// slot. Written while a cast or attack swing is in flight, consumed when it
/// stops (`stop_casting` / the `AttackFinish` task), dropped on
/// death/teleport. The slot is last-click-wins, matching Java's observable
/// outcomes: a move packet wipes `_queuedSkill` (`MoveToLocation.runImpl`),
/// and a queued skill's `stopCasting` launch supersedes the saved move. A
/// held-back equip has its own slot, [`PendingEquip`], as in Java.
#[derive(Component, Debug, Clone, Copy)]
pub enum QueuedAction {
    /// A move click swallowed while busy (`onIntentionMoveTo` →
    /// `saveNextIntention`), or the move a good-skill cast interrupted
    /// (`PlayerAI.changeIntention`).
    Move { x: i32, y: i32, z: i32 },
    /// `Player._queuedSkill` (`SkillUseHolder`): skill + click modifiers, no
    /// target — the target is re-resolved from the player's *current* target
    /// at replay, which is what lets a mid-cast re-target redirect the
    /// queued skill.
    Skill {
        skill_id: i32,
        ctrl: bool,
        shift: bool,
    },
}

/// An equipable `UseItem` click made while busy. Java defers it on its own:
/// mid-cast as `NextAction(FINISH_CASTING, CAST, …)`, mid-swing as a task at
/// the swing's end. It fires beside a queued move, and a queued skill's CAST
/// intention drops the mid-cast one.
#[derive(Component, Debug, Clone, Copy)]
pub struct PendingEquip {
    pub item_object_id: i32,
}

/// Java `Attackable`'s over-hit trio (`_overhitEnabled` / `_overhitDamage` /
/// `_overhitAttacker`): a killing blow from an `<overHit>` skill banks the
/// *excess* damage, which becomes bonus XP for whoever landed it.
///
/// Armed per damaging blow and disarmed by any blow that fails to kill, so it
/// only ever survives on a corpse — exactly Java's `setOverhitValues` contract.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Overhit {
    pub damage: f64,
    pub attacker: i32,
}

/// Java `Creature._disableRangedAttackEndTime` — the tick a bow/crossbow may
/// fire again. Present only after a shot; the reload delay is
/// `900000 / pAtkSpd` ms (`Formulas.calculateReuseTime`).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RangedReload {
    pub ready_at_tick: u64,
}

/// A refused ranged shot's re-think time: Java schedules
/// `NotifyAITask(READY_TO_ACT)` 300 ms after a reload refusal and 1000 ms
/// after a `NOT_ENOUGH_MP` one instead of trying again at once. The port's
/// attack think runs every tick, so it waits out this tick first — otherwise
/// the refusal (and its message) repeats ten times a second.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AttackThinkHold {
    pub until_tick: u64,
}

/// A player's ATTACK intention that `doAutoAttack` refused for a non-attack
/// weapon (a fishing rod, a flag): Java sends the message and `ActionFailed`
/// and returns, keeping the intention, and nothing thinks again until the next
/// AI event — a new attack target, a cast, any other intention. The port's
/// attack think runs every tick, so this holds it until one of those clears
/// the marker (`attack_intent`, `resume_attack_intent`, `useMagic`'s CAST,
/// `set_player_idle_intention`).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AttackDormant;

/// A **summon's** or monster's charged shots — Java's
/// `Creature._chargedShots`.
///
/// Java keeps that field on `Creature`, so players and summons share it; this
/// port grew the player half first (`Player.is_charged_shot`) and only needs
/// the summon half now. Kept as a separate component **deliberately** rather
/// than unified: folding `Player`'s shot bits in would touch every player-shot
/// call site for no behavioural gain — revisit only if a third shot carrier
/// ever appears.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ChargedShots {
    pub soulshot: bool,
    pub spiritshot: bool,
}

/// The `BLESSED_SPIRITSHOTS` bit of a summon's `Creature._chargedShots`:
/// present while a Blessed Beast Spiritshot (6647, 20334) is charged. Java
/// charges it *instead of* `SPIRITSHOTS`, so [`ChargedShots::spiritshot`]
/// stays off beside it. A marker of its own, not a third field there, so the
/// two-field literals of `ChargedShots` keep building.
#[derive(Component, Debug, Clone, Copy)]
pub struct ChargedBlessedSpiritshot;

/// Java `Creature.setLethalable(false)` — this NPC cannot be finished by a
/// lethal blow (`Lethal`/`HalfKill`). Raid bosses are immune by template; this
/// marker is for the ones a script exempts, i.e. `ai/others/NonLethalableNpcs`'
/// siege Headquarters (35062), which would otherwise be one Lethal Strike away
/// from deleting a clan's whole siege investment.
#[derive(Component, Debug, Clone, Copy)]
pub struct NotLethalable;

/// Java `Creature.setImmobilized(true)` — a **movement-only** lock. Unlike
/// `AdminFlags.paralyzed` (which also blocks actions), an immobilized creature
/// can still attack and cast; it simply can't move. Used by stationary bosses
/// like Core, which melee adjacent attackers but never chase.
#[derive(Component, Debug, Clone, Copy)]
pub struct Immobilized;

/// Java `Npc.setAutoAttackable(true)`: a script opens this NPC to players'
/// attacks and offensive skills (the Minigame's furnaces, for Torch Light).
#[derive(Component, Debug, Clone, Copy)]
pub struct AutoAttackableNpc;

/// Java `Creature.disableCoreAI(true)`: the NPC's own AI neither thinks,
/// aggroes nor fights back; only its scripts move it.
#[derive(Component, Debug, Clone, Copy)]
pub struct CoreAiDisabled;

/// Java `Attackable.setSeeThroughSilentMove(true)`: silent movement does not
/// hide anyone from it.
#[derive(Component, Debug, Clone, Copy)]
pub struct SeesSilentMove;

/// An instant `KnockBack` push's hold on its victim (Java's
/// `ACTIVE_KNOCKBACKS` entry, unlocked after `max(300, delay +
/// animationSpeed + 200)` ms): no second throw lands before `until_tick`.
#[derive(Component, Debug, Clone, Copy)]
pub struct KnockbackLock {
    pub until_tick: u64,
}

/// Java `Creature.disableAllSkills()` — the `_allSkillsDisabled` flag, set
/// directly by scripts rather than by any abnormal.
///
/// Distinct from `hasBlockActions()` (a stun/sleep/paralyze, derived from the
/// buff list) and from [`Immobilized`] (movement only): Java's
/// `isAllSkillsDisabled()` is `_allSkillsDisabled || hasBlockActions()`, so
/// this blocks **casting only** and leaves walking and swinging alone. The `TvT`
/// freeze sets all three at once, which is what makes them easy to conflate.
#[derive(Component, Debug, Clone, Copy)]
pub struct SkillsDisabled;

/// Java `Player.setBlockActions(true)` during the 2.5 s sit-down animation.
/// A marker rather than a flag on `Player`: it is presence-based state with a
/// scheduled clear, exactly like `Casting`/`Movement`.
#[derive(Component, Debug, Clone, Copy)]
pub struct SitBlock;

/// `AirBind.ACTIVE_AIRBINDS`: the creature is held by an air bind, so a
/// second bind landing meanwhile offers no chain skill.
#[derive(Component, Debug, Clone, Copy)]
pub struct AirBound;

/// `Creature._abnormalShieldBlocks`: how many more debuffs an
/// `AbnormalShield` resists. Set by the effect's `onStart`, spent one per
/// blocked debuff while above 0, removed by its `onExit` (Java's
/// `Integer.MIN_VALUE`).
#[derive(Component, Debug, Clone, Copy)]
pub struct AbnormalShieldBlocks(pub i32);

/// Java `Playable._transferDmgTo`: the player a `TransferDamageToPlayer`
/// buff sends this playable's damage share to. Set by the effect's
/// `onStart`, cleared by its `onExit`.
#[derive(Component, Debug, Clone, Copy)]
pub struct TransferDamageTo(pub i32);
