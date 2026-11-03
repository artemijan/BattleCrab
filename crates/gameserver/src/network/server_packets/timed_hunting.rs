//! The Essence time-limited hunting zone window: `serverpackets/huntingzones`.

use super::{ex, opcodes};

/// One `TimedHuntingZoneList` row, already resolved for the player.
pub struct TimedHuntingZoneRow {
    pub zone_id: i32,
    pub entry_item_id: i32,
    pub entry_fee: i64,
    pub weekly: bool,
    pub min_level: i32,
    pub max_level: i32,
    /// Seconds.
    pub initial_time: i32,
    /// Seconds.
    pub remaining_time: i32,
    /// Seconds.
    pub max_added_time: i32,
    pub remain_refill: i32,
    pub refill_time_max: i32,
    pub field_activated: bool,
    pub premium_only: bool,
    pub has_premium: bool,
    pub use_world_prefix: bool,
}

/// `TimedHuntingZoneList` (0xFE:0x22C).
pub fn ex_time_restrict_field_list(rows: &[TimedHuntingZoneRow]) -> Vec<u8> {
    let mut w = ex(opcodes::EX_TIME_RESTRICT_FIELD_LIST);
    w.write_i32(rows.len() as i32);
    for r in rows {
        w.write_i32(i32::from(r.entry_fee != 0)); // required item count
        w.write_i32(r.entry_item_id);
        w.write_i64(r.entry_fee);
        w.write_i32(i32::from(!r.weekly)); // reset cycle
        w.write_i32(r.zone_id);
        w.write_i32(r.min_level);
        w.write_i32(r.max_level);
        w.write_i32(r.initial_time);
        w.write_i32(r.remaining_time);
        w.write_i32(r.max_added_time);
        w.write_i32(r.remain_refill);
        w.write_i32(r.refill_time_max);
        w.write_u8(u8::from(r.field_activated));
        w.write_u8(0); // bUserBound
        w.write_u8(0); // bCanReEnter
        w.write_u8(u8::from(r.premium_only));
        w.write_u8(u8::from(r.has_premium));
        w.write_u8(u8::from(r.use_world_prefix));
        w.write_u8(0); // bCanUseEntranceTicket
        w.write_i32(0); // nEntranceCount
    }
    w.into_bytes()
}

/// `TimedHuntingZoneEnter` (0xFE:0x22D): the entry stamp and the time left,
/// both in seconds.
pub fn ex_time_restrict_field_user_enter(zone_id: i32, now_secs: i32, remaining: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_TIME_RESTRICT_FIELD_USER_ENTER);
    w.write_u8(1); // bEnterSuccess
    w.write_i32(zone_id);
    w.write_i32(now_secs);
    w.write_i32(remaining);
    w.into_bytes()
}

/// `TimedHuntingZoneChargeResult` (0xFE:0x22E).
pub fn ex_time_restrict_field_user_charge_result(
    zone_id: i32,
    remain_time: i32,
    refill_time: i32,
    charge_time: i32,
) -> Vec<u8> {
    let mut w = ex(opcodes::EX_TIME_RESTRICT_FIELD_USER_CHARGE_RESULT);
    w.write_i32(zone_id);
    w.write_i32(remain_time);
    w.write_i32(refill_time);
    w.write_i32(charge_time);
    w.into_bytes()
}

/// `TimeRestrictFieldUserAlarm` (0xFE:0x22F).
pub fn ex_time_restrict_field_user_alarm(zone_id: i32, remaining: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_TIME_RESTRICT_FIELD_USER_ALARM);
    w.write_i32(zone_id);
    w.write_i32(remaining);
    w.into_bytes()
}

/// `TimedHuntingZoneExit` (0xFE:0x230).
pub fn ex_time_restrict_field_user_exit(zone_id: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_TIME_RESTRICT_FIELD_USER_EXIT);
    w.write_i32(zone_id);
    w.into_bytes()
}

/// `TimeRestrictFieldDieLimitTime` (0xFE:0x308): the ten-minute corpse clock.
pub fn ex_time_restrict_field_die_limit_time() -> Vec<u8> {
    let mut w = ex(opcodes::EX_TIME_RESTRICT_FIELD_DIE_LIMIT_TIME);
    w.write_i32(600);
    w.into_bytes()
}

/// `ExChangeClientEffectInfo(type, key, value)`: a zone's client-side look
/// (the Transcendent zone's backdrops are `(0, 0, 2..=10)`).
pub fn ex_client_effect_info(kind: i32, key: i32, value: i32) -> Vec<u8> {
    let mut w = ex(opcodes::EX_CLIENT_EFFECT_INFO);
    w.write_i32(kind);
    w.write_i32(key);
    w.write_i32(value);
    w.into_bytes()
}
