//! Each buff is stamped with its flags and they are `ORed` on read, so there is
//! no cached mask to go stale.

pub const BLOCK_ACTIONS: u64 = 1 << 0;
pub const ROOTED: u64 = 1 << 1;
pub const MUTED: u64 = 1 << 2;
pub const PHYSICAL_MUTED: u64 = 1 << 3;
pub const DEBUFF_BLOCK: u64 = 1 << 4;
pub const BLOCK_CONTROL: u64 = 1 << 5;
/// On death the holder keeps every other buff and loses only this one.
pub const NOBLESS_BLESSING: u64 = 1 << 6;
/// Damage over time and a skill's own HP cost still go through.
pub const HP_BLOCK: u64 = 1 << 7;
/// Blocks restoring MP as well as draining it.
pub const MP_BLOCK: u64 = 1 << 8;
/// Nothing reads it: fear is only the forced movement, not an action gate.
pub const FEAR: u64 = 1 << 9;
/// Aggressive monsters do not notice the holder; raid bosses do.
pub const SILENT_MOVE: u64 = 1 << 10;
pub const FAKE_DEATH: u64 = 1 << 11;
pub const CONFUSED: u64 = 1 << 12;
/// Cannot move, but can still attack and cast.
pub const IMMOBILIZED: u64 = 1 << 13;
pub const BLOCK_RESURRECTION: u64 = 1 << 14;
pub const CANNOT_ESCAPE: u64 = 1 << 15;
pub const BUFF_BLOCK: u64 = 1 << 16;
pub const PHYSICAL_SHIELD_ANGLE_ALL: u64 = 1 << 17;
/// Makes an aggressive monster stop being aggressive.
pub const PASSIVE: u64 = 1 << 18;
pub const UNTARGETABLE: u64 = 1 << 19;
pub const TARGETING_DISABLED: u64 = 1 << 20;
/// No auto-attacks; skills are not affected.
pub const PSYCHICAL_ATTACK_MUTED: u64 = 1 << 21;
/// Nothing reads the flag: the effect works through
/// [`crate::model::components::combat::AbnormalShieldBlocks`].
pub const ABNORMAL_SHIELD: u64 = 1 << 22;
/// The holder keeps every other buff through death; losing this one fires the
/// revive proposal.
pub const RESURRECTION_SPECIAL: u64 = 1 << 24;
/// Only changes the chat refusal wording; the block itself is the `CHAT_BAN`
/// punishment.
pub const CHAT_BLOCK: u64 = 1 << 25;
pub const DISARMED: u64 = 1 << 26;
/// Others' heals and MP heals do not reach the bearer; also pierces
/// [`DUELIST_FURY`] immunity.
pub const FACEOFF: u64 = 1 << 27;
/// No HP damage from an attacker without [`FACEOFF`], and players without the
/// fury cannot land debuffs, `Lethal`, `MagicalDamageMp` or `ModifyVital` on
/// the bearer.
pub const DUELIST_FURY: u64 = 1 << 29;
/// A hit leaves the bearer at 1 HP instead of killing.
pub const IGNORE_DEATH: u64 = 1 << 30;
/// A bow or crossbow shot costs no MP.
pub const CHEAPSHOT: u64 = 1 << 28;
/// The servitor ignores its owner's commands and becomes auto-attackable.
pub const BETRAYED: u64 = 1 << 23;
/// Magic `HpCpHeal` by the bearer always crits; `Heal` is not affected.
pub const HPCPHEAL_CRITICAL: u64 = 1 << 31;
/// Spares the bearer the Shilen's Breath roll on death.
pub const PROTECT_DEATH_PENALTY: u64 = 1 << 32;
/// Draining magic still hurts the bearer but heals its caster nothing; melee
/// vampirism still works.
pub const BLOCK_LIFE_DRAIN: u64 = 1 << 33;
