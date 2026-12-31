use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::game_loop::world::World;
use data::model::ticks::ms_to_ticks;

const DAILY_RESET_PERIOD: u64 = 864_000;
/// 06:30 UTC, not server-local time.
const DAILY_RESET_MS_OF_DAY: i64 = (6 * 3600 + 30 * 60) * 1000;
/// UTC weekday with 0 = Sunday, so 3 is Wednesday.
const WEEKLY_VITALITY_WEEKDAY: i64 = 3;

fn is_weekly_reset_day(now: i64) -> bool {
    ((now / MILLIS_PER_DAY) + 4).rem_euclid(7) == WEEKLY_VITALITY_WEEKDAY
}

pub(crate) fn handle_daily_reset(world: &mut World) {
    run_reset(world, is_weekly_reset_day(commons::util::now_millis()));

    world
        .scheduler
        .schedule(world.tick + DAILY_RESET_PERIOD, ScheduledTask::DailyReset);
}

pub(crate) fn run_reset(world: &mut World, weekly: bool) {
    super::global_vars::set(
        world,
        super::global_vars::DAILY_TASK_RESET,
        &commons::util::now_millis(),
    );
    if weekly {
        clan_leader_apply(world);
    }
    crate::game_loop::character::vitality::reset_vitality(world, weekly);
    if weekly {
        crate::game_loop::clans::contribution::weekly_reset(world);
        crate::game_loop::clans::mission::weekly_reset(world);
    }
    reset_daily_skills(world);
    reset_daily_items(world);
    crate::game_loop::character::reco::reset_recommends(world);
    crate::game_loop::character::training_camp::on_daily_reset(world);
    reset_world_chat_points(world);
    reset_pc_lottery_ticket(world);
    reset_dandys_scroll(world);
    if is_first_of_month(commons::util::now_millis()) {
        crate::game_loop::events::ceremony_of_chaos::monthly_reset(world);
        forget_everywhere(
            world,
            crate::game_loop::events::ceremony_of_chaos::MARKS_VAR,
        );
    }
    super::birthday::check_birthdays(world);
}

const RESET_SKILLS: [i32; 2] = [2510, 22180];

/// This box is kept on use rather than destroyed.
pub(crate) const RESET_ITEMS: [i32; 1] = [47387];

/// The online stamp is under level 1's reuse key.
fn reset_daily_skills(world: &mut World) {
    let _ = world.db.send(db::DbCommand::ResetDailySkillReuse {
        skill_ids: RESET_SKILLS.to_vec(),
    });
    let keys: Vec<i32> = RESET_SKILLS
        .iter()
        .filter_map(|&id| crate::game_loop::skills::skill_by_id(world, id, 1))
        .map(|s| s.reuse_key())
        .collect();
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        crate::game_loop::olympiad::matches::clear_reuses(world, oid, &keys);
    }
}

fn reset_daily_items(world: &mut World) {
    use data::model::components::skills::ItemReuses;
    let _ = world.db.send(db::DbCommand::ResetDailyItemReuse {
        item_ids: RESET_ITEMS.to_vec(),
    });
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        let held: Vec<i32> = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&oid)
            .map_or_default(|inv| {
                inv.items()
                    .iter()
                    .filter(|i| RESET_ITEMS.contains(&i.item_id))
                    .map(|i| i.object_id)
                    .collect()
            });
        if held.is_empty() {
            continue;
        }
        if let Some(r) = world.objects.get_component_mut::<ItemReuses>(&oid) {
            for item_oid in &held {
                r.0.remove(item_oid);
            }
        }
        crate::game_loop::character::inventory::send_inventory_item_list(world, oid);
    }
}

/// The client says a new day starts at 18:30 but the reset runs at 06:30; both
/// are intended to stay.
fn reset_world_chat_points(world: &mut World) {
    if !world.cfg.general.world_chat_enabled {
        return;
    }

    let _ = world.db.send(db::DbCommand::ResetWorldChatPoints);

    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        crate::game_loop::helpers::set_player_var_int(
            world,
            oid,
            data::model::components::player::WORLD_CHAT_USED,
            0,
        );
        let left = crate::game_loop::social::chat::channels::world_chat_points_left(world, oid);
        crate::game_loop::helpers::send_to_player(
            world,
            oid,
            network::server_packets::ex_world_chat_cnt(left),
        );
    }
}

pub(crate) const USED_PC_LOTTERY_TICKET: &str = "USED_PC_LOTTERY_TICKET";
pub(crate) const GIVE_DANDI_SCROLL: &str = "GIVE_DANDI_SCROLL";

fn reset_pc_lottery_ticket(world: &mut World) {
    forget_everywhere(world, USED_PC_LOTTERY_TICKET);
}

fn reset_dandys_scroll(world: &mut World) {
    if world
        .long_time_events
        .is_event_period("DandysDragonWeapons")
    {
        forget_everywhere(world, GIVE_DANDI_SCROLL);
    }
}

fn is_first_of_month(now: i64) -> bool {
    commons::util::civil_from_days(now.div_euclid(MILLIS_PER_DAY)).2 == 1
}

fn forget_everywhere(world: &mut World, var: &str) {
    let _ = world
        .db
        .send(db::DbCommand::DeleteCharacterVariableEverywhere {
            var: var.to_string(),
        });
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        crate::game_loop::helpers::unset_player_var(world, oid, var);
    }
}

/// A nominee who is no longer a member keeps the pending stamp; the transfer
/// just does not happen.
fn clan_leader_apply(world: &mut World) {
    let pending: Vec<(i32, i32)> = world
        .clans
        .values()
        .filter(|c| c.new_leader_id != 0)
        .filter(|c| c.members.iter().any(|m| m.char_id == c.new_leader_id))
        .map(|c| (c.id, c.new_leader_id))
        .collect();
    let applied = pending.len();
    for (clan_id, new_leader) in pending {
        crate::game_loop::clans::force_new_leader(world, clan_id, new_leader);
    }
    if applied > 0 {
        tracing::info!("DailyResetManager: {applied} clan leader(s) have been updated.");
    }
}

pub(crate) fn schedule_initial_daily_reset(world: &mut World) {
    let now = commons::util::now_millis();
    let ms_of_day = now.rem_euclid(MILLIS_PER_DAY);
    let mut delay_ms = DAILY_RESET_MS_OF_DAY - ms_of_day;
    if delay_ms < 0 {
        delay_ms += MILLIS_PER_DAY;
    }
    let delay_ticks = ms_to_ticks(delay_ms);
    world
        .scheduler
        .schedule(world.tick + delay_ticks, ScheduledTask::DailyReset);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(SAVE_PERIOD_MS),
        ScheduledTask::DailyResetSave,
    );
}

const SAVE_PERIOD_MS: i64 = 1_800_000;

/// Saves the olympiad during the competition period; otherwise a crash loses
/// the noble points earned since boot.
pub(crate) fn handle_save(world: &mut World) {
    if world.olympiad.in_comp_period {
        crate::game_loop::olympiad::save_all(world);
        tracing::info!("Olympiad System: Data updated.");
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(SAVE_PERIOD_MS),
        ScheduledTask::DailyResetSave,
    );
}

/// Call after the boot loads (global variables, pending clan leaders) and
/// before the login link opens.
pub(crate) fn catch_up_at_boot(world: &mut World) {
    let now = commons::util::now_millis();
    let last = super::global_vars::get_i64(world, super::global_vars::DAILY_TASK_RESET, 0);
    if missed_reset(now, last) {
        tracing::info!("DailyResetManager: Daily task will run now.");
        run_reset(world, is_weekly_reset_day(now));
    }
}

fn missed_reset(now: i64, last_reset: i64) -> bool {
    let today_reset = now - now.rem_euclid(MILLIS_PER_DAY) + DAILY_RESET_MS_OF_DAY;
    now >= today_reset && last_reset <= today_reset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wednesday_is_the_weekly_reset_day() {
        assert!(is_weekly_reset_day(6 * MILLIS_PER_DAY));
        assert!(!is_weekly_reset_day(5 * MILLIS_PER_DAY));
        assert!(!is_weekly_reset_day(7 * MILLIS_PER_DAY));
        assert!(is_weekly_reset_day(19725 * MILLIS_PER_DAY));
        assert!(!is_weekly_reset_day(19726 * MILLIS_PER_DAY));
    }

    #[test]
    fn a_reset_missed_while_down_is_caught_up() {
        let day = 19725 * MILLIS_PER_DAY;
        let reset = day + DAILY_RESET_MS_OF_DAY;
        assert!(!missed_reset(reset - 1, 0), "before 06:30: wait for it");
        assert!(missed_reset(reset + 60_000, 0), "never reset: run now");
        assert!(
            missed_reset(reset + 60_000, reset - MILLIS_PER_DAY),
            "yesterday's stamp: run now"
        );
        assert!(
            !missed_reset(reset + 60_000, reset + 1_000),
            "already reset today"
        );
    }
}
