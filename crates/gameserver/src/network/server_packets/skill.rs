//! Skill-cast packets: magic-skill use/launch/cancel, the cast gauge, and the
//! reuse cooldown list.

use commons::network::PacketWriter;

use super::opcodes;
use crate::model::Player;

/// Port of `serverpackets/MagicSkillUse` (no `RequestActionUse` action id
/// yet). `casting_bar_id` is `SkillCastingType.NORMAL`'s client bar id (0).
/// `hit_time` is the client-displayed cast time (`_hitTime + _cancelTime`).
/// Self-casts pass the caster as `target`. `reuse_group` is the skill's
/// `reuseDelayGroup` — -1 when ungrouped (the client greys *every* icon on 0,
/// Java's constructor default is -1).
///
/// `ground` is the caster's `getCurrentSkillWorldPosition()` (the
/// `GroundSkillTarget` component). Java's constructor reads it for every
/// player caster, whatever the skill: the field is never cleared, so once a
/// player has aimed a ground skill every later `MagicSkillUse` of theirs
/// carries that point.
#[allow(clippy::too_many_arguments)]
pub fn magic_skill_use(
    caster: &Player,
    caster_pos: &crate::model::components::space::Position,
    target: (i32, i32, i32, i32), // (object_id, x, y, z) — player or NPC
    ground: Option<(i32, i32, i32)>,
    skill_id: i32,
    skill_level: i32,
    hit_time: i32,
    reuse_group: i32,
    reuse_delay: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::MAGIC_SKILL_USE);
    w.write_i32(0); // casting bar: NORMAL
    w.write_i32(caster.object_id);
    w.write_i32(target.0);
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.write_i32(hit_time);
    w.write_i32(reuse_group);
    w.write_i32(reuse_delay);
    w.write_i32(caster_pos.x);
    w.write_i32(caster_pos.y);
    w.write_i32(caster_pos.z);
    w.write_i16(0); // isGroundTargetSkill ? 65535 : 0
    match ground {
        None => w.write_i16(0),
        Some((x, y, z)) => {
            w.write_i16(1);
            w.write_i32(x);
            w.write_i32(y);
            w.write_i32(z);
        }
    }
    w.write_i32(target.1);
    w.write_i32(target.2);
    w.write_i32(target.3);
    w.write_i32(0); // actionId used
    w.write_i32(0); // actionId
    w.into_bytes()
}

/// Port of `serverpackets/MagicSkillLaunched`: the launch flourish, broadcast
/// with the resolved target list (`SkillCaster._targets`).
pub fn magic_skill_launched(
    caster_object_id: i32,
    skill_id: i32,
    skill_level: i32,
    targets: &[i32],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::MAGIC_SKILL_LAUNCHED);
    w.write_i32(0); // casting bar: NORMAL
    w.write_i32(caster_object_id);
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.write_i32(targets.len() as i32);
    for &t in targets {
        w.write_i32(t);
    }
    w.into_bytes()
}

/// Port of `serverpackets/MagicSkillCanceled` — stops the cast animation
/// client-side. Broadcast (self included) by `stopCasting(aborted == true)`;
/// never sent on a quiet stop (finish-phase failures, natural end).
pub fn magic_skill_canceld(object_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::MAGIC_SKILL_CANCELED);
    w.write_i32(object_id);
    w.into_bytes()
}

/// Port of `serverpackets/SetupGauge` (the cast-bar packet). `color`: 0 = blue.
pub fn setup_gauge(object_id: i32, color: i32, time_ms: i32) -> Vec<u8> {
    setup_gauge_range(object_id, color, time_ms, time_ms)
}

/// `SetupGauge(objectId, color, currentTime, maxTime)` — the four-argument form,
/// for a bar that starts part-full (the mount's feed gauge, `color` 3 = green).
pub fn setup_gauge_range(object_id: i32, color: i32, current_ms: i32, max_ms: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SETUP_GAUGE);
    w.write_i32(object_id);
    w.write_i32(color);
    w.write_i32(current_ms);
    w.write_i32(max_ms);
    w.into_bytes()
}

/// Port of `serverpackets/SkillCoolTime`: every skill still on reuse
/// (`Player.reuses` entries with time remaining), total and remaining in
/// whole seconds. The id written is the map key — the shared reuse group when
/// the skill has one, else the skill id (Java writes
/// `sharedReuseGroup > 0 ? group : skillId`). Sent on enter-world and on
/// `RequestSkillCoolTime`.
///
/// Java leaves out a skill whose operate type `isNotBroadcastable()` (the
/// toggles and auras: T, TG, AU, A5, A6). The map keeps only the key, so the
/// skill is found by `(key, level)`; a key that is a shared group resolves to
/// no such skill and stays in.
pub fn skill_cool_time(
    reuses: &crate::model::components::skills::Reuses,
    now_tick: u64,
    skills: &crate::data::skill_data::SkillData,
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
                // `Math.max(1, remaining / 1000)`: a reuse with under a
                // second left still shows one.
                ((remaining_ticks / 10) as i32).max(1),
            ))
        })
        .collect();
    // A stable order for the same map (Java's is its own map's).
    entries.sort_unstable_by_key(|e| e.0);
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SKILL_COOL_TIME);
    w.write_i32(entries.len() as i32);
    for (skill_id, level, total_secs, remaining_secs) in entries {
        w.write_i32(skill_id);
        w.write_i32(level);
        w.write_i32(total_secs);
        w.write_i32(remaining_secs);
    }
    w.into_bytes()
}

/// Port of `serverpackets/AcquireSkillDone` — no body.
pub fn acquire_skill_done() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::ACQUIRE_SKILL_DONE);
    w.into_bytes()
}

/// Port of `serverpackets/ExAcquirableSkillListByClass` — the learnable-skill
/// window for the non-class trees. Rows are `(skill_id, skill_level,
/// get_level, level_up_sp, required_item_count)`; Java writes only the count
/// of the required items, never the items. The SUBPLEDGE trailer (a short per
/// row) is not written: nothing here sends a squad list.
pub fn ex_acquirable_skill_list_by_class(
    type_id: i16,
    skills: &[(i32, i32, i32, i64, u8)],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ACQUIRABLE_SKILL_LIST_BY_CLASS);
    w.write_i16(type_id);
    w.write_i16(skills.len() as i16);
    for &(id, level, get_level, sp, items) in skills {
        w.write_i32(id);
        w.write_i16(level as i16);
        w.write_i16(level as i16);
        w.write_u8(get_level as u8);
        w.write_i64(sp);
        w.write_u8(items);
    }
    w.into_bytes()
}

/// Port of `serverpackets/AcquireSkillInfo` — the cost detail the client asks
/// for (`RequestAcquireSkillInfo`) before confirming a learn: SP (or, for
/// pledge skills, the clan-reputation price) and the required items, each as
/// `(99, item_id, count, 50)`.
pub fn acquire_skill_info(
    skill_id: i32,
    skill_level: i32,
    sp_cost: i64,
    type_id: i32,
    items: &[(i32, i64)],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::ACQUIRE_SKILL_INFO);
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.write_i64(sp_cost);
    w.write_i32(type_id);
    w.write_i32(items.len() as i32);
    for &(item_id, count) in items {
        w.write_i32(99);
        w.write_i32(item_id);
        w.write_i64(count);
        w.write_i32(50);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExAcquireSkillInfo` — the class-skill cost detail:
/// SP, minimum level, dual-class level, required items, and the known skills
/// the learn removes.
pub fn ex_acquire_skill_info(
    skill_id: i32,
    skill_level: i32,
    sp_cost: i64,
    min_level: i32,
    dual_class_level: i32,
    items: &[(i32, i64)],
    removed: &[(i32, i32)],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ACQUIRE_SKILL_INFO);
    w.write_i32(skill_id);
    w.write_i32(skill_level);
    w.write_i64(sp_cost);
    w.write_i16(min_level as i16);
    w.write_i16(dual_class_level as i16);
    w.write_i32(items.len() as i32);
    for &(item_id, count) in items {
        w.write_i32(item_id);
        w.write_i64(count);
    }
    w.write_i32(removed.len() as i32);
    for &(id, level) in removed {
        w.write_i32(id);
        w.write_i32(level);
    }
    w.into_bytes()
}

/// Port of `serverpackets/ExAlchemySkillList`: the alchemy skills known, then
/// the Alchemy Cube (17943), the one entry flagged invisible.
pub fn ex_alchemy_skill_list(known: &[(i32, i32)]) -> Vec<u8> {
    const ALCHEMY_CUBE: i32 = 17943;
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ALCHEMY_SKILL_LIST);
    w.write_i32(known.len() as i32 + 1);
    for &(id, level) in known.iter().chain(std::iter::once(&(ALCHEMY_CUBE, 1))) {
        w.write_i32(id);
        w.write_i32(level);
        w.write_i64(0);
        w.write_u8((id != ALCHEMY_CUBE) as u8);
    }
    w.into_bytes()
}

/// `ExAcquireAPSkillList`: the ability window's state. `enable` is
/// `(!isSubClassActive() || isDualClassActive()) && level >= 85`; `skills`
/// the ability-tree entries known at exactly their level.
pub fn ex_acquire_ap_skill_list(
    enable: bool,
    reset_sp: i64,
    points: i32,
    used: i32,
    skills: &[(i32, i32)],
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ACQUIRE_AP_SKILL_LIST);
    w.write_i32(enable as i32);
    w.write_i64(reset_sp);
    w.write_i32(points);
    w.write_i32(used);
    w.write_i32(skills.len() as i32);
    for &(id, level) in skills {
        w.write_i32(id);
        w.write_i32(level);
    }
    w.into_bytes()
}

/// `ExShowAPListWnd` / `ExCloseAPListWnd`: open or close the ability window.
pub fn ex_ap_list_wnd(open: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(if open {
        opcodes::EX_SHOW_AP_LIST_WND
    } else {
        opcodes::EX_CLOSE_AP_LIST_WND
    });
    w.into_bytes()
}

/// Port of `serverpackets/ExSpawnEmitter` — the soul flying from `npc_oid` to
/// `player_oid` when `SoulEating` absorbs one.
pub fn ex_spawn_emitter(npc_oid: i32, player_oid: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_SPAWN_EMITTER);
    w.write_i32(npc_oid);
    w.write_i32(player_oid);
    w.write_i32(0);
    w.into_bytes()
}

/// Port of `serverpackets/ExAlterSkillRequest`: next skill, current skill,
/// alter time in seconds.
pub fn ex_alter_skill_request(current_skill: i32, next_skill: i32, alter_time: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_ALTER_SKILL_REQUEST);
    w.write_i32(next_skill);
    w.write_i32(current_skill);
    w.write_i32(alter_time);
    w.into_bytes()
}

/// `ExUseSharedGroupItem`: grey out a shared reuse group's items for
/// `remaining_ms` of `total_ms`. Java sends whole seconds.
pub fn ex_use_shared_group_item(
    item_id: i32,
    group: i32,
    remaining_ms: i64,
    total_ms: i32,
) -> Vec<u8> {
    let mut w = super::ex(opcodes::EX_USE_SHARED_GROUP_ITEM);
    w.write_i32(item_id);
    w.write_i32(group);
    w.write_i32((remaining_ms / 1000) as i32);
    w.write_i32(total_ms / 1000);
    w.into_bytes()
}

/// `ShortBuffStatusUpdate` (0xFA): the healing potion in the short-buff slot,
/// or all zeros (`RESET_SHORT_BUFF`) once it is gone.
pub fn short_buff_status_update(
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
    duration: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::SHORT_BUFF_STATUS_UPDATE);
    w.write_i32(skill_id);
    w.write_i16(skill_level as i16);
    w.write_i16(skill_sub_level as i16);
    w.write_i32(duration);
    w.into_bytes()
}
