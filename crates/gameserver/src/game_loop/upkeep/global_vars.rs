use crate::game_loop::world::World;
use db::DbCommand;

pub(crate) const DAILY_TASK_RESET: &str = "DAILY_TASK_RESET";

pub(crate) fn get_i64(world: &World, name: &str, default: i64) -> i64 {
    world
        .global_vars
        .get(name)
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(default)
}

pub(crate) fn get_bool(world: &World, name: &str, default: bool) -> bool {
    world
        .global_vars
        .get(name)
        .map_or(default, |v| v.eq_ignore_ascii_case("true"))
}

pub(crate) fn remove(world: &mut World, name: &str) {
    if world.global_vars.remove(name).is_some() {
        let _ = world.db.send(DbCommand::DeleteGlobalVariable {
            var: name.to_string(),
        });
    }
}

pub(crate) fn set(world: &mut World, name: &str, value: &impl ToString) {
    let value = value.to_string();
    world.global_vars.insert(name.to_string(), value.clone());
    let _ = world.db.send(DbCommand::SaveGlobalVariable {
        var: name.to_string(),
        value,
    });
}
