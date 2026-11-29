//! Attack, death/revive, combat-stance and social-action packets.

use commons::network::PacketWriter;

use super::opcodes;

/// One rolled hit inside an `Attack` packet (Java `model/Hit`): flag bits
/// from `enums/AttackType` (miss 0x01 within flags... see `hit_flags`).
#[derive(Debug, Clone, Copy)]
pub struct AttackHit {
    pub target_object_id: i32,
    pub damage: i32,
    pub miss: bool,
    pub crit: bool,
    /// A charged soulshot was spent on this hit (`SHOT_USED` flag + `getGrade`):
    /// the client plays the soulshot swing animation.
    pub soulshot: bool,
    /// `Hit.getGrade()` — the weapon's crystal-grade ordinal, sent only with a
    /// soulshot hit (0 otherwise).
    pub ss_grade: i32,
}

/// Java `enums/AttackType` masks folded by `Hit`'s constructor: `MISSED` =
/// 0x01, `BLOCKED` = 0x02 (never set — no shield defence), `CRITICAL` = 0x04,
/// `SHOT_USED` = 0x08 (a charged soulshot was spent).
fn hit_flags(hit: &AttackHit) -> i32 {
    if hit.miss {
        return 0x01;
    }
    let mut flags = if hit.crit { 0x04 } else { 0 };
    if hit.soulshot {
        flags |= 0x08;
    }
    flags
}

/// Port of `serverpackets/Attack` (single-hit melee shape — the trailing
/// extra-hit list is empty, matching non-dual weapons).
/// One swing, which may land **several hits**: a dual weapon strikes twice, and
/// a polearm sweep adds one hit per extra target (Java `Attack.addHit`). `hits`
/// must be non-empty; the first is written inline and the rest follow the
/// `writeShort(size - 1)` count.
/// `soulshot_visual` is Java's `_soulshotVisualSubstitute`: the attacking
/// player's active ruby's item id, else the sapphire's, else 0.
#[allow(clippy::too_many_arguments)]
pub fn attack(
    attacker_object_id: i32,
    soulshot_visual: i32,
    hits: &[AttackHit],
    ax: i32,
    ay: i32,
    az: i32,
    tx: i32,
    ty: i32,
    tz: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    let Some(first) = hits.first() else {
        return Vec::new();
    };
    w.write_u8(opcodes::ATTACK);
    w.write_i32(attacker_object_id);
    w.write_i32(first.target_object_id);
    w.write_i32(soulshot_visual);
    w.write_i32(first.damage);
    w.write_i32(hit_flags(first));
    w.write_i32(first.ss_grade); // Hit.getGrade() — weapon crystal grade on a soulshot hit
    w.write_i32(ax);
    w.write_i32(ay);
    w.write_i32(az);
    w.write_i16((hits.len() - 1) as i16);
    for hit in &hits[1..] {
        w.write_i32(hit.target_object_id);
        w.write_i32(hit.damage);
        w.write_i32(hit_flags(hit));
        w.write_i32(hit.ss_grade);
    }
    w.write_i32(tx);
    w.write_i32(ty);
    w.write_i32(tz);
    w.into_bytes()
}

/// Which restart buttons the death window offers (Java `Die`'s constructor).
///
/// These are not cosmetic: the client only *sends* a `RequestRestartPoint` for
/// a button it was told exists, so a flag left false makes the matching branch
/// of `death::handle_request_restart_point` unreachable — which is exactly what
/// had happened to the siege ones.
#[derive(Debug, Clone, Copy, Default)]
pub struct DieOptions {
    /// `clan != null && clan.getHideoutId() > 0`.
    pub to_clan_hall: bool,
    /// `(clan != null && clan.getCastleId() > 0) || isInCastleDefense`.
    pub to_castle: bool,
    /// `(clan != null && clan.getFortId() > 0) || isInFortDefense`.
    pub to_fortress: bool,
    /// `siegeClan != null && !isInCastleDefense && !siegeClan.getFlag().isEmpty()`
    /// — an attacker with a base camp still standing.
    pub to_outpost: bool,
    /// `isAttackable() && isSweepActive()` — the corpse carries spoiled loot.
    pub sweepable: bool,
    /// `isInTimedHuntingZone()`: the flags are replaced whole by the
    /// "to restart place" mask.
    pub timed_hunting: bool,
    /// `allowFixedRes() || haveItemForSelfResurrection()`: the feather button.
    pub feather: bool,
    /// The resurrect-by-payment block (`death::payment::die_payment`).
    pub payment: DiePayment,
}

/// `Die`'s resurrect-by-payment ints: the free resurrections left, then the
/// adena price and restore percent, then the L2 coin ones. Java writes fewer
/// when a price list is empty or a bracket has no rows, so only the first
/// `len` go out. The default is Java's block for a non-player or with the
/// system off: one free resurrection and no prices.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiePayment {
    pub values: [i32; 5],
    pub len: usize,
}

impl Default for DiePayment {
    fn default() -> Self {
        Self {
            values: [1, 0, -1, 0, -1],
            len: 5,
        }
    }
}

/// Port of `serverpackets/Die` — broadcast on any creature's death.
///
/// Essence folds the buttons into one long: 1 (to village, always), +2 clan
/// hall, +4 castle, +8 fortress, +16 outpost, +32 feather. The feather bit
/// stays clear: the fixed-resurrection access right and the
/// self-resurrection items are not ported, and the feather delay is 0 for
/// the same reason. A timed hunting zone replaces the mask with its restart
/// place.
pub fn die(object_id: i32, opts: DieOptions) -> Vec<u8> {
    let mut flags: i64 = 1;
    if opts.to_clan_hall {
        flags += 2;
    }
    if opts.to_castle {
        flags += 4;
    }
    if opts.to_fortress {
        flags += 8;
    }
    if opts.to_outpost {
        flags += 16; // siege HQ / base camp
    }
    // "Feather check", ahead of the timed-hunting replacement.
    if opts.feather {
        flags += 32;
    }
    if opts.timed_hunting {
        flags = -32388608; // to restart place
    }
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::DIE);
    w.write_i32(object_id);
    w.write_i64(flags);
    w.write_i32(opts.sweepable as i32);
    w.write_i32(0); // feather delay
    w.write_u8(0); // hide die animation
    w.write_i32(0);
    for &v in &opts.payment.values[..opts.payment.len] {
        w.write_i32(v);
    }
    w.write_i32(0);
    w.into_bytes()
}

/// `ChangeWaitType`'s `newMoveType` constants. Only the fake-death pair is
/// used here; the sitting/standing pair is sent by `game_loop::character::sit_stand`.
pub mod wait_type {
    pub const _SITTING: i32 = 0;
    pub const _STANDING: i32 = 1;
    pub const START_FAKEDEATH: i32 = 2;
    pub const STOP_FAKEDEATH: i32 = 3;
}

/// Port of `serverpackets/ChangeWaitType` (0x29) — tells every observing
/// client to drop the character into (or out of) the fake-death pose. Carries
/// the position so late-arriving observers place the body correctly.
/// `ChairSit` (0xED): the player and the static object id it sits on.
pub fn chair_sit(object_id: i32, static_object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::CHAIR_SIT);
    w.write_i32(object_id);
    w.write_i32(static_object_id);
    w.into_bytes()
}

pub fn change_wait_type(object_id: i32, move_type: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::CHANGE_WAIT_TYPE);
    w.write_i32(object_id);
    w.write_i32(move_type);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

/// Port of `serverpackets/Revive`.
pub fn revive(object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::REVIVE);
    w.write_i32(object_id);
    w.into_bytes()
}

/// `ExFieldDieLimitTime` (0xFE:0x333): the client's clock until a corpse is
/// disconnected (`DisconnectAfterDeath`), `0` to clear it on revive.
pub fn ex_field_die_limit_time(seconds: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_FIELD_DIE_LIMIT_TIME);
    w.write_i32(seconds);
    w.into_bytes()
}

/// Port of `serverpackets/AutoAttackStart` — combat stance begins.
pub fn auto_attack_start(object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::AUTO_ATTACK_START);
    w.write_i32(object_id);
    w.into_bytes()
}

/// Port of `serverpackets/AutoAttackStop` — combat stance ends (15 s after
/// the last swing, `AttackStanceTaskManager.COMBAT_TIME`).
pub fn auto_attack_stop(object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::AUTO_ATTACK_STOP);
    w.write_i32(object_id);
    w.into_bytes()
}

/// Port of `serverpackets/Dice` — the die lands at `(x, y, z)` showing
/// `number`. Broadcast to the roller and everyone who can see them.
pub fn dice(object_id: i32, item_id: i32, number: i32, x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::DICE);
    w.write_i32(object_id);
    w.write_i32(item_id);
    w.write_i32(number);
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.into_bytes()
}

/// Port of `serverpackets/SocialAction` (also carries the level-up effect,
/// `SocialAction.LEVEL_UP` = 2122).
pub const SOCIAL_ACTION_LEVEL_UP: i32 = 2122;
pub fn social_action(object_id: i32, action_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SOCIAL_ACTION);
    w.write_i32(object_id);
    w.write_i32(action_id);
    w.write_i32(0);
    w.into_bytes()
}

/// `ExAskCoupleAction` (0xFE:0xBF): `actionId`, the asker's object id.
pub fn ex_ask_couple_action(asker: i32, social_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ASK_COUPLE_ACTION);
    w.write_i32(social_id);
    w.write_i32(asker);
    w.into_bytes()
}

/// `ExMagicAttackInfo` types (Java's `ExMagicAttackInfo` constants).
pub mod magic_attack_info {
    pub const OVERHIT: i32 = 1;
    pub const RESISTED: i32 = 4;
    pub const CRITICAL: i32 = 7;
    pub const P_CRITICAL: i32 = 10;
    pub const M_CRITICAL: i32 = 11;
    pub const CRITICAL_HEAL: i32 = 8;
}

/// `ExMagicAttackInfo` — the popup `type` over `target`, as `caster` sees it.
pub fn ex_magic_attack_info(caster: i32, target: i32, kind: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_MAGIC_ATTACK_INFO);
    w.write_i32(caster);
    w.write_i32(target);
    w.write_i32(kind);
    w.into_bytes()
}

/// `ExDamagePopUp` types (Java's `ExDamagePopUp` constants) — the ones
/// `sendDamageMessage` sends.
pub mod damage_pop_up {
    pub const NORMAL_ATTACK: u8 = 1;
    pub const CRITICAL: u8 = 3;
    pub const IMMUNE: u8 = 12;
    pub const SKILL_HIT: u8 = 13;
}

/// `ExDamagePopUp` — the floating damage number over `target`. `skill_id` is
/// the skill's display id (0 without a skill); the sub level after it is 0, as
/// no skill in this datapack has one.
pub fn ex_damage_pop_up(caster: i32, target: i32, damage: i32, kind: u8, skill_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_DAMAGE_POPUP);
    w.write_i32(caster);
    w.write_i32(target);
    w.write_i32(-damage);
    w.write_u8(kind);
    w.write_i32(skill_id);
    w.write_i32(0);
    w.into_bytes()
}

// ---------------------------------------------------------------------------
// Duels (G20)
// ---------------------------------------------------------------------------

fn ex(opcode: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcode);
    w
}

/// `ExDuelAskStart` — "X challenges you to a duel" prompt.
pub fn ex_duel_ask_start(requestor_name: &str, party_duel: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_DUEL_ASK_START);
    w.write_string(requestor_name);
    w.write_i32(party_duel);
    w.into_bytes()
}

/// `ExDuelReady` — the countdown finished; the client shows "ready".
pub fn ex_duel_ready(party_duel: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_DUEL_READY);
    w.write_i32(party_duel);
    w.into_bytes()
}

/// `ExDuelStart` — the duel is live.
pub fn ex_duel_start(party_duel: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_DUEL_START);
    w.write_i32(party_duel);
    w.into_bytes()
}

/// `ExDuelEnd` — closes the duel UI.
pub fn ex_duel_end(party_duel: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_DUEL_END);
    w.write_i32(party_duel);
    w.into_bytes()
}

/// `ExDuelUpdateUserInfo` — the opponent's bars in the duel panel.
#[allow(clippy::too_many_arguments)]
pub fn ex_duel_update_user_info(
    name: &str,
    object_id: i32,
    class_id: i32,
    cur_hp: i32,
    max_hp: i32,
    cur_mp: i32,
    max_mp: i32,
    cur_cp: i32,
    max_cp: i32,
    level: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_DUEL_UPDATE_USER_INFO);
    w.write_string(name);
    w.write_i32(object_id);
    w.write_i32(class_id);
    w.write_i32(level);
    w.write_i32(cur_hp);
    w.write_i32(max_hp);
    w.write_i32(cur_mp);
    w.write_i32(max_mp);
    w.write_i32(cur_cp);
    w.write_i32(max_cp);
    w.into_bytes()
}

/// `ExDieInfo`: the death window's two lists — the items the death put in
/// the penalty bag (id, enchant, count as an int) and the damage log, oldest
/// first. An NPC row is type 1 with its template id; anything else is type 2
/// with name and clan name.
pub fn ex_die_info(
    dropped: &[(i32, i32, i64)],
    damage: &[crate::model::components::combat::DamageTaken],
) -> Vec<u8> {
    use crate::model::components::combat::DamageTakenBy;
    let mut w = super::ex(opcodes::EX_DIE_INFO);
    w.write_i16(dropped.len() as i16);
    for &(item_id, enchant, count) in dropped {
        w.write_i32(item_id);
        w.write_i32(enchant);
        w.write_i32(count as i32);
    }
    w.write_i16(damage.len() as i16);
    for d in damage {
        match &d.by {
            DamageTakenBy::Npc(npc_id) => {
                w.write_i16(1);
                w.write_i32(*npc_id);
                w.write_i16(0);
            }
            DamageTakenBy::Player { name, clan } => {
                w.write_i16(2);
                w.write_string(name);
                w.write_string(clan);
            }
        }
        w.write_i32(d.skill_id);
        w.write_i32(0); // 464
        w.write_f64(d.damage);
        w.write_i16(d.kind);
    }
    w.into_bytes()
}
