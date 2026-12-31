use super::effect::magic_skill_use_with_action;
use super::opcodes;
use commons::network::{
    Field::{I32, I64, Short},
    Opcode,
};
use commons::number::ToNumber;

use data::model::Player;

/// `hit_time` includes the cancel time. `reuse_group` is -1 when ungrouped: on
/// 0 the client greys every icon. `ground` is the player's last ground-skill
/// target, sent with every later skill, not only ground ones.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn magic_skill_use(
    caster: &Player,
    caster_pos: &data::model::components::space::Position,
    target: (i32, i32, i32, i32), // `(object_id, x, y, z)`.
    ground: Option<(i32, i32, i32)>,
    skill_id: i32,
    skill_level: i32,
    hit_time: i32,
    reuse_group: i32,
    reuse_delay: i32,
) -> Vec<u8> {
    magic_skill_use_with_action(
        (caster.object_id, caster_pos.x, caster_pos.y, caster_pos.z),
        target,
        skill_id,
        skill_level,
        hit_time,
        reuse_delay,
        reuse_group,
        -1,
        ground,
    )
}

#[must_use]
pub fn magic_skill_launched(
    caster_object_id: i32,
    skill_id: i32,
    skill_level: i32,
    targets: &[i32],
) -> Vec<u8> {
    let mut w = opcodes::MAGIC_SKILL_LAUNCHED.writer();
    w.write_i32(0);
    w.write_i32(caster_object_id);
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.write_i32(targets.len().to_i32());
    for &t in targets {
        w.write_i32(t);
    }
    w.into_bytes()
}

/// Only for an aborted cast, never for a quiet stop (finish-phase failure or
/// natural end).
#[must_use]
pub fn magic_skill_canceld(object_id: i32) -> Vec<u8> {
    opcodes::MAGIC_SKILL_CANCELED.ints(&[object_id])
}

/// `color` 0 is blue.
#[must_use]
pub fn setup_gauge(object_id: i32, color: i32, time_ms: i32) -> Vec<u8> {
    setup_gauge_range(object_id, color, time_ms, time_ms)
}

/// A bar that starts part-full; `color` 3 is green (mount feed).
#[must_use]
pub fn setup_gauge_range(object_id: i32, color: i32, current_ms: i32, max_ms: i32) -> Vec<u8> {
    opcodes::SETUP_GAUGE.ints(&[object_id, color, current_ms, max_ms])
}

/// Times are in whole seconds. The id sent is the shared reuse group if the
/// skill has one, else the skill id. Toggles and auras are left out.
#[must_use]
pub fn skill_cool_time(
    reuses: &data::model::components::skills::Reuses,
    now_tick: u64,
    skills: &data::skill_data::SkillData,
) -> Vec<u8> {
    let mut entries: Vec<(i32, i32, i32, i32)> = reuses
        .0
        .iter()
        .filter_map(|(&reuse_key, r)| {
            let remaining_ticks = r.until_tick.checked_sub(now_tick)?;
            if remaining_ticks == 0 {
                return None;
            }
            if skills
                .get(reuse_key, r.skill_level)
                .is_some_and(|s| s.not_broadcastable && s.reuse_key() == reuse_key)
            {
                return None;
            }
            Some((
                reuse_key,
                r.skill_level,
                r.total_ms / 1000,
                (remaining_ticks / 10).to_i32().max(1),
            ))
        })
        .collect();
    entries.sort_unstable_by_key(|e| e.0);
    let mut w = opcodes::SKILL_COOL_TIME.writer();
    w.write_i32(entries.len().to_i32());
    for (skill_id, level, total_secs, remaining_secs) in entries {
        w.write_i32(skill_id);
        w.write_i32(level);
        w.write_i32(total_secs);
        w.write_i32(remaining_secs);
    }
    w.into_bytes()
}

#[must_use]
pub fn acquire_skill_done() -> Vec<u8> {
    opcodes::ACQUIRE_SKILL_DONE.packet(&[])
}

/// Rows are `(skill_id, skill_level, get_level, level_up_sp,
/// required_item_count)`; only the count of required items is sent.
#[must_use]
pub fn ex_acquirable_skill_list_by_class(
    type_id: i16,
    skills: &[(i32, i32, i32, i64, u8)],
) -> Vec<u8> {
    let mut w = opcodes::EX_ACQUIRABLE_SKILL_LIST_BY_CLASS.writer();
    w.write_i16(type_id);
    w.write_i16(skills.len().to_i16());
    for &(id, level, get_level, sp, items) in skills {
        w.write_i32(id);
        w.write_short(level);
        w.write_short(level);
        w.write_byte(get_level);
        w.write_i64(sp);
        w.write_u8(items);
    }
    w.into_bytes()
}

/// Each required item goes out as `(99, item_id, count, 50)`.
#[must_use]
pub fn acquire_skill_info(
    skill_id: i32,
    skill_level: i32,
    sp_cost: i64,
    type_id: i32,
    items: &[(i32, i64)],
) -> Vec<u8> {
    let mut w = opcodes::ACQUIRE_SKILL_INFO.writer();
    w.write_fields(&[I32(skill_id), I32(skill_level), I64(sp_cost), I32(type_id)]);
    w.write_rows(items, |&(item_id, count)| {
        [I32(99), I32(item_id), I64(count), I32(50)]
    });
    w.into_bytes()
}

#[must_use]
pub fn ex_acquire_skill_info(
    skill_id: i32,
    skill_level: i32,
    sp_cost: i64,
    min_level: i32,
    dual_class_level: i32,
    items: &[(i32, i64)],
    removed: &[(i32, i32)],
) -> Vec<u8> {
    let mut w = opcodes::EX_ACQUIRE_SKILL_INFO.writer();
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.write_i64(sp_cost);
    w.write_short(min_level);
    w.write_short(dual_class_level);
    w.write_rows(items, |&(item_id, count)| [I32(item_id), I64(count)]);
    w.write_rows(removed, |&(id, level)| [I32(id), I32(level)]);
    w.into_bytes()
}

#[must_use]
pub fn ex_alchemy_skill_list(known: &[(i32, i32)]) -> Vec<u8> {
    const ALCHEMY_CUBE: i32 = 17943;
    let mut w = opcodes::EX_ALCHEMY_SKILL_LIST.writer();
    w.write_i32(known.len().to_i32() + 1);
    for &(id, level) in known.iter().chain(std::iter::once(&(ALCHEMY_CUBE, 1))) {
        w.write_i32(id);
        w.write_i32(level);
        w.write_i64(0);
        w.write_u8(u8::from(id != ALCHEMY_CUBE));
    }
    w.into_bytes()
}

/// `enable`: not on a subclass other than the dual class, and level 85 or
/// above.
#[must_use]
pub fn ex_acquire_ap_skill_list(
    enable: bool,
    reset_sp: i64,
    points: i32,
    used: i32,
    skills: &[(i32, i32)],
) -> Vec<u8> {
    let mut w = opcodes::EX_ACQUIRE_AP_SKILL_LIST.writer();
    w.write_i32(i32::from(enable));
    w.write_i64(reset_sp);
    w.write_i32(points);
    w.write_i32(used);
    w.write_rows(skills, |&(id, level)| [I32(id), I32(level)]);
    w.into_bytes()
}

#[must_use]
pub fn ex_ap_list_wnd(open: bool) -> Vec<u8> {
    let mut w = opcodes::EX.writer();
    w.write_i16(if open {
        opcodes::EX_SHOW_AP_LIST_WND
    } else {
        opcodes::EX_CLOSE_AP_LIST_WND
    });
    w.into_bytes()
}

#[must_use]
pub fn ex_spawn_emitter(npc_oid: i32, player_oid: i32) -> Vec<u8> {
    opcodes::EX_SPAWN_EMITTER.ints(&[npc_oid, player_oid, 0])
}

/// The wire order is next skill, current skill, then the alter time in seconds.
#[must_use]
pub fn ex_alter_skill_request(current_skill: i32, next_skill: i32, alter_time: i32) -> Vec<u8> {
    opcodes::EX_ALTER_SKILL_REQUEST.ints(&[next_skill, current_skill, alter_time])
}

#[must_use]
pub fn ex_use_shared_group_item(
    item_id: i32,
    group: i32,
    remaining_ms: i64,
    total_ms: i32,
) -> Vec<u8> {
    opcodes::EX_USE_SHARED_GROUP_ITEM.ints(&[
        item_id,
        group,
        (remaining_ms / 1000).to_i32(),
        total_ms / 1000,
    ])
}

/// All zeros once the potion is gone.
#[must_use]
pub fn short_buff_status_update(
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
    duration: i32,
) -> Vec<u8> {
    opcodes::SHORT_BUFF_STATUS_UPDATE.packet(&[
        I32(skill_id),
        Short(skill_level),
        Short(skill_sub_level),
        I32(duration),
    ])
}
