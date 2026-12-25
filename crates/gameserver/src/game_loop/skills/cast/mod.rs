//! The casting pipeline: `RequestMagicSkillUse` validation, target
//! resolution, and the three scheduled phases (launch → finish → cool-down
//! end), plus cast aborts.

mod abort;
mod channeling;
mod consequences;
mod fly;
mod lifecycle;
mod request;
mod reuse;
mod start;
pub(crate) mod target;
pub(crate) mod trigger;

pub(crate) use abort::{
    abort_all_skill_casters, abort_cast, abort_cast_aimed_at, abort_cast_when_untargeted,
    break_cast, known_skill_level, set_cast_item_potion, set_cast_trigger_item,
};
pub(crate) use channeling::buff_level;
pub(crate) use channeling::{handle_channeling_tick, stop_channelizing};
#[cfg(test)]
pub(crate) use consequences::apply_bad_skill_aggro_for_test;
pub(crate) use consequences::caster_has_player;
use consequences::{apply_cast_consequences, calc_buff_debuff_reflection, matchup_effects};
use lifecycle::live_cast_skill;
#[cfg(test)]
pub(crate) use lifecycle::resume_action_after_cast_for_test;
pub(crate) use lifecycle::{
    activate_on_target, apply_self_effects, handle_cast_end, handle_skill_finish,
    handle_skill_launch,
};
#[cfg(test)]
pub(crate) use lifecycle::{skill_see_react, skill_see_scan};
pub(crate) use request::{
    do_cast, handle_cast_task, handle_request_magic_skill_use,
    handle_request_magic_skill_use_ground, karma_forbids_teleport, op_exist_npc_around,
    refused_on_air_ship, refused_on_event, skill_world_position, use_magic, use_magic_on,
};
pub(crate) use reuse::{
    add_time_stamp, check_skill_reuse, disable_known_skills, disable_skill, enable_known_skills,
    has_skill_reuse, is_reuse_locked, is_skill_disabled, reuse_skill_by_id, set_skill_reuse,
};
pub(crate) use start::{begin_cast, start_casting, stop_casting};
pub(crate) use target::{
    in_cast_range, is_artefact, resolve_cast_target, resolve_handler_target, target_state,
};
pub(crate) use trigger::{trigger_cast, trigger_cast_at_own_target};
// A deliberate one-function test seam, not path plumbing: `consequences` is the
// only module here imported with a *private* glob (`use consequences::*` below),
// because the cast pipeline's consequence half is internal. The shim on the
// other end is `#[cfg(test)]` too, which is what forces the cfg here.
