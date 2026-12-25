//! Sizes Bevy's task pools to the CPUs this process may run on. Bevy sizes them from
//! `std::thread::available_parallelism`, which on Windows counts every logical CPU even when the process is limited to
//! fewer (an affinity mask, `start /affinity`, a job object), so a limited process oversubscribed its CPUs
//! (research b1130 / b1138). `SKATE_POOL_THREADS=<n>` overrides the count.

use bevy::app::TaskPoolOptions;

pub(crate) fn usable() -> usize {
    let all = std::thread::available_parallelism().map_or(1, |n| n.get());
    affinity_count().map_or(all, |n| n.clamp(1, all))
}

#[cfg(windows)]
fn affinity_count() -> Option<usize> {
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessAffinityMask};
    let (mut process, mut system) = (0usize, 0usize);
    // SAFETY: both pointers are valid for the call; the pseudo handle needs no closing.
    unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process, &mut system) }.ok()?;
    (process != 0).then(|| process.count_ones() as usize)
}

#[cfg(not(windows))]
fn affinity_count() -> Option<usize> {
    None
}

pub(crate) fn threads() -> usize {
    std::env::var("SKATE_POOL_THREADS").ok().and_then(|v| v.trim().parse().ok()).filter(|&n| n > 0).unwrap_or_else(usable)
}

pub(crate) fn task_pools() -> TaskPoolOptions {
    let threads = threads();
    eprintln!("TASK_POOLS threads={threads} logical={}", std::thread::available_parallelism().map_or(0, |n| n.get()));
    TaskPoolOptions::with_num_threads(threads)
}

#[cfg(test)]
mod tests {
    #[test]
    fn usable_never_exceeds_the_logical_count() {
        let all = std::thread::available_parallelism().map_or(1, |n| n.get());
        assert!((1..=all).contains(&super::usable()));
    }
}
