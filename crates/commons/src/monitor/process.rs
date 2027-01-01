#[cfg(unix)]
#[must_use]
pub fn cpu_micros() -> u64 {
    use crate::number::ToNumber;

    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: `usage` is a valid, writable `rusage`; RUSAGE_SELF is always a
    // valid `who`, so the call cannot fail on the arguments we pass.
    let rc = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
    if rc != 0 {
        return 0;
    }
    // SAFETY: `getrusage` returned 0, so it filled the struct.
    let usage = unsafe { usage.assume_init() };
    let micros = |t: libc::timeval| t.tv_sec.to_u64() * 1_000_000 + t.tv_usec.to_u64();
    micros(usage.ru_utime) + micros(usage.ru_stime)
}

#[cfg(windows)]
#[must_use]
pub fn cpu_micros() -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut creation, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the pseudo-handle from `GetCurrentProcess` is always valid and
    // all four out-pointers are writable `FILETIME`s.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &raw mut creation,
            &raw mut exit,
            &raw mut kernel,
            &raw mut user,
        )
    };
    if ok == 0 {
        return 0;
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    (ticks(kernel) + ticks(user)) / 10
}

#[cfg(target_os = "linux")]
#[must_use]
pub fn rss_bytes() -> Option<u64> {
    use crate::number::ToNumber;

    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    // SAFETY: `sysconf` has no memory-safety preconditions.
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    (page_size > 0).then(|| pages * page_size.to_u64())
}

#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn rss_bytes() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_time_only_moves_forward() {
        let before = cpu_micros();
        // Burns past Windows' ~15.6 ms CPU accounting tick.
        let start = std::time::Instant::now();
        let mut x = 0u64;
        let mut i = 0u64;
        while start.elapsed() < std::time::Duration::from_millis(50) {
            x = x.wrapping_mul(31).wrapping_add(i);
            i += 1;
        }
        std::hint::black_box(x);
        let after = cpu_micros();
        assert!(after >= before);
        assert!(after > 0, "a running test process has used some CPU");
    }

    #[test]
    #[cfg_attr(not(target_os = "linux"), ignore = "memory is only read on Linux")]
    fn rss_is_a_plausible_number_of_bytes() {
        let bytes = rss_bytes().expect("/proc/self/statm");
        assert!(
            bytes > 1024 * 1024,
            "RSS of {bytes} bytes is implausibly small"
        );
    }
}
