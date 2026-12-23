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
    /// `Hit.getGrade()` — the weapon's `ItemGrade` ordinal (NONE 0 … S 5,
    /// R 6), set once a soulshot has been spent on the swing (0 otherwise).
    pub ss_grade: i32,
    /// `(target.isHpBlocked()) || (shld > 0)`: the hit landed on a shield
    /// block or an HP-blocked target.
    pub blocked: bool,
}

/// Java `enums/AttackType` masks folded by `Hit`'s constructor: `MISSED` =
/// 0x01 (and nothing else), `BLOCKED` = 0x02, `CRITICAL` = 0x04, `SHOT_USED`
/// = 0x08 (a charged soulshot was spent).
fn hit_flags(hit: &AttackHit) -> i32 {
    if hit.miss {
        return 0x01;
    }
    let mut flags = if hit.crit { 0x04 } else { 0 };
    if hit.soulshot {
        flags |= 0x08;
    }
    if hit.blocked {
        flags |= 0x02;
    }
    flags
}

/// Port of `serverpackets/Attack`: one swing, which may land **several
/// hits**: a dual weapon strikes twice, and a polearm sweep adds one hit per
/// extra target (Java `Attack.addHit`). `hits` must be non-empty; the first is
/// written inline and the rest follow the `writeShort(size - 1)` count.
/// `soulshot_visual` is Java's `_soulshotVisualSubstitute`: the item id of a
/// player attacker's active ruby, else sapphire, else 0
/// (`brooch_jewel::soulshot_visual_substitute`).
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
    w.write_i32(soulshot_visual); // Ertheia: brooch jewel substitute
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
    /// `canRevive() && !isPendingRevive()`.
    pub to_village: bool,
    /// `clan != null && clan.getHideoutId() > 0`.
    pub to_clan_hall: bool,
    /// `(clan != null && clan.getCastleId() > 0) || isInCastleDefense`.
    pub to_castle: bool,
    /// `siegeClan != null && !isInCastleDefense && !siegeClan.getFlag().isEmpty()`
    /// — an attacker with a base camp still standing.
    pub to_outpost: bool,
    /// `(clan != null && clan.getFortId() > 0) || isInFortDefense`.
    pub to_fortress: bool,
    /// `isAttackable() && isSweepActive()` — the corpse carries spoiled loot.
    pub sweepable: bool,
    /// `getAccessLevel().allowFixedRes() || haveItemForSelfResurrection()` —
    /// the fixed-resurrection button.
    pub use_feather: bool,
}

/// Port of `serverpackets/Die` — broadcast on any creature's death.
///
/// `opts.use_feather` is the fixed-resurrection button; the adventurer's-song
/// flag stays false, as Java writes it.
pub fn die(object_id: i32, opts: DieOptions) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::DIE);
    w.write_i32(object_id);
    w.write_i32(opts.to_village as i32);
    w.write_i32(opts.to_clan_hall as i32);
    w.write_i32(opts.to_castle as i32);
    w.write_i32(opts.to_outpost as i32); // siege HQ / base camp
    w.write_i32(opts.sweepable as i32);
    w.write_i32(opts.use_feather as i32);
    w.write_i32(opts.to_fortress as i32);
    w.write_i32(0); // disables feather button timer
    w.write_i32(0); // adventure's song
    w.write_u8(0); // hide die animation
    w.write_i32(0); // items enabled
    w.write_i32(0); // item count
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

/// Port of `serverpackets/ChairSit` — the player sits on the static object
/// whose template id (`StaticObject.getId()`, not its object id) is
/// `static_object_id`.
pub fn chair_sit(object_id: i32, static_object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::CHAIR_SIT);
    w.write_i32(object_id);
    w.write_i32(static_object_id);
    w.into_bytes()
}

/// Port of `serverpackets/Revive`.
pub fn revive(object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::REVIVE);
    w.write_i32(object_id);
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

/// `ExMagicAttackInfo` types (Java's `ExMagicAttackInfo` constants).
pub mod magic_attack_info {
    pub const CRITICAL: i32 = 1;
    pub const CRITICAL_HEAL: i32 = 2;
    pub const OVERHIT: i32 = 3;
    pub const RESISTED: i32 = 6;
}

/// `ExMagicAttackInfo` — the popup `type` over `target`, as `caster` sees it.
pub fn ex_magic_attack_info(caster: i32, target: i32, kind: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_MAGIC_ATTACK_INFO);
    w.write_i32(caster);
    w.write_i32(target);
    w.write_i32(kind);
    w.into_bytes()
}

// ---------------------------------------------------------------------------
// Duels (G20)
// ---------------------------------------------------------------------------

/// `ExDuelAskStart` — "X challenges you to a duel" prompt.
pub fn ex_duel_ask_start(requestor_name: &str, party_duel: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_DUEL_ASK_START);
    w.write_string(requestor_name);
    w.write_i32(party_duel);
    w.into_bytes()
}

/// `ExDuelReady` — the countdown finished; the client shows "ready".
pub fn ex_duel_ready(party_duel: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_DUEL_READY);
    w.write_i32(party_duel);
    w.into_bytes()
}

/// `ExDuelStart` — the duel is live.
pub fn ex_duel_start(party_duel: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_DUEL_START);
    w.write_i32(party_duel);
    w.into_bytes()
}

/// `ExDuelEnd` — closes the duel UI.
pub fn ex_duel_end(party_duel: i32) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_DUEL_END);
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
    let mut w = super::ex(opcodes::EX_DUEL_UPDATE_USER_INFO);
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

/// `ExAskCoupleAction`: `requester` asks for couple social `action_id`.
pub fn ex_ask_couple_action(requester: i32, action_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ASK_COUPLE_ACTION);
    w.write_i32(action_id);
    w.write_i32(requester);
    w.into_bytes()
}

/// `ExRotation`: the character turns to `heading`.
pub fn ex_rotation(object_id: i32, heading: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ROTATION);
    w.write_i32(object_id);
    w.write_i32(heading);
    w.into_bytes()
}
