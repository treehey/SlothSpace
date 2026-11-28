//! Read-only memory counters for the current SlothSpace process.

use std::io;

/// One point-in-time process working-set observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProcessMemorySample {
    /// Physical pages currently resident for this process.
    pub working_set_bytes: u64,
    /// Highest process working set reported by Windows since process start.
    pub peak_working_set_bytes: u64,
}

/// Query current-process memory without opening or inspecting another process.
#[cfg(windows)]
pub fn current_process_memory() -> io::Result<ProcessMemorySample> {
    crate::raw::current_process_memory().map(|sample| ProcessMemorySample {
        working_set_bytes: sample.working_set_bytes,
        peak_working_set_bytes: sample.peak_working_set_bytes,
    })
}

/// Return an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn current_process_memory() -> io::Result<ProcessMemorySample> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "process working-set measurement is available only on Windows",
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::current_process_memory;

    #[test]
    fn current_process_memory_is_nonzero_and_peak_covers_current() {
        let sample = current_process_memory().expect("query current process memory");

        assert!(sample.working_set_bytes > 0);
        assert!(sample.peak_working_set_bytes >= sample.working_set_bytes);
    }
}
