//! Fixed-scope process queries. No memory/token/command-line or process-control API.

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER,
    ERROR_INVALID_PARAMETER, FILETIME, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetProcessId, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
    WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};

use crate::application_catalog::process_snapshot::{
    CaptureControl, ProcessIdBatch, ProcessImageOutcome, ProcessImageRecord, ProcessImageSource,
    ProcessReadError, MAX_PROCESS_IDS, MAX_PROCESS_PATH_UNITS,
};

pub(crate) struct NativeProcessImageSource;
struct ProcessHandle(HANDLE);
impl Drop for ProcessHandle {
    fn drop(&mut self) {
        // SAFETY: a successful OpenProcess handle is uniquely owned and closed once.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn last_error() -> ProcessReadError {
    // SAFETY: reads this thread's last-error value immediately after a failed API call.
    match unsafe { GetLastError() } {
        ERROR_ACCESS_DENIED => ProcessReadError::AccessDenied,
        ERROR_INVALID_PARAMETER => ProcessReadError::Exited,
        ERROR_INSUFFICIENT_BUFFER => ProcessReadError::InvalidMetadata,
        _ => ProcessReadError::QueryFailed,
    }
}

fn session_for(pid: u32) -> Result<u32, ProcessReadError> {
    let mut session = 0;
    // SAFETY: valid writable scalar output. This obtains only a session number.
    if unsafe { ProcessIdToSessionId(pid, &mut session) } == 0 {
        Err(last_error())
    } else {
        Ok(session)
    }
}

fn ensure_active(handle: &ProcessHandle) -> Result<(), ProcessReadError> {
    // SAFETY: live process handle grants SYNCHRONIZE. Zero timeout never blocks and
    // waiting does not modify a process object. Unlike exit-code polling this is not
    // ambiguous when an exited process used STILL_ACTIVE as its exit code.
    match unsafe { WaitForSingleObject(handle.0, 0) } {
        WAIT_TIMEOUT => Ok(()),
        WAIT_OBJECT_0 => Err(ProcessReadError::Exited),
        _ => Err(last_error()),
    }
}

impl ProcessImageSource for NativeProcessImageSource {
    fn current_session(&self) -> Result<u32, ProcessReadError> {
        // SAFETY: obtains this process's identifier, without another-process access.
        session_for(unsafe { GetCurrentProcessId() })
    }

    fn process_ids(&self) -> Result<ProcessIdBatch, ProcessReadError> {
        let mut ids = vec![0; MAX_PROCESS_IDS];
        let capacity = (ids.len() * std::mem::size_of::<u32>()) as u32;
        let mut returned = 0;
        // SAFETY: buffer is writable for exactly `capacity` bytes and the size output
        // is valid. No executable names, arguments, memory or tokens are enumerated.
        if unsafe { K32EnumProcesses(ids.as_mut_ptr(), capacity, &mut returned) } == 0 {
            return Err(ProcessReadError::Unavailable);
        }
        if returned > capacity || !returned.is_multiple_of(4) {
            return Err(ProcessReadError::Unavailable);
        }
        ids.truncate(returned as usize / 4);
        Ok(ProcessIdBatch {
            ids,
            possibly_truncated: returned == capacity,
        })
    }

    fn image(
        &self,
        pid: u32,
        session: u32,
        control: &CaptureControl<'_>,
    ) -> Result<ProcessImageOutcome, ProcessReadError> {
        control.check()?;
        let observed_session = session_for(pid)?;
        if observed_session != session {
            return Ok(ProcessImageOutcome::OutsideSession);
        }
        control.check()?;
        // SAFETY: only limited metadata query plus zero-timeout liveness observation.
        // No VM_READ, token, terminate, suspend, create-thread or all-access rights.
        let raw = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if raw.is_null() {
            return Err(last_error());
        }
        let handle = ProcessHandle(raw);
        control.check()?;
        ensure_active(&handle)?;
        // Recheck the PID's session while the same opened object is live. If a PID was
        // reused between the first session query and OpenProcess, never read that other
        // session's image. The second liveness check rejects an old exited handle.
        let observed_session = session_for(pid)?;
        ensure_active(&handle)?;
        if observed_session != session {
            return Ok(ProcessImageOutcome::OutsideSession);
        }
        // SAFETY: live opened process handle; checks the returned object's PID.
        if unsafe { GetProcessId(handle.0) } != pid {
            return Err(ProcessReadError::InvalidMetadata);
        }
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: four writable FILETIME outputs and a live limited-query handle.
        if unsafe { GetProcessTimes(handle.0, &mut creation, &mut exit, &mut kernel, &mut user) }
            == 0
        {
            return Err(last_error());
        }
        control.check()?;
        let mut path = vec![0_u16; MAX_PROCESS_PATH_UNITS];
        let mut length = path.len() as u32;
        // SAFETY: writable fixed-capacity UTF-16 buffer. Flag 0 requests Win32 path form.
        if unsafe { QueryFullProcessImageNameW(handle.0, 0, path.as_mut_ptr(), &mut length) } == 0 {
            return Err(last_error());
        }
        control.check()?;
        if length == 0 || length as usize >= path.len() {
            return Err(ProcessReadError::InvalidMetadata);
        }
        let image_path = String::from_utf16(&path[..length as usize])
            .map_err(|_| ProcessReadError::InvalidMetadata)?;
        ensure_active(&handle)?;
        control.check()?;
        Ok(ProcessImageOutcome::Image(ProcessImageRecord {
            pid,
            session_id: observed_session,
            creation_ticks: (u64::from(creation.dwHighDateTime) << 32)
                | u64::from(creation.dwLowDateTime),
            image_path,
        }))
    }
}
