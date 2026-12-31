//! Recruiter (4378), `ai/others/TrainingCamp`: enter the Royal Training
//! Camp, check the training done, and turn it into exp and sp. The state the
//! camp keeps is in [`crate::game_loop::character::training_camp`].
//!
//! Java bug fixed (F120): the `finish` timer went through `onEvent`, whose
//! entry checks run first, so a trainee who no longer passed them (a party
//! joined, a servitor out) was never let out when the time ran out. The port
//! ends the training without the entry checks.

use crate::game_loop::character::training_camp::{
    self as camp, TrainingHolder, admission, exp_gained, holder_of, sp_gained,
};
use crate::game_loop::helpers;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;
use network::server_packets::sm_ids;

const RECRUITER: i32 = 4378;

pub struct TrainingCamp;

/// `checkConditions(player)`.
fn check_conditions(ctx: &mut QuestCtx) -> bool {
    let world = &*ctx.world;
    let oid = ctx.player;
    let cfg = &world.cfg.training_camp;
    let Some(p) = world.objects.get_component::<data::model::Player>(&oid) else {
        return false;
    };
    let (level, transformed, cursed, reputation, on_event) = (
        p.level,
        p.transform_id != 0,
        p.cursed_weapon_equipped_id != 0,
        p.reputation,
        p.is_registered_on_event(),
    );
    if level <= cfg.min_level {
        ctx.send_sm_int(sm_ids::LV_S1_OR_ABOVE, cfg.min_level);
        return false;
    }
    if level >= cfg.max_level {
        ctx.send_sm_int(sm_ids::LV_S1_OR_BELOW, cfg.max_level);
        return false;
    }
    // `isFlyingMounted()` is a flying transformation, so `isTransformed()`
    // covers both.
    if transformed {
        ctx.send_sm(
            sm_ids::YOU_CANNOT_ENTER_THE_TRAINING_CAMP_WITH_A_MOUNT_OR_IN_A_TRANSFORMED_STATE,
        );
        return false;
    }
    if holder_of(world, oid).is_some_and(|h| h.object_id != oid) {
        ctx.send_sm(sm_ids::ONLY_ONE_CHARACTER_PER_ACCOUNT_MAY_ENTER_AT_ANY_TIME);
        return false;
    }
    if ctx.is_in_party() {
        ctx.send_sm(
            sm_ids::YOU_CANNOT_ENTER_THE_TRAINING_CAMP_WHILE_IN_A_PARTY_OR_USING_THE_AUTOMATIC_REPLACEMENT_SYSTEM,
        );
        return false;
    }
    let world = &*ctx.world;
    !(cursed
        || reputation < 0
        || crate::game_loop::combat::duel::is_in_duel(world, oid)
        || crate::game_loop::olympiad::matches::in_match(world, oid)
        || world.olympiad.is_registered(oid)
        || on_event
        || crate::game_loop::events::block_checker::arena_of(world, oid).is_some()
        || helpers::instance_of(world, oid) > 0
        || crate::game_loop::combat::pvp::is_in_siege(world, oid)
        || crate::game_loop::combat::pvp::active_siege_residence(world, oid).is_some()
        || crate::game_loop::activities::fishing::is_fishing(world, oid)
        || !crate::game_loop::servitor::servitors_of(world, oid).is_empty())
}

fn may_enter(ctx: &QuestCtx) -> bool {
    crate::game_loop::admin::premium::has_premium_status(ctx.world, ctx.player)
        || !ctx.world.cfg.training_camp.premium_only
}

fn enter(ctx: &mut QuestCtx) -> Option<String> {
    let oid = ctx.player;
    let max = ctx.world.cfg.training_camp.max_duration;
    let spent = camp::duration(ctx.world, oid);
    if spent >= max {
        ctx.send_sm(sm_ids::YOU_HAVE_COMPLETED_THE_DAY_S_TRAINING);
        return None;
    }
    if !may_enter(ctx) {
        return Some("4378-01.htm".to_string());
    }
    let holder = holder_of(ctx.world, oid).filter(|h| h.training_minutes(max) >= 1);
    if holder.is_some() {
        return Some("4378-06.htm".to_string());
    }
    let remaining = max - spent;
    camp::start(ctx.world, oid, remaining);
    ctx.start_quest_timer("finish", (remaining * 1000).to_u64());
    None
}

/// The holder of this character's own training, if any.
fn own_holder(ctx: &QuestCtx) -> Option<TrainingHolder> {
    holder_of(ctx.world, ctx.player).filter(|h| h.object_id == ctx.player)
}

fn same_class(ctx: &QuestCtx, holder: &TrainingHolder) -> bool {
    ctx.world
        .objects
        .get_component::<data::model::Player>(&ctx.player)
        .is_some_and(|p| p.class_index == holder.class_index)
}

/// `4378-04.htm`: the training so far.
fn report(ctx: &mut QuestCtx) -> Option<String> {
    let Some(holder) = own_holder(ctx) else {
        return Some("4378-05.htm".to_string());
    };
    if !same_class(ctx, &holder) {
        ctx.send_sm(
            sm_ids::YOU_CAN_ONLY_BE_REWARDED_AS_THE_CLASS_IN_WHICH_YOU_ENTERED_THE_TRAINING_CAMP,
        );
        return None;
    }
    let minutes = holder
        .training_minutes(ctx.world.cfg.training_camp.max_duration)
        .max(0);
    if minutes <= 0 {
        ctx.send_sm(
            sm_ids::YOU_CANNOT_RECEIVE_REWARDS_FOR_TRAINING_IF_YOU_HAVE_TRAINED_FOR_LESS_THAN_1_MIN,
        );
        return None;
    }
    let exp = exp_gained(ctx.world, holder.level, minutes);
    let sp = sp_gained(ctx.world, exp);
    Some(
        ctx.get_htm("4378-04.htm")
            .replace("%training_level%", &holder.level.to_string())
            .replace("%training_time%", &minutes.to_string())
            .replace("%training_exp%", &exp.to_string())
            .replace("%training_sp%", &sp.to_string()),
    )
}

/// `calculate`: pay the training out and close it.
fn calculate(ctx: &mut QuestCtx) {
    let Some(holder) = own_holder(ctx) else {
        return;
    };
    if !same_class(ctx, &holder) {
        ctx.send_sm(
            sm_ids::YOU_CAN_ONLY_BE_REWARDED_AS_THE_CLASS_IN_WHICH_YOU_ENTERED_THE_TRAINING_CAMP,
        );
        return;
    }
    let oid = ctx.player;
    let max = ctx.world.cfg.training_camp.max_duration;
    let minutes = holder.training_minutes(max);
    if minutes > 0 {
        ctx.send_sm(sm_ids::CALCULATING_XP_AND_SP_OBTAINED_FROM_TRAINING);
        let exp = exp_gained(ctx.world, holder.level, minutes);
        let sp = sp_gained(ctx.world, exp);
        camp::pay(ctx.world, oid, exp, sp);
    } else {
        ctx.send_sm(
            sm_ids::YOU_CANNOT_RECEIVE_REWARDS_FOR_TRAINING_IF_YOU_HAVE_TRAINED_FOR_LESS_THAN_1_MIN,
        );
    }
    let spent = camp::duration(ctx.world, oid);
    camp::set_duration(ctx.world, oid, spent + holder.training_secs(max));
    camp::remove_holder(ctx.world, oid);
}

/// `finish`: the time is up.
fn finish(ctx: &mut QuestCtx) {
    if let Some(holder) = own_holder(ctx) {
        camp::release(ctx.world, ctx.player, holder);
    }
}

impl QuestScript for TrainingCamp {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TrainingCamp"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/TrainingCamp"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RECRUITER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RECRUITER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[RECRUITER]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("4378.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.world.cfg.training_camp.enabled || !check_conditions(ctx) {
            return None;
        }
        match event {
            "4378.htm" | "4378-02.htm" => Some(event.to_string()),
            "info" => Some(
                if may_enter(ctx) {
                    "4378-02.htm"
                } else {
                    "4378-07.htm"
                }
                .to_string(),
            ),
            "enter" => enter(ctx),
            "4378-04.htm" => report(ctx),
            "calculate" => {
                calculate(ctx);
                None
            }
            "finish" => {
                finish(ctx);
                None
            }
            _ => None,
        }
    }

    /// F120: the time running out ends the training whatever the entry
    /// checks say.
    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        if name == "finish" {
            finish(ctx);
        }
    }

    /// `onPlayerLogin`: a training still under way resumes where the
    /// character logged in, or ends if the day's time ran out meanwhile.
    fn on_login(&self, ctx: &mut QuestCtx) {
        let oid = ctx.player;
        let Some(mut holder) = holder_of(ctx.world, oid) else {
            return;
        };
        if !camp::is_valid(ctx.world, oid, &holder) || !holder.is_training() {
            return;
        }
        let elapsed = holder.elapsed_secs(commons::util::now_millis());
        let remaining = ctx.world.cfg.training_camp.max_duration - camp::duration(ctx.world, oid);
        if elapsed < remaining {
            camp::hold(ctx.world, oid);
            let left = remaining - elapsed;
            let pkt = admission(ctx.world, holder.level, elapsed / 60, left);
            helpers::send_to_player(ctx.world, oid, pkt);
            ctx.start_quest_timer_on("finish", (left * 1000).to_u64(), 0);
        } else {
            holder.end_time = holder.start_time + remaining * 1000;
            camp::set_holder(ctx.world, oid, &holder);
            ctx.send_sm(sm_ids::YOU_HAVE_COMPLETED_THE_DAY_S_TRAINING);
        }
    }
}
