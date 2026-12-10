/// Attempt to elevate the current thread to real-time priority.
/// Fails silently — the system remains functional at normal priority.
/// Call once on entry to the audio callback and MIDI RT thread.
pub fn elevate_current_thread() {
    #[cfg(target_os = "linux")]
    linux::elevate();

    #[cfg(target_os = "macos")]
    macos::elevate();

    #[cfg(target_os = "windows")]
    windows::elevate();
}

#[cfg(target_os = "linux")]
mod linux {
    pub fn elevate() {
        unsafe {
            let param = libc::sched_param { sched_priority: 10 };
            libc::sched_setscheduler(0, libc::SCHED_FIFO, &param);
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    pub fn elevate() {
        unsafe {
            let mut param: libc::sched_param = std::mem::zeroed();
            param.sched_priority = 47;
            libc::pthread_setschedparam(
                libc::pthread_self(),
                libc::SCHED_RR,
                &param,
            );
        }
    }
}

#[cfg(target_os = "windows")]
mod windows {
    /// Elevates the current thread to time-critical priority via
    /// `SetThreadPriority`. This is sufficient for MVP.
    ///
    /// # Better approach
    /// Production DAWs use the Windows Multimedia Class Scheduler Service
    /// (MMCSS) via `AvSetMmThreadCharacteristics("Pro Audio", ...)` in
    /// `avrt.dll`. MMCSS gives the thread a dedicated CPU budget and
    /// prevents it from being starved by other processes — `SetThreadPriority`
    /// does not. See TODO(#39).
    pub fn elevate() {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
        };
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        }
    }
}
