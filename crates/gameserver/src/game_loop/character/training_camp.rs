//! What is left of the Royal Training Camp on Essence (`Player`'s
//! `TrainingHolder` methods, `NotifyTrainingRoomEnd` and
//! `DailyResetManager.resetTrainingCamp`).
//!
//! Nothing on this dist enters the camp: no script stores a
//! `TrainingHolder` or sends `ExTrainingZone_Admission`. The account
//! variable `TRAINING_CAMP` (`objectId;classIndex;level;start;end`) is read
//! where Java reads it, so a row left by another server still counts.
//!
//! Java quirks kept:
//! - `isInTraingCamp` is true only for an end time still ahead, so a
//!   training under way (end time -1) is not "in the camp", and it checks
//!   neither the character nor the class: the account's row counts for
//!   every character on it.
//!
//! Not kept: Java's `parseInt` throws on a malformed row; here it reads as
//! no row. `NotifyTrainingRoomEnd` teleports to Java's shared last
//! location, which the port does not keep (each feature keeps its own
//! return point); here the player stays where they are.

use crate::game_loop::World;
use crate::game_loop::helpers;
use crate::model::components::player::AccountVariables;
use crate::network::server_packets as sp;

/// `Player.TRAINING_CAMP_VAR`.
pub(crate) const TRAINING_CAMP: &str = "TRAINING_CAMP";
/// `Player.TRAINING_CAMP_DURATION`.
pub(crate) const TRAINING_CAMP_DURATION: &str = "TRAINING_CAMP_DURATION";

/// Java `TrainingHolder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TrainingHolder {
    pub object_id: i32,
    pub class_index: i32,
    pub level: i32,
    pub start_time: i64,
    /// -1 while training.
    pub end_time: i64,
}

impl TrainingHolder {
    fn parse(s: &str) -> Option<Self> {
        let mut parts = s.split(';');
        let mut next = || parts.next();
        Some(Self {
            object_id: next()?.parse().ok()?,
            class_index: next()?.parse().ok()?,
            level: next()?.parse().ok()?,
            start_time: next()?.parse().ok()?,
            end_time: next()?.parse().ok()?,
        })
    }

    fn format(&self) -> String {
        format!(
            "{};{};{};{};{}",
            self.object_id, self.class_index, self.level, self.start_time, self.end_time
        )
    }
}

/// `getTraingCampInfo()`.
pub(crate) fn holder_of(world: &World, oid: i32) -> Option<TrainingHolder> {
    world
        .objects
        .get_component::<AccountVariables>(&oid)
        .and_then(|v| v.0.get(TRAINING_CAMP))
        .and_then(|s| TrainingHolder::parse(s))
}

/// `setTraingCampInfo(holder)`, written through.
fn set_holder(world: &mut World, oid: i32, holder: &TrainingHolder) {
    let Some(account) = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| p.account.clone())
    else {
        return;
    };
    let value = holder.format();
    if let Some(vars) = world.objects.get_component_mut::<AccountVariables>(&oid) {
        vars.0.insert(TRAINING_CAMP.to_string(), value.clone());
    }
    let _ = world.db.send(crate::db::DbCommand::StoreAccountVar {
        account_name: account,
        var: TRAINING_CAMP.to_string(),
        value,
    });
}

/// `isInTraingCamp()`.
pub(crate) fn is_in_training_camp(world: &World, oid: i32) -> bool {
    holder_of(world, oid).is_some_and(|h| h.end_time > commons::util::now_millis())
}

/// `NotifyTrainingRoomEnd` (0xD0:0xF5): a training under way ends now, the
/// player is freed and told they left.
pub(crate) fn handle_room_end(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(mut holder) = holder_of(world, oid) else {
        return;
    };
    if holder.end_time != -1 {
        return;
    }
    holder.end_time = commons::util::now_millis();
    set_holder(world, oid, &holder);
    // `enableAllSkills()`, `setInvul(false)`, `setInvisible(false)`,
    // `setImmobilized(false)`.
    use crate::model::components::combat::{Immobilized, SkillsDisabled};
    world.objects.remove_component::<SkillsDisabled>(&oid);
    helpers::update_admin_flags(world, oid, |f| f.invul = false);
    crate::game_loop::space::visibility::set_invisible(world, oid, false);
    world.objects.remove_component::<Immobilized>(&oid);
    helpers::send_to_client(world, client_id, sp::ex_training_zone_leaving());
    // Java stores the holder twice, the same end time both times.
    set_holder(world, oid, &holder);
}

/// `DailyResetManager.resetTrainingCamp`: with the camp on, every
/// account's duration goes.
pub(crate) fn on_daily_reset(world: &mut World) {
    if !world.cfg.training_camp.enabled {
        return;
    }
    let _ = world.db.send(crate::db::DbCommand::DeleteAccountVarForAll {
        var: TRAINING_CAMP_DURATION.to_string(),
    });
    let players: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .collect();
    for oid in players {
        helpers::unset_account_var(world, oid, TRAINING_CAMP_DURATION);
    }
}
