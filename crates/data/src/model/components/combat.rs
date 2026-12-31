use bevy_ecs::component::Component;

/// `block_checker::RED_BLOCK`, or 0 for blue.
#[derive(Component, Debug, Clone, Copy)]
pub struct BlockColor(pub i32);

/// A summon's stance is its owner's, so `stance_until_tick` stays 0 on summons.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AttackState {
    pub attack_end_tick: u64,
    /// 0 = not in stance.
    pub stance_until_tick: u64,
    /// The scheduler has no cancel: an abort bumps this, and an `AttackHit`
    /// carrying an older value is dropped. It must only ever increase.
    pub swing_seq: u64,
    /// Set by `abort_attack`, cleared by the next swing. The player sweep has
    /// no task whose `swing_seq` it could check, so it reads this.
    pub finish_cancelled: bool,
    pub auto_attacking: bool,
}

/// `flag` is the broadcast value: 0 clean, 1 purple, 2 blinking (the last 20
/// s). Never persisted.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct PvpState {
    pub flag: u8,
    pub expires_tick: u64,
}

/// While present the bearer cannot select any other NPC. Set on playables only:
/// a monster is taunted through hate.
#[derive(Component, Debug, Clone, Copy)]
pub struct LockedTarget(pub i32);

#[derive(Component, Debug, Clone, Copy)]
pub struct DistrustTarget(pub i32);

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TargetRef(pub Option<i32>);

/// A ground item held as the target. [`TargetRef`] reads `None` meanwhile, and
/// every target write (`combat::target::set_ref`) must drop this.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemTargetRef(pub i32);

/// Present only mid-cast. The generation counter `Player.cast_seq` stays on the
/// player: it must outlive the cast so that stale tasks do nothing.
#[derive(Component, Debug, Clone)]
pub struct Casting(pub crate::model::CastState);

#[derive(Component, Debug, Clone, Copy)]
pub struct Intent(pub crate::model::PlayerIntent);

/// Going idle does not clear it, so it outlives the intention that set it; only
/// dropping the target (forget, death, sitting, a lost target) does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiTarget(pub i32);

/// Every other intention change drops it, and a forced move (knock-back,
/// charge) does not set it. Read it only through
/// `position::move_to::is_move_to_intention`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveToIntent;

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CastTargetLastSeen {
    pub target_object_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub collision_radius: f64,
}

/// The one order held back while casting or swinging: the last click wins,
/// death and teleport drop it. Equips wait in [`PendingEquip`].
#[derive(Component, Debug, Clone, Copy)]
pub enum QueuedAction {
    Move {
        x: i32,
        y: i32,
        z: i32,
    },
    /// No target on purpose: it is taken from the player's current target at
    /// replay.
    Skill {
        skill_id: i32,
        ctrl: bool,
        shift: bool,
    },
}

/// It fires beside a queued move; a queued skill's cast drops one deferred
/// mid-cast.
#[derive(Component, Debug, Clone, Copy)]
pub struct PendingEquip {
    pub item_object_id: i32,
}

/// Any blow that fails to kill disarms it, so it survives only on a corpse.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Overhit {
    pub damage: f64,
    pub attacker: i32,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RangedReload {
    pub ready_at_tick: u64,
}

/// Holds the attack think after a refused ranged shot; without it the refusal
/// message repeats every tick.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AttackThinkHold {
    pub until_tick: u64,
}

/// An attack refused for a non-attack weapon keeps the intention; this stops
/// the think until another AI event clears it.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct AttackDormant;

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ChargedShots {
    pub soulshot: bool,
    pub spiritshot: bool,
}

/// A blessed shot is charged instead of the plain one:
/// [`ChargedShots::spiritshot`] stays off beside it.
#[derive(Component, Debug, Clone, Copy)]
pub struct ChargedBlessedSpiritshot;

#[derive(Component, Debug, Clone, Copy)]
pub struct NotLethalable;

/// Locks movement only: the creature still attacks and casts.
#[derive(Component, Debug, Clone, Copy)]
pub struct Immobilized;

#[derive(Component, Debug, Clone, Copy)]
pub struct AutoAttackableNpc;

#[derive(Component, Debug, Clone, Copy)]
pub struct CoreAiDisabled;

#[derive(Component, Debug, Clone, Copy)]
pub struct SeesSilentMove;

#[derive(Component, Debug, Clone, Copy)]
pub struct KnockbackLock {
    pub until_tick: u64,
}

/// Blocks casting only: walking and swinging go on.
#[derive(Component, Debug, Clone, Copy)]
pub struct SkillsDisabled;

#[derive(Component, Debug, Clone, Copy)]
pub struct SitBlock;

#[derive(Component, Debug, Clone, Copy)]
pub struct AirBound;

#[derive(Component, Debug, Clone, Copy)]
pub struct AbnormalShieldBlocks(pub i32);

#[derive(Component, Debug, Clone, Copy)]
pub struct TransferDamageTo(pub i32);
