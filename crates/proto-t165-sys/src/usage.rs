//! Processor and memory of this process, load of the machine.

use std::time::{Duration, Instant};

/// Processor time of the process, and of the whole machine.
#[derive(Debug, Clone, Copy)]
pub struct Reading {
    at: Instant,
    process: Duration,
    /// (busy, total), in ticks; `None` where unread.
    machine: Option<(u64, u64)>,
}

impl Reading {
    pub fn now() -> Self {
        Self {
            at: Instant::now(),
            process: imp::process_time(),
            machine: imp::machine_ticks(),
        }
    }

    /// Percent of one core used by the process, percent of the whole machine
    /// busy, since `self`.
    pub fn since(&self) -> (f64, f64) {
        let now = Self::now();
        let wall = now.at.duration_since(self.at).as_secs_f64();
        let process = (now.process.saturating_sub(self.process)).as_secs_f64() / wall * 100.0;
        let machine = match (self.machine, now.machine) {
            (Some((b0, t0)), Some((b1, t1))) if t1 > t0 => {
                (b1 - b0) as f64 / (t1 - t0) as f64 * 100.0
            }
            _ => f64::NAN,
        };
        (process, machine)
    }
}

/// Memory of the process, in MiB: "footprint" on macOS (what Activity Monitor
/// shows), private bytes on Windows.
pub fn memory_mib() -> f64 {
    imp::memory() as f64 / (1024.0 * 1024.0)
}

/// Processor time of the calling thread.
pub fn thread_time() -> Duration {
    imp::thread_time()
}

#[cfg(target_os = "macos")]
mod imp {
    use std::time::Duration;

    fn clock(id: libc::clockid_t) -> Duration {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `time` is a valid `timespec`, written by the call.
        unsafe { libc::clock_gettime(id, &mut time) };
        Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
    }

    pub fn process_time() -> Duration {
        clock(libc::CLOCK_PROCESS_CPUTIME_ID)
    }

    pub fn thread_time() -> Duration {
        clock(libc::CLOCK_THREAD_CPUTIME_ID)
    }

    pub fn memory() -> u64 {
        // SAFETY: plain C structure, filled by the call.
        let mut info: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
        // SAFETY: own pid, buffer of the flavour asked for.
        let status = unsafe {
            libc::proc_pid_rusage(
                libc::getpid(),
                libc::RUSAGE_INFO_V4,
                (&raw mut info).cast(),
            )
        };
        if status == 0 { info.ri_phys_footprint } else { 0 }
    }

    unsafe extern "C" {
        fn mach_host_self() -> u32;
        fn host_statistics(host: u32, flavor: i32, info: *mut u32, count: *mut u32) -> i32;
    }

    /// `HOST_CPU_LOAD_INFO`: user, system, idle, nice.
    pub fn machine_ticks() -> Option<(u64, u64)> {
        let mut ticks = [0u32; 4];
        let mut count = 4u32;
        // SAFETY: four 32-bit counters, as announced by `count`.
        let status = unsafe { host_statistics(mach_host_self(), 3, ticks.as_mut_ptr(), &mut count) };
        if status != 0 {
            return None;
        }
        let total: u64 = ticks.iter().map(|t| u64::from(*t)).sum();
        Some((total - u64::from(ticks[2]), total))
    }
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetSystemTimes, GetThreadTimes,
    };

    fn ticks(time: FILETIME) -> u64 {
        u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
    }

    fn span(kernel: FILETIME, user: FILETIME) -> Duration {
        Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
    }

    pub fn process_time() -> Duration {
        let mut t = [FILETIME::default(); 4];
        let [a, b, k, u] = &mut t;
        // SAFETY: pseudo handle of this process, four valid outputs.
        let _ = unsafe { GetProcessTimes(GetCurrentProcess(), a, b, k, u) };
        span(t[2], t[3])
    }

    pub fn thread_time() -> Duration {
        let mut t = [FILETIME::default(); 4];
        let [a, b, k, u] = &mut t;
        // SAFETY: pseudo handle of this thread, four valid outputs.
        let _ = unsafe { GetThreadTimes(GetCurrentThread(), a, b, k, u) };
        span(t[2], t[3])
    }

    pub fn memory() -> u64 {
        let mut info = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let pointer = (&raw mut info).cast::<PROCESS_MEMORY_COUNTERS>();
        // SAFETY: the extended structure, with its own size.
        let read = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), pointer, size) };
        read.map(|()| info.PrivateUsage as u64).unwrap_or(0)
    }

    pub fn machine_ticks() -> Option<(u64, u64)> {
        let (mut idle, mut kernel, mut user) = Default::default();
        // SAFETY: three valid outputs.
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        // The kernel time includes the idle time.
        let total = ticks(kernel) + ticks(user);
        Some((total - ticks(idle), total))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use std::time::Duration;
    pub fn process_time() -> Duration {
        Duration::ZERO
    }
    pub fn thread_time() -> Duration {
        Duration::ZERO
    }
    pub fn memory() -> u64 {
        0
    }
    pub fn machine_ticks() -> Option<(u64, u64)> {
        None
    }
}

/// Asks for a fast core for the calling thread: "user interactive" on macOS
/// (`true`) or "user initiated" (`false`); nothing elsewhere.
pub fn hurry(interactive: bool) {
    #[cfg(target_os = "macos")]
    {
        let class = if interactive {
            libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE
        } else {
            libc::qos_class_t::QOS_CLASS_USER_INITIATED
        };
        // SAFETY: changes the calling thread only.
        unsafe { libc::pthread_set_qos_class_self_np(class, 0) };
    }
    #[cfg(not(target_os = "macos"))]
    let _ = interactive;
}

/// macOS: calls `report` with the time spent by each pass of the main loop,
/// from its waking to its next sleep. To call on the main thread. Nothing
/// elsewhere.
pub fn watch_main_loop(report: impl Fn(Duration) + 'static) {
    #[cfg(target_os = "macos")]
    {
        use objc2_core_foundation::{
            CFRunLoop, CFRunLoopActivity, CFRunLoopObserver, kCFRunLoopCommonModes,
        };
        let woken = std::cell::Cell::new(None::<Instant>);
        let block = block2::RcBlock::new(
            move |_: *mut CFRunLoopObserver, activity: CFRunLoopActivity| {
                if activity == CFRunLoopActivity::AfterWaiting {
                    woken.set(Some(Instant::now()));
                } else if let Some(at) = woken.take() {
                    report(at.elapsed());
                }
            },
        );
        let activities = CFRunLoopActivity::AfterWaiting | CFRunLoopActivity::BeforeWaiting;
        // SAFETY: the block lives as long as the observer, which keeps it;
        // both stay on the main thread.
        let observer = unsafe {
            CFRunLoopObserver::with_handler(None, activities.0, true, 0, Some(&block))
        };
        if let (Some(main), Some(observer)) = (CFRunLoop::main(), observer) {
            // SAFETY: constant of the system.
            main.add_observer(Some(&observer), unsafe { kCFRunLoopCommonModes });
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = report;
}
