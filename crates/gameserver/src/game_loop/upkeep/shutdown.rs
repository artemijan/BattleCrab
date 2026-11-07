//! `Shutdown`'s countdown and `PrecautionaryRestartManager`.
//!
//! Java keeps the countdown's mode, seconds left and "finished" flag in
//! static fields that every countdown thread shares, and the port keeps
//! them in one [`ShutdownState`]. A countdown is a thread stepping once a
//! second ([`ScheduledTask::ServerShutdownTick`]):
//! - It sends "The server will be shut down in $s1 sec." at the marks.
//! - It sets the login server status `DOWN` once 60 s or less are left.
//! - It counts the shared seconds down. At zero it stops the server.
//! - Once the mode is `ABORT`, it restores the status (`GM_ONLY` or `AUTO`
//!   when it was `DOWN`) and then sets `AUTO` regardless.
//!
//! Kept from Java, where the fields are static:
//! - Starting a countdown while one runs does not stop the first. Both
//!   threads step the same seconds, so the count runs twice as fast and
//!   both send the marks they see.
//! - `abort` sets the mode to `ABORT` before announcing it, so players read
//!   "Server aborts aborting and continues normal operation!".
//! - `abort` announces whenever a countdown was ever started, even long
//!   after it was aborted. Once a countdown has finished it refuses, with
//!   only a log line.
//! - The countdown threads notice an abort at their next step, up to a
//!   second later.
//!
//! `PrecautionaryRestartManager` (`PrecautionaryRestartEnabled`, off on
//! this dist) checks every `PrecautionaryRestartDelay` seconds. If the
//! machine's CPU load, or the process's memory, is over
//! `PrecautionaryRestartPercentage`, and nothing keeps the server busy, it
//! announces "Server will restart in 10 minutes." and starts a 600 s
//! restart. Busy means a castle or fort siege running, or an online player
//! in an olympiad match, on an event, in an instance, or targeting a raid
//! or grand boss.
//!
//! The JVM figures have stand-ins:
//! - The CPU load is `/proc/stat`'s busy share since the last check
//!   (`OperatingSystemMXBean`'s `SystemCpuLoad`). It reads 0 where there is
//!   no `/proc`, as Java's does when the bean has no value.
//! - The memory is the process's resident set against the machine's memory
//!   (Java uses the heap against `-Xmx`).

use crate::loginlink::{LoginLinkCommand, status};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

const GM_SHUTDOWN: i32 = 1;
const GM_RESTART: i32 = 2;
const ABORT: i32 = 3;
const MODE_TEXT: [&str; 4] = ["SIGTERM", "shutting down", "restarting", "aborting"];

/// `Shutdown`'s countdown marks, in seconds.
const MARKS: [i32; 16] = [
    540, 480, 420, 360, 300, 240, 180, 120, 60, 30, 10, 5, 4, 3, 2, 1,
];

/// `Shutdown`'s and `PrecautionaryRestartManager`'s static fields.
#[derive(Debug, Default)]
pub struct ShutdownState {
    /// `_shutdownMode`: `SIGTERM` (0) until a countdown starts.
    pub mode: i32,
    /// `_secondsShut`.
    pub seconds: i32,
    /// `_countdownFinished`.
    pub finished: bool,
    /// `_counterInstance != null`: a countdown was ever started.
    pub started: bool,
    /// The running countdown threads' ids.
    pub threads: Vec<u32>,
    pub next_thread: u32,
    /// `PrecautionaryRestartManager._restarting`.
    pub precautionary_restarting: bool,
    /// The last `/proc/stat` sample, `(busy, total)` jiffies.
    pub cpu_sample: Option<(u64, u64)>,
    /// `ServerRestartManager.nextRestartTime`, `None` for Java's "unknown".
    pub next_restart_time: Option<String>,
}

impl ShutdownState {
    /// A countdown thread is running.
    pub fn counting(&self) -> bool {
        !self.threads.is_empty()
    }
}

/// `LoginServerThread.setServerStatus`.
pub(crate) fn set_server_status(world: &mut World, value: i32) {
    world.login.server_status = value;
    let _ = world.login.link.send(LoginLinkCommand::ServerStatus {
        attrs: vec![(status::SERVER_LIST_STATUS, value)],
    });
}

/// `Shutdown.sendServerQuit`.
fn send_server_quit(world: &World, seconds: i32) {
    use crate::network::server_packets::{self as sp, SmParam, sm_ids};
    world.broadcast_to_all_online(&sp::system_message_with(
        sm_ids::THE_SERVER_WILL_BE_SHUT_DOWN_IN_S1_SEC_PLEASE_FIND_A_SAFE_PLACE_TO_LOG_OUT,
        &[SmParam::Int(seconds)],
    ));
}

/// `Shutdown.startShutdown(player, seconds, restart)`; `gm` is the GM's
/// name and id for the log, `None` for the scheduled and precautionary
/// restarts.
pub(crate) fn start(world: &mut World, gm: Option<(&str, i32)>, seconds: i32, restart: bool) {
    let st = &mut world.shutdown;
    st.mode = if restart { GM_RESTART } else { GM_SHUTDOWN };
    match gm {
        Some((name, oid)) => tracing::warn!(
            "GM: {name}({oid}) issued shutdown command. {} in {seconds} seconds!",
            MODE_TEXT[st.mode as usize]
        ),
        None => tracing::warn!(
            "Server scheduled restart issued shutdown command. {} in {seconds} seconds!",
            if restart { "Restart" } else { "Shutdown" }
        ),
    }
    if !MARKS.contains(&seconds) {
        send_server_quit(world, seconds);
    }
    if world.cfg.server.precautionary_restart_enabled {
        world.shutdown.precautionary_restarting = true;
    }
    // `new Shutdown(seconds, restart)`; the old `_counterInstance.abort()`
    // is undone by this constructor before the old thread can see it.
    let st = &mut world.shutdown;
    st.seconds = seconds.max(0);
    st.mode = if restart { GM_RESTART } else { GM_SHUTDOWN };
    st.started = true;
    let id = st.next_thread;
    st.next_thread = st.next_thread.wrapping_add(1);
    if st.finished {
        // `run()` returns at once.
        return;
    }
    st.threads.push(id);
    step(world, id);
}

/// `Shutdown.abort(player)`.
pub(crate) fn abort(world: &mut World, gm: Option<(&str, i32)>) {
    let who = gm.map_or(String::new(), |(name, oid)| format!("{name}({oid}) "));
    if world.shutdown.finished {
        tracing::warn!("GM: {who}shutdown ABORT failed because countdown has finished.");
        return;
    }
    tracing::warn!(
        "GM: {who}issued shutdown ABORT. {} has been stopped!",
        MODE_TEXT[world.shutdown.mode as usize]
    );
    if !world.shutdown.started {
        return;
    }
    world.shutdown.mode = ABORT;
    if world.cfg.server.precautionary_restart_enabled {
        world.shutdown.precautionary_restarting = false;
    }
    crate::game_loop::helpers::announce_to_all_online(
        world,
        &format!(
            "Server aborts {} and continues normal operation!",
            MODE_TEXT[ABORT as usize]
        ),
    );
}

/// One second of a countdown thread (`Shutdown.countdown`, then the tail of
/// `run`).
pub(crate) fn step(world: &mut World, id: u32) {
    if !world.shutdown.threads.contains(&id) {
        return;
    }
    if world.shutdown.seconds > 0 {
        if world.shutdown.mode == ABORT {
            if world.login.server_status == status::STATUS_DOWN {
                let restored = if world.cfg.general.server_gm_only {
                    status::STATUS_GM_ONLY
                } else {
                    status::STATUS_AUTO
                };
                set_server_status(world, restored);
            }
            end_thread(world, id);
            return;
        }
        let seconds = world.shutdown.seconds;
        if MARKS.contains(&seconds) {
            send_server_quit(world, seconds);
        }
        if seconds <= 60 && world.login.server_status != status::STATUS_DOWN {
            set_server_status(world, status::STATUS_DOWN);
        }
        world.shutdown.seconds -= 1;
        world.scheduler.schedule(
            world.tick + ms_to_ticks(1000),
            ScheduledTask::ServerShutdownTick { thread: id },
        );
        return;
    }
    end_thread(world, id);
}

/// `run()` after the countdown loop.
fn end_thread(world: &mut World, id: u32) {
    world.shutdown.threads.retain(|&t| t != id);
    let mode = world.shutdown.mode;
    tracing::warn!(
        "GM shutdown countdown is over. {} NOW!",
        MODE_TEXT[mode as usize]
    );
    match mode {
        GM_SHUTDOWN | GM_RESTART => {
            if world.shutdown.finished {
                return;
            }
            world.shutdown.finished = true;
            // `startShutdownActions` and `System.exit`: the game thread's
            // stop runs the save-all.
            if let Some(signal) = &world.shutdown_signal {
                signal.request();
            }
        }
        ABORT => set_server_status(world, status::STATUS_AUTO),
        _ => {}
    }
}

/// Arm `PrecautionaryRestartManager`'s fixed-rate check at boot.
pub(crate) fn start_precautionary(world: &mut World) {
    if !world.cfg.server.precautionary_restart_enabled {
        return;
    }
    schedule_precautionary(world);
}

fn schedule_precautionary(world: &mut World) {
    let delay = world.cfg.server.precautionary_restart_delay;
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay).max(1),
        ScheduledTask::PrecautionaryRestartCheck,
    );
}

/// One `PrecautionaryRestartManager` check.
pub(crate) fn precautionary_check(world: &mut World) {
    schedule_precautionary(world);
    if world.shutdown.precautionary_restarting {
        return;
    }
    let pct = f64::from(world.cfg.server.precautionary_restart_percentage);
    let cpu = system_cpu_load(&mut world.shutdown.cpu_sample);
    let over = if world.cfg.server.precautionary_restart_cpu && cpu > pct {
        Some(format!("CPU usage over {pct}%."))
    } else if world.cfg.server.precautionary_restart_memory && process_ram_load() > pct {
        Some(format!("Memory usage over {pct}%."))
    } else {
        None
    };
    let Some(line) = over else {
        return;
    };
    if server_busy(world) {
        return;
    }
    tracing::info!("PrecautionaryRestartManager: {line}");
    crate::game_loop::helpers::announce_to_all_online(world, "Server will restart in 10 minutes.");
    start(world, None, 600, true);
}

/// `serverBizzy`.
fn server_busy(world: &World) -> bool {
    if world.sieges.values().any(|s| s.in_progress)
        || crate::game_loop::siege::orc_fortress::in_progress(world)
    {
        return true;
    }
    world.in_game_player_oids().any(|oid| {
        if crate::game_loop::net::is_in_offline_mode(world, oid) {
            return false;
        }
        crate::game_loop::olympiad::matches::in_match(world, oid)
            || crate::game_loop::events::arena::is_on_event(world, oid)
            || world
                .objects
                .get_component::<crate::model::components::space::InstanceId>(&oid)
                .is_some_and(|i| i.0 != 0)
            || crate::game_loop::combat::target::current(world, oid)
                .is_some_and(|t| crate::game_loop::npc::is_raid_npc(world, t))
    })
}

/// The machine's busy CPU share, percent, since the last sample.
fn system_cpu_load(last: &mut Option<(u64, u64)>) -> f64 {
    let Some((busy, total)) = std::fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|s| parse_proc_stat(&s))
    else {
        return 0.0;
    };
    let previous = last.replace((busy, total));
    let Some((pb, pt)) = previous else {
        return 0.0;
    };
    let dt = total.saturating_sub(pt);
    if dt == 0 {
        return 0.0;
    }
    busy.saturating_sub(pb) as f64 * 100.0 / dt as f64
}

/// `/proc/stat`'s `cpu` line as `(busy, total)`: idle and iowait are not
/// busy.
fn parse_proc_stat(s: &str) -> Option<(u64, u64)> {
    let line = s.lines().find(|l| l.starts_with("cpu "))?;
    let v: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|t| t.parse().ok())
        .collect();
    let total: u64 = v.iter().sum();
    let idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
    Some((total.saturating_sub(idle), total))
}

/// The process's resident memory, in bytes (`/proc/self/statm`), 0 where
/// unknown.
pub(crate) fn process_memory_bytes() -> u64 {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map_or(0, |pages| pages * 4096)
}

/// Resident memory against the machine's, percent.
fn process_ram_load() -> f64 {
    let total_kb = std::fs::read_to_string("/proc/meminfo").ok().and_then(|s| {
        s.lines()
            .find(|l| l.starts_with("MemTotal:"))?
            .split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()
    });
    match total_kb {
        Some(kb) if kb > 0 => (process_memory_bytes() * 100 / (kb * 1024)) as f64,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proc_stat_busy_leaves_out_idle_and_iowait() {
        let s = "cpu  10 2 3 80 5 0 0 0 0 0\ncpu0 1 1 1 1 1 0 0 0 0 0\n";
        assert_eq!(parse_proc_stat(s), Some((15, 100)));
    }
}
